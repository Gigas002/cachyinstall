//! The real machine: NetworkManager, nmtui, cfdisk, the disks, pacman and the AUR, the
//! configs' repository, an editor, and the install in a thread.

use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use cachyinstall_core::answers::Answers;
use cachyinstall_core::catalog::Item;
use cachyinstall_core::hardware::Disk;
use cachyinstall_core::plan::Plan;
use cachyinstall_core::runner;

use crate::app::Session;
use crate::ui::{Foreground, Update};

#[cfg(test)]
mod tests;

/// The machine; the install's reports come back through a channel.
pub struct Machine {
    tx: Sender<Update>,
    rx: Receiver<Update>,
}

impl Default for Machine {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self { tx, rx }
    }
}

impl crate::ui::System for Machine {
    fn network(&mut self) -> String {
        network_state()
    }

    fn foreground(&mut self, command: &Foreground) -> Result<(), String> {
        let r = match command {
            Foreground::Network => Command::new("nmtui").status(),
            Foreground::Partition(disk) => {
                let r = Command::new("cfdisk").arg(disk).status();
                // The kernel may still be rereading the table.
                let _ = Command::new("udevadm").arg("settle").status();
                r
            }
            Foreground::Edit { editor, files } => Command::new(&editor[0])
                .args(&editor[1..])
                .args(files)
                .status(),
        };
        r.map(|_| ()).map_err(|e| e.to_string())
    }

    fn disks(&mut self) -> Result<Vec<Disk>, String> {
        cachyinstall_core::hardware::probe_disks().map_err(|e| e.to_string())
    }

    fn package_info(&mut self, id: u64, title: String, packages: Vec<String>, demo: bool) {
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let result = Session::package_info_for(demo, &packages);
            let _ = tx.send(Update::Info { id, title, result });
        });
    }

    fn package_search(&mut self, id: u64, query: String, demo: bool) {
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let result = Session::package_search_for(demo, &query);
            let _ = tx.send(Update::Search { id, query, result });
        });
    }

    fn stage(
        &mut self,
        session: &mut Session,
        item: &Item,
        answers: &Answers,
    ) -> Result<Vec<PathBuf>, String> {
        let s = session;
        cachyinstall_core::stage::stage(&s.catalog, item, answers, &s.hardware, &mut s.context)
            .map_err(|e| e.to_string())
    }

    fn editor(&mut self) -> Option<Vec<String>> {
        pick_editor(|v| std::env::var_os(v))
    }

    fn install(&mut self, plan: Plan, session: &Session) {
        let tx = self.tx.clone();
        let target = session.context.target.clone();
        let mut r = session.runner(Duration::from_millis(60));
        std::thread::spawn(move || {
            let res = runner::execute(&plan, &target, r.as_mut(), &mut |e| {
                tracing::info!("{}", crate::app::event_line(&e));
                let _ = tx.send(Update::Event(e));
            });
            let _ = tx.send(Update::Done(res.map_err(|e| e.to_string())));
        });
    }

    fn updates(&mut self) -> Vec<Update> {
        self.rx.try_iter().collect()
    }
}

/// Helix (`helix` or `hx`) when on `PATH`, otherwise `$EDITOR`, `$VISUAL`, or the first
/// of neovim, vim, nano and vi there is, with the environment as `var`.
fn pick_editor(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> Option<Vec<String>> {
    if let Some(path) = var("PATH")
        && let Some(e) = ["helix", "hx"]
            .iter()
            .find(|e| std::env::split_paths(&path).any(|d| d.join(e).is_file()))
    {
        return Some(vec![(*e).to_owned()]);
    }
    for name in ["EDITOR", "VISUAL"] {
        if let Some(v) = var(name) {
            let words: Vec<String> = v
                .to_string_lossy()
                .split_whitespace()
                .map(str::to_owned)
                .collect();
            if !words.is_empty() {
                return Some(words);
            }
        }
    }
    let path = var("PATH")?;
    ["nvim", "vim", "nano", "vi"]
        .iter()
        .find(|e| std::env::split_paths(&path).any(|d| d.join(e).is_file()))
        .map(|e| vec![(*e).to_owned()])
}

/// "connected" / "no connection", from NetworkManager.
pub fn network_state() -> String {
    match Command::new("nmcli")
        .args(["-t", "-f", "CONNECTIVITY", "general"])
        .output()
    {
        Ok(o) if o.status.success() => match String::from_utf8_lossy(&o.stdout).trim() {
            "full" => "connected".into(),
            "none" => "not connected: open Network to connect".into(),
            s => format!("{s} (open Network to check)"),
        },
        _ => "unknown (NetworkManager is not running)".into(),
    }
}
