//! The TUI's start-up: the wizard, the real ports (the terminal, the machine) and the loop
//! (`ui::run`); then what is left once the terminal is restored (print the plan, reboot).

use std::io;
use std::process::Command;

use crate::app::Session;
use crate::screens::wizard::{Request, Wizard};

mod system;
mod terminal;

/// Runs the TUI until the user quits, then carries out what's left (print, reboot).
///
/// # Errors
///
/// When the terminal can't be set up, drawn, read or restored.
pub fn run(session: Session) -> io::Result<()> {
    let mut system = system::Machine::default();
    let mut w = Wizard::new(session);
    w.network = if w.session.demo {
        "demo".into()
    } else {
        system::network_state()
    };
    let mut terminal = terminal::Crossterm::enter()?;
    let res = crate::ui::run(&mut w, &mut terminal, &mut system);
    terminal.leave()?;
    match res? {
        Some(Request::PrintAndQuit(script)) => print!("{script}"),
        Some(Request::Reboot) => {
            let _ = Command::new("systemctl").arg("reboot").status();
        }
        _ => {}
    }
    Ok(())
}
