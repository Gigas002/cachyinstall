//! Resolves command line > config file > defaults into [`Settings`].

use std::path::PathBuf;

use tracing::Level;

use crate::cli::{CatalogAction, Cli, Command};
use crate::config::FileConfig;

/// What the program does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Task {
    /// Install (interactive, or unattended with `--yes`).
    Install,
    /// Print the plan.
    Plan,
    /// Print the catalog.
    CatalogShow,
    /// Check the catalog against the repositories.
    CatalogCheck,
}

/// Fully resolved settings; the only thing below `main` sees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// What to do.
    pub task: Task,
    /// Fake machine, nothing executed.
    pub demo: bool,
    /// Real machine, plan printed instead of run.
    pub dry_run: bool,
    /// Install without the TUI.
    pub unattended: bool,
    /// Answers file.
    pub answers: Option<PathBuf>,
    /// Catalog file; the built-in one when `None`.
    pub catalog: Option<PathBuf>,
    /// Mount point.
    pub target: String,
    /// Log file; no log when `None`.
    pub log: Option<PathBuf>,
    /// Log level.
    pub log_level: Level,
}

/// Default log file of real installs.
pub const DEFAULT_LOG: &str = "/var/log/cachyinstall.log";

impl Default for Settings {
    fn default() -> Self {
        Self {
            task: Task::Install,
            demo: false,
            dry_run: false,
            unattended: false,
            answers: None,
            catalog: None,
            target: "/mnt".into(),
            log: Some(PathBuf::from(DEFAULT_LOG)),
            log_level: Level::INFO,
        }
    }
}

/// Settings errors (bad values in the config file).
#[derive(Debug, thiserror::Error)]
#[error("invalid config: {0}")]
pub struct SettingsError(pub String);

/// Merges the command line and the config file over the defaults.
pub fn resolve(cli: &Cli, file: Option<FileConfig>) -> Result<Settings, SettingsError> {
    let file = file.unwrap_or_default();
    let d = Settings::default();
    let task = match &cli.command {
        None => Task::Install,
        Some(Command::Plan) => Task::Plan,
        Some(Command::Catalog {
            action: CatalogAction::Show,
        }) => Task::CatalogShow,
        Some(Command::Catalog {
            action: CatalogAction::Check,
        }) => Task::CatalogCheck,
    };
    let mut log_level = match file.log_level.as_deref() {
        None => d.log_level,
        Some(s) => s.parse::<Level>().map_err(|_| {
            SettingsError(format!(
                "log_level `{s}` must be error, warn, info, debug or trace"
            ))
        })?,
    };
    match cli.verbose {
        0 => {}
        1 => log_level = log_level.max(Level::DEBUG),
        _ => log_level = Level::TRACE,
    }
    let target = cli.target.clone().or(file.target).unwrap_or(d.target);
    if !target.starts_with('/') || target == "/" || target.contains(char::is_whitespace) {
        return Err(SettingsError(format!(
            "target `{target}` must be an absolute directory other than /, without spaces"
        )));
    }
    // Only real installs log by default; anything else (a demo, a dry run, printing the
    // plan or the catalog) logs only when asked on the command line.
    let real_install = task == Task::Install && !cli.demo && !cli.dry_run;
    let log = match (&cli.log, real_install) {
        (Some(p), _) => Some(p.clone()),
        (None, false) => None,
        (None, true) => file.log.or(d.log),
    };
    Ok(Settings {
        task,
        demo: cli.demo,
        dry_run: cli.dry_run,
        unattended: cli.yes,
        answers: cli.answers.clone(),
        catalog: cli.catalog.clone().or(file.catalog),
        target: target.trim_end_matches('/').to_owned(),
        log,
        log_level,
    })
}

#[cfg(test)]
mod tests;
