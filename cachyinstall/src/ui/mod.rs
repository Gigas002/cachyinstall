//! The interactive installer: a wizard of pages, then a progress page.

mod fields;
mod render;
mod wizard;

use std::io;
use std::process::Command;
use std::sync::mpsc;
use std::time::Duration;

use libcachyinstall::runner::{self, Event};
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event as TermEvent, KeyEventKind};

use crate::app::Session;
use wizard::{Request, Wizard};

/// What the install thread sends.
enum Msg {
    Event(Event),
    Done(Result<(), String>),
}

/// Runs the TUI until the user quits, then carries out what's left (print, reboot).
pub fn run(session: Session) -> io::Result<()> {
    let mut w = Wizard::new(session);
    w.network = network_state(w.session.demo);
    let mut term = ratatui::try_init()?;
    let res = event_loop(&mut term, &mut w);
    ratatui::try_restore()?;
    res?;
    match w.request.take() {
        Some(Request::PrintAndQuit(script)) => print!("{script}"),
        Some(Request::Reboot) => {
            let _ = Command::new("systemctl").arg("reboot").status();
        }
        _ => {}
    }
    Ok(())
}

fn event_loop(term: &mut DefaultTerminal, w: &mut Wizard) -> io::Result<()> {
    let (tx, rx) = mpsc::channel::<Msg>();
    while !w.quit {
        w.width = term.size()?.width;
        term.draw(|f| render::draw(f, w))?;
        // Install events arrive in bursts; take them all before redrawing.
        while let Ok(m) = rx.try_recv() {
            match m {
                Msg::Event(e) => w.event(&e),
                Msg::Done(r) => {
                    match &r {
                        Ok(()) => tracing::info!("install finished"),
                        Err(e) => tracing::error!("install failed: {e}"),
                    }
                    w.finished(r);
                }
            }
        }
        if event::poll(Duration::from_millis(80))?
            && let TermEvent::Key(k) = event::read()?
            && k.kind == KeyEventKind::Press
        {
            w.key(k);
        }
        match w.request.take() {
            Some(Request::Network) => {
                if w.session.demo {
                    w.network = "demo: nmtui is not started".into();
                } else {
                    ratatui::try_restore()?;
                    let r = Command::new("nmtui").status();
                    *term = ratatui::try_init()?;
                    term.clear()?;
                    w.network = match r {
                        Ok(_) => network_state(false),
                        Err(e) => format!("cannot run nmtui: {e}"),
                    };
                }
            }
            Some(Request::Partition(disk)) => {
                if w.session.demo {
                    w.status = Some((format!("demo: cfdisk {disk} is not started"), false));
                } else {
                    ratatui::try_restore()?;
                    let r = Command::new("cfdisk").arg(&disk).status();
                    // The kernel may still be rereading the table.
                    let _ = Command::new("udevadm").arg("settle").status();
                    *term = ratatui::try_init()?;
                    term.clear()?;
                    match (r, libcachyinstall::hardware::probe_disks()) {
                        (Err(e), _) => w.status = Some((format!("cannot run cfdisk: {e}"), true)),
                        (_, Err(e)) => w.status = Some((e.to_string(), true)),
                        (Ok(_), Ok(disks)) => w.disks_changed(disks),
                    }
                }
            }
            Some(Request::Install(plan)) => {
                let tx = tx.clone();
                let target = w.session.context.target.clone();
                let mut r = w.session.runner(Duration::from_millis(60));
                tracing::info!(
                    steps = plan.steps.len(),
                    actions = plan.len(),
                    demo = w.session.demo,
                    "install starts"
                );
                std::thread::spawn(move || {
                    let res = runner::execute(&plan, &target, r.as_mut(), &mut |e| {
                        tracing::info!("{}", crate::app::event_line(&e));
                        let _ = tx.send(Msg::Event(e));
                    });
                    let _ = tx.send(Msg::Done(res.map_err(|e| e.to_string())));
                });
            }
            Some(Request::Info(title, pkgs)) => {
                term.draw(|f| render::draw(f, w))?;
                let found = w.session.package_info(&pkgs);
                w.show_info(&title, found);
            }
            Some(Request::Search(q)) => {
                term.draw(|f| render::draw(f, w))?;
                let found = w.session.package_search(&q);
                w.show_search(q, found);
            }
            other => w.request = other,
        }
    }
    Ok(())
}

/// "connected" / "no connection", from NetworkManager.
fn network_state(demo: bool) -> String {
    if demo {
        return "demo".into();
    }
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

#[cfg(test)]
mod tests;
