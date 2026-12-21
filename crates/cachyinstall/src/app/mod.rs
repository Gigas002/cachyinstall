//! The application: loads the catalog, answers and machine, and runs the task.

use std::io::Write;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use cachyinstall_core::answers::Answers;
use cachyinstall_core::catalog::Catalog;
use cachyinstall_core::hardware::{self, Hardware};
use cachyinstall_core::plan::{self, Context, Plan};
use cachyinstall_core::runner::{self, DemoRunner, Event, Runner, SystemRunner};

use crate::settings::{Settings, Task};

#[cfg(feature = "tui")]
mod tui;

/// How the program failed; decides the exit code.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    /// Bad input: answers, catalog, usage (exit 2).
    #[error("{0}")]
    Bad(String),
    /// The operation failed (exit 1).
    #[error("{0}")]
    Failed(String),
}

impl AppError {
    /// The exit code.
    pub fn code(&self) -> u8 {
        match self {
            Self::Bad(_) => 2,
            Self::Failed(_) => 1,
        }
    }
}

impl From<cachyinstall_core::Error> for AppError {
    fn from(e: cachyinstall_core::Error) -> Self {
        use cachyinstall_core::Error as E;
        match e {
            E::Toml { .. } | E::Catalog(_) | E::Answers(_) => Self::Bad(e.to_string()),
            _ => Self::Failed(e.to_string()),
        }
    }
}

/// Everything an install starts from.
#[derive(Debug, Clone)]
pub struct Session {
    /// The catalog in use.
    pub catalog: Catalog,
    /// Initial answers.
    pub answers: Answers,
    /// The machine (fake in demo mode).
    pub hardware: Hardware,
    /// Mount point and generated ids.
    pub context: Context,
    /// Demo: nothing runs.
    pub demo: bool,
    /// Dry run: print the plan instead.
    pub dry_run: bool,
    /// The log file.
    pub log: Option<std::path::PathBuf>,
}

impl Session {
    /// What `packages` depend on (canned in demo mode).
    #[cfg(all(test, feature = "tui"))]
    pub fn package_info(
        &self,
        packages: &[String],
    ) -> Result<Vec<cachyinstall_core::query::PackageInfo>, String> {
        Self::package_info_for(self.demo, packages)
    }

    /// What `packages` depend on, runnable on a background thread without borrowing `Session`.
    #[cfg(feature = "tui")]
    pub fn package_info_for(
        demo: bool,
        packages: &[String],
    ) -> Result<Vec<cachyinstall_core::query::PackageInfo>, String> {
        if demo {
            return Ok(packages
                .iter()
                .map(|p| cachyinstall_core::query::PackageInfo {
                    name: p.clone(),
                    version: "1.0-1".into(),
                    description: "demo: no lookup was made".into(),
                    repo: "demo".into(),
                    depends: vec!["glibc".into(), "gcc-libs".into()],
                    ..Default::default()
                })
                .collect());
        }
        cachyinstall_core::query::info(packages).map_err(|e| e.to_string())
    }

    /// Repository and AUR packages matching `query` (canned in demo mode).
    #[cfg(all(test, feature = "tui"))]
    pub fn package_search(
        &self,
        query: &str,
    ) -> Result<Vec<cachyinstall_core::query::Found>, String> {
        Self::package_search_for(self.demo, query)
    }

    /// Repository and AUR packages matching `query`, runnable on a background thread.
    #[cfg(feature = "tui")]
    pub fn package_search_for(
        demo: bool,
        query: &str,
    ) -> Result<Vec<cachyinstall_core::query::Found>, String> {
        if demo {
            return Ok(["", "-git", "-bin"]
                .iter()
                .enumerate()
                .map(|(i, s)| cachyinstall_core::query::Found {
                    name: format!("{query}{s}"),
                    version: "1.0-1".into(),
                    description: "demo: no search was made".into(),
                    aur: i > 0,
                })
                .collect());
        }
        cachyinstall_core::query::search(query).map_err(|e| e.to_string())
    }

    /// The runner for this mode; the demo runner pauses `demo_delay` per action.
    pub fn runner(&self, demo_delay: Duration) -> Box<dyn Runner + Send> {
        if self.demo {
            Box::new(DemoRunner { delay: demo_delay })
        } else {
            Box::new(SystemRunner {
                target: self.context.target.clone(),
                log: self.log.clone(),
            })
        }
    }
}

