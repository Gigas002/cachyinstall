//! The TUI's loop: [`run`] drives the wizard from two ports, the [`Terminal`] (draws,
//! reads keys, hands itself to a program like nmtui) and the [`System`] (the network,
//! disks, package lookups, configs to edit, the install in the background), so it is
//! tested without a terminal, processes or waiting.
//!
//! Each turn draws the wizard, applies what the install reported meanwhile, waits up to
//! [`INPUT_POLL`] for a key, then carries out the request the key raised.

use std::io;
use std::path::PathBuf;
use std::time::Duration;

use libcachyinstall::answers::Answers;
use libcachyinstall::catalog::Item;
use libcachyinstall::hardware::Disk;
use libcachyinstall::plan::Plan;
use libcachyinstall::query::{Found, PackageInfo};
use libcachyinstall::runner::Event;
use ratatui::crossterm::event::KeyEvent;

use crate::app::Session;
use crate::screens::wizard::{Request, Wizard};

#[cfg(test)]
mod tests;

/// How long a turn waits for a key before it looks at the install again.
pub const INPUT_POLL: Duration = Duration::from_millis(80);

/// What the install in the background reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Update {
    /// A step, an action, output or a warning.
    Event(Event),
    /// It ended: how.
    Done(Result<(), String>),
}

/// A program that takes the whole terminal until the user leaves it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Foreground {
    /// nmtui, to connect.
    Network,
    /// cfdisk on this disk; the kernel has read the new table when it returns.
    Partition(String),
    /// An editor (its command line) on these files.
    Edit {
        /// The editor and its arguments.
        editor: Vec<String>,
        /// The files to open.
        files: Vec<PathBuf>,
    },
}

/// The terminal the wizard is drawn on.
pub trait Terminal {
    /// Its width in columns.
    ///
    /// # Errors
    ///
    /// When it can't be asked.
    fn width(&mut self) -> io::Result<u16>;

    /// Draws `w`.
    ///
    /// # Errors
    ///
    /// When the terminal can't be written.
    fn draw(&mut self, w: &Wizard) -> io::Result<()>;

    /// The next key pressed within `timeout`, if any.
    ///
    /// # Errors
    ///
    /// When the input can't be read.
    fn poll_key(&mut self, timeout: Duration) -> io::Result<Option<KeyEvent>>;

    /// Hands the plain terminal to `run`, then takes it back.
    ///
    /// # Errors
    ///
    /// When the terminal can't be handed over or taken back.
    fn suspend(&mut self, run: &mut dyn FnMut()) -> io::Result<()>;
}

/// The machine around the wizard.
pub trait System {
    /// The network's state, in words ("connected", ...).
    fn network(&mut self) -> String;

    /// Runs `command` in the plain terminal until the user leaves it.
    ///
    /// # Errors
    ///
    /// Why it couldn't start.
    fn foreground(&mut self, command: &Foreground) -> Result<(), String>;

    /// The disks, read again.
    ///
    /// # Errors
    ///
    /// Why they couldn't be read.
    fn disks(&mut self) -> Result<Vec<Disk>, String>;

    /// What `packages` depend on.
    ///
    /// # Errors
    ///
    /// Why the lookup failed.
    fn package_info(
        &mut self,
        session: &Session,
        packages: &[String],
    ) -> Result<Vec<PackageInfo>, String>;

    /// The packages matching `query`, in the repositories and the AUR.
    ///
    /// # Errors
    ///
    /// Why the search failed.
    fn package_search(&mut self, session: &Session, query: &str) -> Result<Vec<Found>, String>;

    /// Copies `item`'s configs to the live system, fitted to the machine; the files to edit.
    ///
    /// # Errors
    ///
    /// Why they couldn't be copied.
    fn stage(
        &mut self,
        session: &mut Session,
        item: &Item,
        answers: &Answers,
    ) -> Result<Vec<PathBuf>, String>;

    /// The editor to open configs with, if there is one.
    fn editor(&mut self) -> Option<Vec<String>>;

    /// Starts running `plan` in the background; it reports through [`System::updates`].
    fn install(&mut self, plan: Plan, session: &Session);

    /// What the install reported since the last call, oldest first.
    fn updates(&mut self) -> Vec<Update>;
}

