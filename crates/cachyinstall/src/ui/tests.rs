use std::path::PathBuf;

use cachyinstall_core::catalog::ItemRef;
use cachyinstall_core::runner::Event;
use ratatui::crossterm::event::KeyCode;

use super::{Foreground, Update, run};
use crate::screens::wizard::fields::{FieldId, Page};
use crate::screens::wizard::{Popup, Request, Wizard};
use crate::testing::{FakeSystem, FakeTerminal, Log, key, quit, ready, typed};

/// Runs `w` with `keys` and `system` set up by `setup`; the log and the result.
fn drive(
    w: &mut Wizard,
    keys: Vec<Option<ratatui::crossterm::event::KeyEvent>>,
    setup: impl FnOnce(&mut FakeSystem),
) -> (Vec<String>, std::io::Result<Option<Request>>) {
    let log = Log::default();
    let mut terminal = FakeTerminal::new(keys, &log);
    terminal.width = 77;
    let mut system = FakeSystem::new(&log);
    setup(&mut system);
    let res = run(w, &mut terminal, &mut system);
    let log = log.borrow().clone();
    (log, res)
}

/// Puts the cursor on `id`, on `page`.
fn focus(w: &mut Wizard, page: Page, id: FieldId) {
    w.go(page);
    let i = w.fields().iter().position(|f| f.id == id).unwrap();
    w.cursor[w.page.index()] = i;
}

#[test]
fn it_draws_each_turn_until_the_user_quits() {
    let mut w = ready(true);
    let mut keys = vec![None];
    keys.extend(quit());
    let (log, res) = drive(&mut w, keys, |_| {});
    assert_eq!(res.unwrap(), None);
    assert_eq!(log, ["draw ", "draw ", "draw "]);
    assert!(w.quit);
    assert_eq!(w.width, 77, "the wizard knows the terminal's width");
}

#[test]
fn the_terminal_failing_ends_the_loop_with_its_error() {
    let mut w = ready(true);
    let (_, res) = drive(&mut w, Vec::new(), |_| {});
    assert_eq!(res.unwrap_err().to_string(), "the key script ended");
}

#[test]
fn the_demo_starts_neither_nmtui_nor_cfdisk() {
    let mut w = ready(true);
    w.request = Some(Request::Network);
    let (log, _) = drive(&mut w, quit(), |_| {});
    assert_eq!(w.network, "demo: nmtui is not started");

    let mut w = ready(true);
    w.request = Some(Request::Partition("/dev/sda".into()));
    let (log2, _) = drive(&mut w, quit(), |_| {});
    assert_eq!(
        w.status,
        Some(("demo: cfdisk /dev/sda is not started".into(), false))
    );
    for l in log.iter().chain(&log2) {
        assert!(l.starts_with("draw"), "{l}");
    }
}

#[test]
fn nmtui_runs_in_the_plain_terminal_then_the_network_is_read_again() {
    let mut w = ready(false);
    focus(&mut w, Page::Welcome, FieldId::Network);
    let mut keys = vec![key(KeyCode::Enter)];
    keys.extend(quit());
    let (log, _) = drive(&mut w, keys, |s| s.network = "connected now".into());
    assert_eq!(
        log[1..5],
        ["suspend", "foreground Network", "resume", "network"]
    );
    assert_eq!(w.network, "connected now");
}

#[test]
fn nmtui_that_does_not_start_says_why() {
    let mut w = ready(false);
    w.request = Some(Request::Network);
    let (log, _) = drive(&mut w, quit(), |s| {
        s.foreground_error = Some("not found".into())
    });
    assert_eq!(w.network, "cannot run nmtui: not found");
    assert!(!log.contains(&"network".to_owned()));
}

#[test]
fn cfdisk_runs_then_the_disks_are_read_again() {
    let mut w = ready(false);
    w.request = Some(Request::Partition("/dev/sda".into()));
    let (log, _) = drive(&mut w, quit(), |_| {});
    assert_eq!(
        log[1..5],
        [
            "suspend",
            "foreground Partition(\"/dev/sda\")",
            "resume",
            "disks"
        ]
    );
    assert_eq!(w.status, Some(("partitions read again".into(), false)));

    let mut w = ready(false);
    w.request = Some(Request::Partition("/dev/sda".into()));
    let (_, res) = drive(&mut w, quit(), |s| s.foreground_error = Some("gone".into()));
    assert!(res.is_ok());
    assert_eq!(w.status, Some(("cannot run cfdisk: gone".into(), true)));

    let mut w = ready(false);
    w.request = Some(Request::Partition("/dev/sda".into()));
    let (_, res) = drive(&mut w, quit(), |s| s.disks = Err("lsblk failed".into()));
    assert!(res.is_ok());
    assert_eq!(w.status, Some(("lsblk failed".into(), true)));
}