/// Runs the task.
pub fn run(s: &Settings, out: &mut dyn Write) -> Result<(), AppError> {
    let catalog = load_catalog(s.catalog.as_deref())?;
    match s.task {
        Task::CatalogShow => {
            write_out(out, &catalog.to_toml())?;
            Ok(())
        }
        Task::CatalogCheck => check_catalog(&catalog, out),
        Task::Plan => {
            let session = session(s, catalog)?;
            let plan = build_plan(&session)?;
            write_out(out, &plan.to_script(&session.context.target))
        }
        Task::Install => {
            let session = session(s, catalog)?;
            if s.unattended {
                install_unattended(&session, out)
            } else {
                interactive(session)
            }
        }
    }
}

#[cfg(feature = "tui")]
fn interactive(session: Session) -> Result<(), AppError> {
    use std::io::IsTerminal;
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        return Err(AppError::Bad(
            "the installer needs a terminal; without one, use --answers FILE --yes, or `plan`"
                .into(),
        ));
    }
    if !session.demo && !session.dry_run && !is_root() {
        return Err(AppError::Bad(
            "the installer needs root (try --demo to look around)".into(),
        ));
    }
    tui::run(session).map_err(|e| AppError::Failed(format!("terminal: {e}")))
}

#[cfg(not(feature = "tui"))]
fn interactive(_: Session) -> Result<(), AppError> {
    Err(AppError::Bad(
        "built without the TUI: use --answers FILE --yes, or `plan`".into(),
    ))
}

/// A closed stdout (`| head`) is not an error.
fn write_out(out: &mut dyn Write, text: &str) -> Result<(), AppError> {
    match out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => {
            Err(AppError::Failed(format!("cannot write output: {e}")))
        }
        _ => Ok(()),
    }
}

fn load_catalog(path: Option<&Path>) -> Result<Catalog, AppError> {
    match path {
        None => Ok(Catalog::builtin()),
        Some(p) => {
            let text = std::fs::read_to_string(p)
                .map_err(|e| AppError::Bad(format!("cannot read catalog {}: {e}", p.display())))?;
            Ok(Catalog::parse(&text, &format!("catalog {}", p.display()))?)
        }
    }
}

fn load_answers(path: Option<&Path>) -> Result<Answers, AppError> {
    match path {
        None => Ok(Answers::default()),
        Some(p) => {
            let text = std::fs::read_to_string(p)
                .map_err(|e| AppError::Bad(format!("cannot read answers {}: {e}", p.display())))?;
            Ok(Answers::parse(&text, &format!("answers {}", p.display()))?)
        }
    }
}

/// The demo machine, with this system's locale lists when it has them.
fn demo_machine() -> Hardware {
    let mut hw = Hardware::demo();
    let (locales, keymaps, timezones) = hardware::probe_lists();
    if !locales.is_empty() {
        hw.locales = locales;
    }
    if !keymaps.is_empty() {
        hw.keymaps = keymaps;
    }
    if !timezones.is_empty() {
        hw.timezones = timezones;
    }
    hw
}

fn session(s: &Settings, catalog: Catalog) -> Result<Session, AppError> {
    let answers = load_answers(s.answers.as_deref())?;
    let hardware = if s.demo {
        demo_machine()
    } else {
        hardware::probe()?
    };
    let mut context = context(&s.target)?;
    if s.demo {
        // Configs edited in the demo really open in an editor: they are cloned and
        // copied to a directory the user can write, not /run.
        context.run_dir = demo_run_dir(
            std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from),
            &std::env::temp_dir(),
        );
    }
    Ok(Session {
        catalog,
        answers,
        hardware,
        context,
        demo: s.demo,
        dry_run: s.dry_run,
        log: s.log.clone(),
    })
}

/// The demo's working directory: under `$XDG_RUNTIME_DIR` (private to the user), else
/// the temporary directory.
pub fn demo_run_dir(runtime: Option<std::path::PathBuf>, tmp: &std::path::Path) -> String {
    runtime
        .filter(|d| d.is_absolute())
        .unwrap_or_else(|| tmp.to_owned())
        .join("cachyinstall-demo")
        .display()
        .to_string()
}

/// Random identifiers for the new system.
pub fn context(target: &str) -> Result<Context, AppError> {
    let uuid = || {
        std::fs::read_to_string("/proc/sys/kernel/random/uuid")
            .map(|s| s.trim().to_owned())
            .map_err(|e| AppError::Failed(format!("cannot read /proc/sys/kernel/random/uuid: {e}")))
    };
    Ok(Context {
        target: target.to_owned(),
        machine_id: uuid()?.replace('-', ""),
        root_uuid: uuid()?,
        run_dir: "/run/cachyinstall".into(),
        staged: Vec::new(),
    })
}