/// Runs until the user quits; the request left to carry out once the terminal is
/// restored (print the plan, reboot).
///
/// # Errors
///
/// The terminal's, when it can't be drawn, read, handed over or taken back.
pub fn run(
    w: &mut Wizard,
    terminal: &mut dyn Terminal,
    system: &mut dyn System,
) -> io::Result<Option<Request>> {
    while !w.quit {
        w.width = terminal.width()?;
        terminal.draw(w)?;
        // Install events arrive in bursts; take them all before redrawing.
        for update in system.updates() {
            match update {
                Update::Event(e) => w.event(&e),
                Update::Done(r) => {
                    match &r {
                        Ok(()) => tracing::info!("install finished"),
                        Err(e) => tracing::error!("install failed: {e}"),
                    }
                    w.finished(r);
                }
            }
        }
        if let Some(k) = terminal.poll_key(INPUT_POLL)? {
            w.key(k);
        }
        match w.request.take() {
            Some(Request::Network) => {
                if w.session.demo {
                    w.network = "demo: nmtui is not started".into();
                } else {
                    let r = foreground(terminal, system, &Foreground::Network)?;
                    w.network = match r {
                        Ok(()) => system.network(),
                        Err(e) => format!("cannot run nmtui: {e}"),
                    };
                }
            }
            Some(Request::Partition(disk)) => {
                if w.session.demo {
                    w.status = Some((format!("demo: cfdisk {disk} is not started"), false));
                } else {
                    let r = foreground(terminal, system, &Foreground::Partition(disk))?;
                    match (r, system.disks()) {
                        (Err(e), _) => w.status = Some((format!("cannot run cfdisk: {e}"), true)),
                        (_, Err(e)) => w.status = Some((e, true)),
                        (Ok(()), Ok(disks)) => w.disks_changed(disks),
                    }
                }
            }
            Some(Request::Install(plan)) => {
                tracing::info!(
                    steps = plan.steps.len(),
                    actions = plan.len(),
                    demo = w.session.demo,
                    "install starts"
                );
                system.install(*plan, &w.session);
            }
            Some(Request::Info(title, pkgs)) => {
                terminal.draw(w)?;
                let found = system.package_info(&w.session, &pkgs);
                w.show_info(&title, found);
            }
            Some(Request::Search(q)) => {
                terminal.draw(w)?;
                let found = system.package_search(&w.session, &q);
                w.show_search(q, found);
            }
            Some(Request::EditConfig(r)) => edit_config(w, terminal, system, &r)?,
            other => w.request = other,
        }
    }
    Ok(w.request.take())
}

/// Runs `command` with the terminal handed over: its own result inside the terminal's.
fn foreground(
    terminal: &mut dyn Terminal,
    system: &mut dyn System,
    command: &Foreground,
) -> io::Result<Result<(), String>> {
    let mut result = Ok(());
    terminal.suspend(&mut || result = system.foreground(command))?;
    Ok(result)
}

/// Stages an item's configs and opens them in an editor, outside the TUI.
fn edit_config(
    w: &mut Wizard,
    terminal: &mut dyn Terminal,
    system: &mut dyn System,
    r: &libcachyinstall::catalog::ItemRef,
) -> io::Result<()> {
    let Some(item) = w.session.catalog.item(r).cloned() else {
        return Ok(());
    };
    // The demo too: the files go to its own directory, nothing is installed.
    w.status = Some((
        "copying the config (cloning it the first time)...".into(),
        false,
    ));
    terminal.draw(w)?;
    let answers = w.answers();
    let files = match system.stage(&mut w.session, &item, &answers) {
        Ok(f) => f,
        Err(e) => {
            w.status = Some((e, true));
            return Ok(());
        }
    };
    let Some(editor) = system.editor() else {
        w.status = Some(("no editor found (set EDITOR)".into(), true));
        return Ok(());
    };
    let name = editor[0].clone();
    let res = foreground(terminal, system, &Foreground::Edit { editor, files })?;
    let picked = w.answers().selection(&w.session.catalog).contains(r);
    w.status = Some(match res {
        Err(e) => (format!("cannot run {name}: {e}"), true),
        Ok(()) if picked => ("edited: this copy is installed (C drops it)".into(), false),
        Ok(()) => (
            "edited: pick the item to install it (C drops the edits)".into(),
            false,
        ),
    });
    Ok(())
}