#[test]
fn the_install_runs_elsewhere_and_its_reports_reach_the_progress_page() {
    let mut w = ready(true);
    focus(&mut w, Page::Summary, FieldId::Install);
    let mut keys = vec![key(KeyCode::Enter)];
    keys.extend(typed("yes"));
    keys.push(key(KeyCode::Enter));
    keys.extend([None, None]);
    keys.push(key(KeyCode::Enter));
    let (log, res) = drive(&mut w, keys, |s| {
        s.reports = [
            vec![Update::Event(Event::Step {
                index: 0,
                title: "Partition".into(),
            })],
            vec![Update::Done(Ok(()))],
        ]
        .into();
    });
    assert_eq!(res.unwrap(), None);
    assert!(log.iter().any(|l| l.starts_with("install ")), "{log:?}");
    let i = w.install.as_ref().unwrap();
    assert_eq!(i.result, Some(Ok(())));
    assert_eq!(i.log.first().map(String::as_str), Some("==> [1] Partition"));
    // The demo ends with Enter.
    assert!(w.quit);
}

#[test]
fn lookups_run_in_background_and_can_be_cancelled_with_esc() {
    let mut w = ready(true);
    w.go(Page::Packages);
    let mut keys = vec![key(KeyCode::Char('f'))];
    keys.extend(typed("vim"));
    keys.push(key(KeyCode::Enter));
    // Next turn delivers the async search update; Esc closes the search popup.
    keys.push(key(KeyCode::Esc));
    keys.extend(quit());
    let (log, _) = drive(&mut w, keys, |_| {});
    let at = log.iter().position(|l| l == "search vim").unwrap();
    assert_eq!(log[at + 1], "draw ");

    let mut w = ready(true);
    w.request = Some(Request::Info("x/y".into(), vec!["vim".into()]));
    let (log, _) = drive(&mut w, vec![None, None], |_| {});
    assert_eq!(log[..3], ["draw ", "info vim", "draw "]);
    assert!(matches!(w.popup, Some(Popup::Text { .. })));

    // Slow lookup: TUI stays responsive, Esc cancels it, and a late result is ignored.
    let mut w = ready(true);
    w.go(Page::Packages);
    w.request = Some(Request::Info("aur/paru".into(), vec!["paru".into()]));
    let mut keys = vec![None, key(KeyCode::Esc), None];
    keys.extend(quit());
    let (log, _) = drive(&mut w, keys, |s| {
        s.defer_lookups = true;
        s.reports = [
            vec![],
            vec![],
            vec![Update::Info {
                id: 1,
                title: "aur/paru".into(),
                result: Ok(vec![cachyinstall_core::query::PackageInfo {
                    name: "paru".into(),
                    ..Default::default()
                }]),
            }],
        ]
        .into();
    });
    assert!(log.contains(&"info paru".to_owned()), "{log:?}");
    assert!(
        !matches!(w.popup, Some(Popup::Text { .. })),
        "cancelled lookup must not open an info popup: {:?}",
        w.popup
    );
    assert_eq!(w.status, Some(("lookup cancelled".into(), false)));
}

fn paru_config() -> Request {
    Request::EditConfig(ItemRef::new("aur-helper", "paru-config"))
}

#[test]
fn configs_are_staged_then_edited_in_the_plain_terminal() {
    let mut w = ready(true);
    w.request = Some(paru_config());
    let (log, _) = drive(&mut w, quit(), |_| {});
    let files = vec![PathBuf::from("/tmp/x.conf")];
    let edit = Foreground::Edit {
        editor: vec!["hx".into()],
        files,
    };
    assert_eq!(
        log[1..7],
        [
            "draw copying the config (cloning it the first time)...".to_owned(),
            "stage paru-config".into(),
            "editor".into(),
            "suspend".into(),
            format!("foreground {edit:?}"),
            "resume".into(),
        ]
    );
    assert_eq!(
        w.status,
        Some((
            "edited: pick the item to install it (C drops the edits)".into(),
            false
        ))
    );
}

#[test]
fn editing_a_config_stops_at_the_first_failure() {
    let mut w = ready(true);
    w.request = Some(paru_config());
    let (log, _) = drive(&mut w, quit(), |s| s.staged = Err("clone failed".into()));
    assert_eq!(w.status, Some(("clone failed".into(), true)));
    assert!(!log.contains(&"editor".to_owned()));

    let mut w = ready(true);
    w.request = Some(paru_config());
    let (log, _) = drive(&mut w, quit(), |s| s.editor = None);
    assert_eq!(
        w.status,
        Some(("no editor found (set EDITOR)".into(), true))
    );
    assert!(!log.contains(&"suspend".to_owned()));

    let mut w = ready(true);
    w.request = Some(paru_config());
    let (_, res) = drive(&mut w, quit(), |s| {
        s.foreground_error = Some("not found".into())
    });
    assert!(res.is_ok());
    assert_eq!(w.status, Some(("cannot run hx: not found".into(), true)));
}

#[test]
fn a_dry_run_leaves_the_plan_to_print() {
    let mut w = ready(true);
    w.session.dry_run = true;
    focus(&mut w, Page::Summary, FieldId::Install);
    let (_, res) = drive(&mut w, vec![key(KeyCode::Enter)], |_| {});
    assert!(matches!(res.unwrap(), Some(Request::PrintAndQuit(s)) if s.contains("pacstrap")));
}