fn build_plan(s: &Session) -> Result<Plan, AppError> {
    Ok(plan::build(
        &s.answers,
        &s.catalog,
        &s.hardware,
        &s.context,
    )?)
}

/// Whether we run as root.
pub fn is_root() -> bool {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("Uid:"))
                .and_then(|l| l.split_whitespace().nth(1).map(|u| u == "0"))
        })
        .unwrap_or(false)
}

/// One line of an event, as printed and logged.
pub fn event_line(e: &Event) -> String {
    match e {
        Event::Step { index, title } => format!("==> [{}] {title}", index + 1),
        Event::Action(a) => format!("  -> {a}"),
        Event::Output(l) => format!("     {l}"),
        Event::Warning(w) => format!("warning: {w}"),
    }
}

fn install_unattended(s: &Session, out: &mut dyn Write) -> Result<(), AppError> {
    let plan = build_plan(s)?;
    if s.dry_run {
        return write_out(out, &plan.to_script(&s.context.target));
    }
    if !s.demo && !is_root() {
        return Err(AppError::Bad("the installer needs root".into()));
    }
    tracing::info!(
        steps = plan.steps.len(),
        actions = plan.len(),
        demo = s.demo,
        "install starts"
    );
    let mut runner = s.runner(Duration::ZERO);
    let mut closed = false;
    let res = runner::execute(&plan, &s.context.target, runner.as_mut(), &mut |e| {
        let line = event_line(&e);
        tracing::info!("{line}");
        if !closed && writeln!(out, "{line}").is_err() {
            closed = true;
        }
    });
    match res {
        Ok(()) => {
            tracing::info!("install finished");
            let _ = writeln!(out, "==> Done. Reboot into the new system.");
            Ok(())
        }
        Err(e) => {
            tracing::error!("{e}");
            Err(AppError::Failed(e.to_string()))
        }
    }
}

/// Repository packages `catalog check` looks up, and how many AUR packages, PKGBUILDs
/// and (without a multilib database here) multilib items' packages it can't.
pub fn packages_to_check(c: &Catalog, multilib_here: bool) -> (Vec<&str>, usize, usize) {
    let mut repo: Vec<&str> = Vec::new();
    let (mut other, mut multilib) = (0, 0);
    for cat in &c.categories {
        for i in &cat.items {
            if i.multilib && !multilib_here {
                multilib += i.repo_packages().len();
            } else {
                repo.extend(i.repo_packages());
            }
            other += i.aur.len() + i.pkgbuilds.len();
        }
    }
    repo.sort_unstable();
    repo.dedup();
    (repo, other, multilib)
}

/// `catalog check`: every repository package (or group) must be in the sync databases.
fn check_catalog(c: &Catalog, out: &mut dyn Write) -> Result<(), AppError> {
    let multilib_here = std::path::Path::new("/var/lib/pacman/sync/multilib.db").exists();
    let (repo, other, multilib) = packages_to_check(c, multilib_here);
    let output = Command::new("pacman")
        .arg("-Si")
        .arg("--")
        .args(&repo)
        .output()
        .map_err(|e| AppError::Failed(format!("cannot run pacman: {e}")))?;
    // Package groups (gnome, cosmic) are installed by name too; -Si doesn't know them.
    let missing: Vec<String> = missing_packages(&String::from_utf8_lossy(&output.stderr))
        .into_iter()
        .filter(|m| {
            !Command::new("pacman")
                .args(["-Sg", "--", m])
                .output()
                .is_ok_and(|o| o.status.success() && !o.stdout.is_empty())
        })
        .collect();
    let mut text = format!(
        "{} repository packages checked, {} missing; {other} AUR packages and PKGBUILDs not checked\n",
        repo.len(),
        missing.len()
    );
    if multilib > 0 {
        text.push_str(&format!(
            "{multilib} multilib packages not checked: this system has no multilib database\n"
        ));
    }
    for m in &missing {
        text.push_str(&format!("missing: {m}\n"));
    }
    write_out(out, &text)?;
    if missing.is_empty() {
        Ok(())
    } else {
        Err(AppError::Failed(format!(
            "{} catalog packages are not in the repositories",
            missing.len()
        )))
    }
}

/// Package names from pacman's "error: package 'x' was not found" lines.
pub fn missing_packages(stderr: &str) -> Vec<String> {
    stderr
        .lines()
        .filter_map(|l| {
            l.strip_prefix("error: package '")
                .and_then(|r| r.split_once("' was not found"))
                .map(|(n, _)| n.to_owned())
        })
        .collect()
}

#[cfg(test)]
mod tests;
