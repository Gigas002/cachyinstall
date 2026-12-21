use std::collections::BTreeSet;

use cachyinstall_core::answers::{Answers, Filesystem, Layout, SwapMode};
use cachyinstall_core::catalog::{Catalog, ItemRef};
use cachyinstall_core::hardware::Hardware;
use cachyinstall_core::plan::Context;
use cachyinstall_core::runner::Event;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::fields::{FieldId, Page};
use super::{Popup, REQUIRED, Request, StepState, Wizard};
use crate::app::Session;

const EXAMPLE: &str = include_str!("../../../../../examples/answers.toml");

fn session(answers: Answers) -> Session {
    Session {
        catalog: Catalog::builtin(),
        answers,
        hardware: Hardware::demo(),
        context: Context {
            target: "/mnt".into(),
            machine_id: "0".repeat(32),
            root_uuid: "00000000-0000-4000-8000-000000000000".into(),
            run_dir: "/run/cachyinstall".into(),
            staged: Vec::new(),
        },
        demo: true,
        dry_run: false,
        log: None,
    }
}

fn blank() -> Wizard {
    Wizard::new(session(Answers::default()))
}

fn ready() -> Wizard {
    Wizard::new(session(Answers::parse(EXAMPLE, "example").unwrap()))
}

fn press(w: &mut Wizard, code: KeyCode) {
    w.key(KeyEvent::new(code, KeyModifiers::NONE));
}

fn typing(w: &mut Wizard, s: &str) {
    for c in s.chars() {
        press(w, KeyCode::Char(c));
    }
}

/// Puts the cursor on a field of the current page.
fn focus(w: &mut Wizard, id: FieldId) {
    let i = w
        .fields()
        .iter()
        .position(|f| f.id == id)
        .expect("field on this page");
    w.cursor[w.page.index()] = i;
}

fn value(w: &Wizard, id: FieldId) -> String {
    w.fields()
        .into_iter()
        .find(|f| f.id == id)
        .expect("field")
        .value
}

/// Where the item with this id is in the right pane.
fn item_at(w: &Wizard, id: &str) -> usize {
    w.visible_items().iter().position(|r| r.item == id).unwrap()
}

fn screen(w: &Wizard, width: u16, height: u16) -> String {
    let mut t = Terminal::new(TestBackend::new(width, height)).unwrap();
    t.draw(|f| super::view::draw(f, &super::view_model::WizardVm::new(w)))
        .unwrap();
    let b = t.backend().buffer();
    (0..height)
        .map(|y| (0..width).map(|x| b[(x, y)].symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn tab_walks_the_pages_but_never_into_install() {
    let mut w = blank();
    for _ in 0..20 {
        press(&mut w, KeyCode::Tab);
    }
    assert_eq!(w.page, Page::Summary);
    press(&mut w, KeyCode::BackTab);
    assert_eq!(w.page, Page::User);
    for _ in 0..20 {
        press(&mut w, KeyCode::BackTab);
    }
    assert_eq!(w.page, Page::Welcome);
}

#[test]
fn cycling_disks_skips_the_one_in_use() {
    let mut w = blank();
    w.go(Page::Disk);
    focus(&mut w, FieldId::WipeDisk);
    let mut seen = Vec::new();
    for _ in 0..8 {
        press(&mut w, KeyCode::Right);
        let Layout::Wipe { disk, .. } = &w.session.answers.disk else {
            panic!()
        };
        seen.push(disk.device.clone());
    }
    assert!(!seen.iter().any(|d| d == "/dev/sdc"), "{seen:?}");
    assert!(seen.iter().any(|d| d == "/dev/nvme0n1"));
}

#[test]
fn picking_the_disk_in_use_from_the_list_is_refused() {
    let mut w = blank();
    w.go(Page::Disk);
    focus(&mut w, FieldId::WipeDisk);
    press(&mut w, KeyCode::Enter);
    typing(&mut w, "sdc");
    press(&mut w, KeyCode::Enter);
    let Layout::Wipe { disk, .. } = &w.session.answers.disk else {
        panic!()
    };
    assert_eq!(disk.device, "");
    assert!(
        w.status
            .as_ref()
            .is_some_and(|(m, err)| *err && m.contains("in use"))
    );
}

#[test]
fn extra_disks_leave_out_the_main_disk_and_disks_in_use() {
    let mut w = blank();
    w.go(Page::Disk);
    focus(&mut w, FieldId::WipeDisk);
    press(&mut w, KeyCode::Right); // nvme0n1 -> sda
    focus(&mut w, FieldId::ExtraDisks);
    press(&mut w, KeyCode::Enter);
    // Pick every disk.
    for _ in 0..4 {
        press(&mut w, KeyCode::Char(' '));
        press(&mut w, KeyCode::Down);
    }
    press(&mut w, KeyCode::Enter);
    let Layout::Wipe { disk, extra, .. } = &w.session.answers.disk else {
        panic!()
    };
    let extra: Vec<&str> = extra.iter().map(|m| m.device.as_str()).collect();
    assert_eq!(disk.device, "/dev/sda");
    assert_eq!(extra, ["/dev/nvme0n1", "/dev/sdb"]);
}

#[test]
fn text_fields_edit_cancel_and_clear() {
    let mut w = blank();
    w.go(Page::Locale);
    focus(&mut w, FieldId::Hostname);
    press(&mut w, KeyCode::Enter);
    typing(&mut w, "-box");
    press(&mut w, KeyCode::Enter);
    assert_eq!(w.session.answers.hostname, "cachyos-box");
    press(&mut w, KeyCode::Enter);
    typing(&mut w, "zzz");
    press(&mut w, KeyCode::Esc);
    assert_eq!(
        w.session.answers.hostname, "cachyos-box",
        "Esc keeps the old value"
    );
    press(&mut w, KeyCode::Enter);
    w.key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
    typing(&mut w, "new");
    press(&mut w, KeyCode::Enter);
    assert_eq!(w.session.answers.hostname, "new");
}

#[test]
fn bad_numbers_are_reported_not_stored() {
    let mut w = blank();
    w.go(Page::Disk);
    focus(&mut w, FieldId::EspSize);
    press(&mut w, KeyCode::Enter);
    typing(&mut w, "x");
    press(&mut w, KeyCode::Enter);
    let Layout::Wipe { esp_size_mib, .. } = &w.session.answers.disk else {
        panic!()
    };
    assert_eq!(*esp_size_mib, 2048);
    assert!(
        w.status
            .as_ref()
            .is_some_and(|(m, err)| *err && m.contains("MiB"))
    );
}

#[test]
fn encryption_shows_passphrases_and_checks_they_match() {
    let mut w = ready();
    w.go(Page::Filesystem);
    focus(&mut w, FieldId::BcEncrypted);
    press(&mut w, KeyCode::Char(' '));
    assert!(w.session.answers.bcachefs.encrypted);
    focus(&mut w, FieldId::BcPassphrase);
    press(&mut w, KeyCode::Enter);
    typing(&mut w, "one");
    press(&mut w, KeyCode::Enter);
    focus(&mut w, FieldId::BcPassphrase2);
    press(&mut w, KeyCode::Enter);
    typing(&mut w, "two");
    press(&mut w, KeyCode::Enter);
    assert!(
        w.problems()
            .iter()
            .any(|p| p.contains("passphrases don't match"))
    );
    assert_eq!(value(&w, FieldId::BcPassphrase), "********", "never shown");
    // Turning it off removes the rows; the cursor stays on the page.
    focus(&mut w, FieldId::BcEncrypted);
    press(&mut w, KeyCode::Char(' '));
    assert!(w.fields().iter().all(|f| f.id != FieldId::BcPassphrase));
    assert!(w.cursor[w.page.index()] < w.fields().len());
}

#[test]
fn bcachefs_choices_use_default_for_unset() {
    let mut w = ready();
    // siphash by default.
    assert_eq!(
        w.session.answers.bcachefs.str_hash.as_deref(),
        Some("siphash")
    );
    w.session.answers.bcachefs.str_hash = None;
    w.go(Page::Filesystem);
    focus(&mut w, FieldId::BcStrHash);
    assert_eq!(value(&w, FieldId::BcStrHash), "default");
    press(&mut w, KeyCode::Right);
    assert_eq!(
        w.session.answers.bcachefs.str_hash.as_deref(),
        Some("crc32c")
    );
    press(&mut w, KeyCode::Left);
    assert_eq!(w.session.answers.bcachefs.str_hash, None);
}

#[test]
fn device_labels_turn_on_targets() {
    let mut w = ready();
    w.go(Page::Filesystem);
    assert!(w.fields().iter().all(|f| f.id != FieldId::BcForeground));
    focus(&mut w, FieldId::MemberLabel(0));
    press(&mut w, KeyCode::Enter);
    typing(&mut w, "ssd");
    press(&mut w, KeyCode::Enter);
    focus(&mut w, FieldId::BcForeground);
    press(&mut w, KeyCode::Right);
    assert_eq!(
        w.session.answers.bcachefs.foreground_target.as_deref(),
        Some("ssd")
    );
}

#[test]
fn journal_replicas_and_failure_domains_are_edited_on_the_filesystem_page() {
    let mut w = ready();
    w.go(Page::Filesystem);
    focus(&mut w, FieldId::BcJournalReplicas);
    press(&mut w, KeyCode::Right);
    assert_eq!(w.session.answers.bcachefs.journal_replicas, Some(1));
    focus(&mut w, FieldId::MemberFailureDomain(0));
    press(&mut w, KeyCode::Enter);
    typing(&mut w, "shelf1");
    press(&mut w, KeyCode::Enter);
    assert_eq!(
        w.session.answers.members()[0].failure_domain.as_deref(),
        Some("shelf1")
    );
}

#[test]
fn passwords_must_match() {
    let mut w = ready();
    w.go(Page::User);
    focus(&mut w, FieldId::Password);
    press(&mut w, KeyCode::Enter);
    typing(&mut w, "abc");
    press(&mut w, KeyCode::Enter);
    assert!(
        w.session.answers.user.password_hash.is_none(),
        "typing a password drops the file's hash"
    );
    assert!(
        w.problems()
            .iter()
            .any(|p| p == "the passwords don't match")
    );
    focus(&mut w, FieldId::Password2);
    press(&mut w, KeyCode::Enter);
    typing(&mut w, "abc");
    press(&mut w, KeyCode::Enter);
    assert!(w.problems().is_empty(), "{:?}", w.problems());
}

#[test]
fn single_choice_categories_keep_one_pick() {
    let mut w = blank();
    w.go(Page::Packages);
    let dm = w
        .package_categories()
        .iter()
        .position(|c| c.id == "display-manager")
        .unwrap();
    w.packages.category = dm;
    w.packages.on_items = true;
    // tuigreet is the second item.
    press(&mut w, KeyCode::Down);
    press(&mut w, KeyCode::Char(' '));
    let picked: Vec<&ItemRef> = w
        .selection
        .iter()
        .filter(|r| r.category == "display-manager")
        .collect();
    assert_eq!(picked, [&ItemRef::new("display-manager", "tuigreet")]);
    // Toggling it again keeps it (a single choice can't be empty).
    press(&mut w, KeyCode::Char(' '));
    assert!(
        w.selection
            .contains(&ItemRef::new("display-manager", "tuigreet"))
    );
    // Its config is a checkbox next to it, not a choice.
    assert!(screen(&w, 100, 30).contains("[ ]   └ tuigreet config"));
}

#[test]
fn aur_helpers_are_checkboxes_and_paru_is_preferred() {
    let mut w = blank();
    // paru is picked by default.
    assert!(w.selection.contains(&ItemRef::new("aur-helper", "paru")));
    w.toggle_item(&ItemRef::new("aur-helper", "yay"));
    let r = w.session.catalog.resolve(&w.selection).unwrap();
    assert_eq!(
        r.aur_helper,
        Some(cachyinstall_core::catalog::AurHelper::Paru)
    );
    assert!(r.packages.contains("yay") && r.packages.contains("paru"));
}

#[test]
fn a_picks_nothing_and_d_restores_the_defaults() {
    let mut w = blank();
    w.go(Page::Packages);
    w.packages.category = w
        .package_categories()
        .iter()
        .position(|c| c.id == "disk-usage")
        .unwrap();
    let before = w.selection.clone();
    press(&mut w, KeyCode::Char('a'));
    assert_eq!(w.selection, before);
    press(&mut w, KeyCode::Char('d'));
    assert_eq!(w.selection, w.session.catalog.defaults());
}

#[test]
fn search_spans_categories_and_esc_clears_it() {
    let mut w = blank();
    w.go(Page::Packages);
    press(&mut w, KeyCode::Char('/'));
    typing(&mut w, "fish");
    press(&mut w, KeyCode::Enter);
    let found = w.visible_items();
    assert!(found.iter().any(|r| r.category == "shells"));
    assert!(found.iter().any(|r| r.category == "shell"));
    press(&mut w, KeyCode::Char(' '));
    assert!(w.selection.contains(&found[0]));
    press(&mut w, KeyCode::Esc);
    assert!(w.packages.filter.is_empty());
    assert_eq!(
        w.page,
        Page::Packages,
        "the first Esc only clears the search"
    );
}

#[test]
fn extra_packages_are_split_on_spaces() {
    let mut w = blank();
    w.go(Page::Packages);
    press(&mut w, KeyCode::Char('e'));
    typing(&mut w, "htop  btop");
    press(&mut w, KeyCode::Enter);
    assert_eq!(w.session.answers.packages.extra, ["htop", "btop"]);
}

#[test]
fn install_needs_the_problems_fixed() {
    let mut w = blank();
    w.go(Page::Summary);
    focus(&mut w, FieldId::Install);
    press(&mut w, KeyCode::Enter);
    let Some(Popup::Text { title, lines, .. }) = &w.popup else {
        panic!("expected problems popup, got {:?}", w.popup);
    };
    assert!(title.contains("problem(s) to fix first"), "{title}");
    assert!(!lines.is_empty());
    assert!(
        w.status
            .as_ref()
            .is_some_and(|(m, err)| *err && m.starts_with("fix "))
    );
}

#[test]
fn install_needs_yes_typed() {
    let mut w = ready();
    w.go(Page::Summary);
    focus(&mut w, FieldId::Install);
    press(&mut w, KeyCode::Enter);
    let Some(Popup::ConfirmInstall { warnings, .. }) = &w.popup else {
        panic!("{:?}", w.popup)
    };
    assert!(
        warnings
            .iter()
            .any(|x| x == "ERASE the whole disk /dev/sda")
    );
    typing(&mut w, "no");
    // The typed word shows in the popup, not only on the bottom line.
    let popup_rows: Vec<String> = screen(&w, 100, 30)
        .lines()
        .filter(|l| l.contains(" > "))
        .map(str::to_owned)
        .collect();
    assert!(
        popup_rows.iter().any(|l| l.contains(" > no_")),
        "{popup_rows:?}"
    );
    press(&mut w, KeyCode::Enter);
    assert!(w.popup.is_none() && w.install.is_none());

    press(&mut w, KeyCode::Enter);
    typing(&mut w, "yes");
    press(&mut w, KeyCode::Enter);
    assert_eq!(w.page, Page::Install);
    assert!(matches!(w.request, Some(Request::Install(_))));
}

#[test]
fn dry_run_prints_the_plan_instead() {
    let mut s = session(Answers::parse(EXAMPLE, "example").unwrap());
    s.demo = false;
    s.dry_run = true;
    let mut w = Wizard::new(s);
    w.go(Page::Summary);
    focus(&mut w, FieldId::Install);
    press(&mut w, KeyCode::Enter);
    assert!(w.quit);
    let Some(Request::PrintAndQuit(script)) = &w.request else {
        panic!()
    };
    assert!(script.starts_with("#!/usr/bin/env bash"));
}

#[test]
fn progress_follows_events_and_ctrl_c_is_refused_while_running() {
    let mut w = ready();
    w.go(Page::Summary);
    focus(&mut w, FieldId::Install);
    press(&mut w, KeyCode::Enter);
    typing(&mut w, "yes");
    press(&mut w, KeyCode::Enter);
    w.event(&Event::Step {
        index: 2,
        title: "x".into(),
    });
    let st: Vec<StepState> = w
        .install
        .as_ref()
        .unwrap()
        .steps
        .iter()
        .map(|s| s.1)
        .collect();
    assert_eq!(
        &st[..4],
        [
            StepState::Done,
            StepState::Done,
            StepState::Running,
            StepState::Waiting
        ]
    );
    w.key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    assert!(w.popup.is_none() && !w.quit);
    w.finished(Err("boom".into()));
    let i = w.install.as_ref().unwrap();
    assert_eq!(i.steps[2].1, StepState::Failed);
    assert_eq!(i.log.last().unwrap(), "error: boom");
    press(&mut w, KeyCode::Char('q'));
    assert!(w.quit);
}

#[test]
fn quit_asks_first() {
    let mut w = blank();
    press(&mut w, KeyCode::Char('q'));
    assert_eq!(w.popup, Some(Popup::ConfirmQuit));
    press(&mut w, KeyCode::Char('n'));
    assert!(w.popup.is_none() && !w.quit);
    press(&mut w, KeyCode::Esc);
    press(&mut w, KeyCode::Char('y'));
    assert!(w.quit);
}

#[test]
fn f2_saves_answers_without_passwords() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.toml");
    let mut w = ready();
    w.go(Page::User);
    focus(&mut w, FieldId::Password);
    press(&mut w, KeyCode::Enter);
    typing(&mut w, "hunter2");
    press(&mut w, KeyCode::Enter);
    press(&mut w, KeyCode::F(2));
    w.key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
    typing(&mut w, path.to_str().unwrap());
    press(&mut w, KeyCode::Enter);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("hunter2"));
    assert!(Answers::parse(&text, "saved").is_ok());
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
}

#[test]
fn every_page_renders_large_and_tiny() {
    let mut w = ready();
    for page in Page::ALL {
        w.go(page);
        for (x, y) in [(120, 40), (80, 24), (20, 6)] {
            let s = screen(&w, x, y);
            if x == 120 && page != Page::Install {
                assert!(s.contains(page.name()), "{page:?}:\n{s}");
            }
        }
    }
    // Popups too.
    press(&mut w, KeyCode::F(1));
    assert!(screen(&w, 80, 24).contains("Help"));
}

#[test]
fn demo_banner_and_secrets_stay_hidden_on_screen() {
    let mut w = ready();
    w.go(Page::User);
    focus(&mut w, FieldId::Password);
    press(&mut w, KeyCode::Enter);
    typing(&mut w, "hunter2");
    let s = screen(&w, 120, 40);
    assert!(s.contains("DEMO"));
    assert!(!s.contains("hunter2"), "typed secrets show as stars");
    assert!(s.contains("*******"));
}

#[test]
fn install_screen_shows_the_log_tail() {
    let mut w = ready();
    w.go(Page::Summary);
    focus(&mut w, FieldId::Install);
    press(&mut w, KeyCode::Enter);
    typing(&mut w, "yes");
    press(&mut w, KeyCode::Enter);
    for n in 0..100 {
        w.event(&Event::Output(format!("line {n}")));
    }
    w.finished(Ok(()));
    let s = screen(&w, 120, 30);
    assert!(s.contains("line 99"));
    assert!(s.contains("Demo finished"));
    assert!(!s.contains("line 10 "));
}

#[test]
fn ext4_and_xfs_take_their_own_extra_mkfs_arguments() {
    use cachyinstall_core::answers::Filesystem;
    let mut w = ready();
    w.go(Page::Filesystem);
    assert!(w.fields().iter().all(|f| f.id != FieldId::MkfsExtra));
    w.session.answers.filesystem = Filesystem::Ext4;
    focus(&mut w, FieldId::MkfsExtra);
    press(&mut w, KeyCode::Enter);
    typing(&mut w, "-O fast_commit");
    press(&mut w, KeyCode::Enter);
    assert_eq!(w.session.answers.ext4.extra_args, ["-O", "fast_commit"]);
    // Switching to XFS shows XFS's own (empty) arguments, and keeps ext4's.
    w.session.answers.filesystem = Filesystem::Xfs;
    assert_eq!(value(&w, FieldId::MkfsExtra), "");
    assert!(w.session.answers.xfs.extra_args.is_empty());
    assert_eq!(w.session.answers.ext4.extra_args.len(), 2);
}

#[test]
fn every_filesystem_has_its_format_menu() {
    use cachyinstall_core::answers::Filesystem;
    let mut w = ready();
    w.go(Page::Filesystem);
    w.session.answers.filesystem = Filesystem::Ext4;
    focus(&mut w, FieldId::Ext4BlockSize);
    press(&mut w, KeyCode::Right);
    assert_eq!(w.session.answers.ext4.block_size.as_deref(), Some("1024"));
    focus(&mut w, FieldId::Ext4Journal);
    press(&mut w, KeyCode::Enter);
    assert!(!w.session.answers.ext4.journal);
    w.session.answers.filesystem = Filesystem::Xfs;
    focus(&mut w, FieldId::XfsReflink);
    press(&mut w, KeyCode::Enter);
    assert!(!w.session.answers.xfs.reflink);
    w.session.answers.filesystem = Filesystem::Btrfs;
    assert_eq!(value(&w, FieldId::BtrfsCompress), "zstd");
    focus(&mut w, FieldId::BtrfsCompress);
    press(&mut w, KeyCode::Left);
    assert_eq!(w.session.answers.btrfs.compression, "none");
    focus(&mut w, FieldId::BtrfsCsum);
    press(&mut w, KeyCode::Right);
    assert_eq!(w.session.answers.btrfs.checksum.as_deref(), Some("crc32c"));
    // ZFS: pool properties, no mkfs arguments.
    w.session.answers.filesystem = Filesystem::Zfs;
    assert!(w.fields().iter().all(|f| f.id != FieldId::MkfsExtra));
    focus(&mut w, FieldId::ZfsAshift);
    press(&mut w, KeyCode::Right);
    assert_eq!(w.session.answers.zfs.ashift, "13");
    focus(&mut w, FieldId::ZfsAtime);
    press(&mut w, KeyCode::Right);
    assert_eq!(w.session.answers.zfs.atime, "on");
}

#[test]
fn home_folders_are_named_on_the_user_page() {
    let mut w = ready();
    w.go(Page::User);
    assert_eq!(value(&w, FieldId::HomeDir(1)), "downloads");
    focus(&mut w, FieldId::HomeDir(5));
    press(&mut w, KeyCode::Enter);
    typing(&mut w, "Muzyka");
    press(&mut w, KeyCode::Enter);
    assert_eq!(w.session.answers.home_dirs.music, "Muzyka");
    // Without xdg-user-dirs the rows are gone.
    w.selection.retain(|r| r.item != "xdg-user-dirs");
    assert!(
        w.fields()
            .iter()
            .all(|f| !matches!(f.id, FieldId::HomeDir(_)))
    );
}

#[test]
fn picking_follows_requirements_both_ways() {
    let text = r#"
[[category]]
id = "editors"
name = "Editors"

[[category.item]]
id = "helix"

[[category.item]]
id = "helix-config"
packages = []
requires = ["editors/helix"]
"#;
    let mut s = session(Answers::default());
    s.catalog = Catalog::parse(text, "test").unwrap();
    let mut w = Wizard::new(s);
    let helix = ItemRef::new("editors", "helix");
    let config = ItemRef::new("editors", "helix-config");
    w.toggle_item(&config);
    assert!(w.selection.contains(&helix) && w.selection.contains(&config));
    // Unpicking the program unpicks its config.
    w.toggle_item(&helix);
    assert!(w.selection.is_empty(), "{:?}", w.selection);
    assert!(
        w.status
            .as_ref()
            .is_some_and(|(m, _)| m.contains("editors/helix-config"))
    );
    // The config alone can go.
    w.toggle_item(&config);
    w.toggle_item(&config);
    assert_eq!(w.selection, BTreeSet::from([helix]));
    // Drawn under the program it belongs to.
    w.go(Page::Packages);
    w.packages.category = 1;
    assert!(screen(&w, 100, 30).contains("[ ]   └ helix-config"));
}

#[test]
fn a_config_follows_its_single_choice_program() {
    let mut w = blank();
    let tuigreet = ItemRef::new("display-manager", "tuigreet");
    let config = ItemRef::new("display-manager", "tuigreet-config");
    // Picking tuigreet's config makes tuigreet the login screen.
    w.toggle_item(&config);
    assert!(w.selection.contains(&tuigreet) && w.selection.contains(&config));
    assert!(
        !w.selection
            .contains(&ItemRef::new("display-manager", "none"))
    );
    // The config alone can go, keeping the choice.
    w.toggle_item(&config);
    assert!(w.selection.contains(&tuigreet) && !w.selection.contains(&config));
    w.toggle_item(&config);
    // Another choice: tuigreet's config goes with tuigreet.
    w.toggle_item(&ItemRef::new("display-manager", "regreet"));
    assert!(!w.selection.contains(&tuigreet) && !w.selection.contains(&config));
    assert!(w.session.catalog.resolve(&w.selection).is_ok());
}

#[test]
fn kernels_are_checkboxes_with_module_packages_and_source_builds() {
    let mut w = blank();
    w.go(Page::Boot);
    focus(&mut w, FieldId::Kernel(1));
    press(&mut w, KeyCode::Char(' '));
    focus(&mut w, FieldId::Kernel(0));
    press(&mut w, KeyCode::Enter);
    // Unpicking the default leaves the LTS kernel only; the order is the pick order.
    assert_eq!(w.session.answers.boot.kernels, ["linux-cachyos-lts"]);
    focus(&mut w, FieldId::Kernel(0));
    press(&mut w, KeyCode::Char(' '));
    assert_eq!(
        w.session.answers.boot.kernels,
        ["linux-cachyos-lts", "linux-cachyos"]
    );
    focus(&mut w, FieldId::KernelModule(0));
    press(&mut w, KeyCode::Char(' '));
    assert_eq!(w.session.answers.boot.modules, ["nvidia-open"]);
    focus(&mut w, FieldId::SourceKernel(0));
    press(&mut w, KeyCode::Char(' '));
    assert!(w.popup.is_none());
    assert!(
        w.selection
            .contains(&ItemRef::new("kernel-source", "linux-cachyos-bcachefs"))
    );
    let s = screen(&w, 120, 60);
    assert!(s.contains("linux-cachyos-lts") && s.contains("[x]"), "{s}");
    assert!(s.contains("built from source"), "{s}");
}

#[test]
fn swap_fields_follow_the_kind() {
    let mut w = blank();
    w.go(Page::Filesystem);
    // The default on bcachefs, which holds no swap file; a file on ext4.
    assert_eq!(value(&w, FieldId::SwapKind), "zswap + swap partition");
    w.session.answers.filesystem = Filesystem::Ext4;
    assert_eq!(value(&w, FieldId::SwapKind), "zswap + swap file");
    assert_eq!(value(&w, FieldId::ZswapCompressor), "zstd");
    assert_eq!(value(&w, FieldId::ZswapMaxPool), "20");
    assert_eq!(value(&w, FieldId::ZswapShrinker), "[x]");
    assert_eq!(value(&w, FieldId::ZswapAccept), "90");
    assert!(!w.fields().iter().any(|f| f.id == FieldId::ZramSize));
    focus(&mut w, FieldId::ZswapCompressor);
    press(&mut w, KeyCode::Right);
    assert_eq!(w.session.answers.swap.zswap_compressor, "lz4");
    focus(&mut w, FieldId::ZswapShrinker);
    press(&mut w, KeyCode::Char(' '));
    assert!(!w.session.answers.swap.zswap_shrinker);
    focus(&mut w, FieldId::ZswapMaxPool);
    press(&mut w, KeyCode::Enter);
    press_ctrl_u_and_type(&mut w, "0");
    assert!(
        w.status
            .as_ref()
            .is_some_and(|(m, err)| *err && m.contains("1 to 100"))
    );
    press(&mut w, KeyCode::Enter);
    press_ctrl_u_and_type(&mut w, "35");
    assert_eq!(w.session.answers.swap.zswap_max_pool_percent, 35);
    focus(&mut w, FieldId::ZswapAccept);
    press(&mut w, KeyCode::Enter);
    press_ctrl_u_and_type(&mut w, "80");
    assert_eq!(w.session.answers.swap.zswap_accept_threshold_percent, 80);
    // zram has its own fields.
    w.session.answers.swap.mode = Some(SwapMode::Zram);
    assert_eq!(value(&w, FieldId::ZramSize), "ram");
    assert!(!w.fields().iter().any(|f| f.id == FieldId::ZswapCompressor));
    focus(&mut w, FieldId::SwapKind);
    press(&mut w, KeyCode::Right);
    assert_eq!(value(&w, FieldId::SwapKind), "zswap + swap partition");
    assert_eq!(value(&w, FieldId::SwapSize), "8192");
    focus(&mut w, FieldId::SwapSize);
    press(&mut w, KeyCode::Enter);
    press_ctrl_u_and_type(&mut w, "x");
    assert!(
        w.status
            .as_ref()
            .is_some_and(|(m, err)| *err && m.contains("MiB"))
    );
    // Existing partitions: pick the swap partition instead of a size.
    w.session.answers.disk = Layout::Manual {
        esp: String::new(),
        format_esp: false,
        root: vec![],
    };
    assert!(!w.fields().iter().any(|f| f.id == FieldId::SwapSize));
    assert_eq!(value(&w, FieldId::SwapPartition), "(pick)");
}

fn press_ctrl_u_and_type(w: &mut Wizard, s: &str) {
    w.key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
    typing(w, s);
    press(w, KeyCode::Enter);
}

#[test]
fn long_choices_open_as_a_filterable_grid() {
    let mut s = session(Answers::default());
    s.hardware.timezones = (0..300).map(|i| format!("Zone/City{i:03}")).collect();
    s.hardware.timezones.push("UTC".into());
    let mut w = Wizard::new(s);
    w.width = 100;
    w.go(Page::Locale);
    focus(&mut w, FieldId::Timezone);
    press(&mut w, KeyCode::Enter);
    let Some(Popup::Picker(pk)) = &w.popup else {
        panic!("{:?}", w.popup)
    };
    assert!(pk.grid);
    let cols = super::grid_columns(&pk.options, 100);
    assert!(cols >= 5, "{cols} columns");
    let start = pk.index;
    press(&mut w, KeyCode::Down);
    press(&mut w, KeyCode::Right);
    let Some(Popup::Picker(pk)) = &w.popup else {
        panic!()
    };
    assert_eq!(pk.index, (start + cols + 1).min(300));
    // Typing narrows it; the screen shows how many are left.
    w.popup = None;
    press(&mut w, KeyCode::Enter);
    typing(&mut w, "city12");
    let sc = screen(&w, 100, 30);
    assert!(sc.contains("filter: city12_  (10 of 301)"), "{sc}");
    assert!(
        sc.contains("Zone/City120") && sc.contains("Zone/City129"),
        "{sc}"
    );
    press(&mut w, KeyCode::Right);
    press(&mut w, KeyCode::Enter);
    assert_eq!(w.session.answers.locale.timezone, "Zone/City121");
    // Short lists stay plain lists.
    focus(&mut w, FieldId::Keymap);
    press(&mut w, KeyCode::Enter);
    assert!(matches!(&w.popup, Some(Popup::Picker(pk)) if !pk.grid));
}

#[test]
fn environment_variables_are_added_edited_and_removed() {
    let mut w = blank();
    w.session.answers.environment.truncate(1);
    w.go(Page::User);
    assert_eq!(value(&w, FieldId::EnvVar(0)), "PATH=$HOME/.local/bin:$PATH");
    focus(&mut w, FieldId::EnvVar(1));
    press(&mut w, KeyCode::Enter);
    typing(&mut w, "EDITOR=helix");
    press(&mut w, KeyCode::Enter);
    assert_eq!(w.session.answers.environment[1], "EDITOR=helix");
    focus(&mut w, FieldId::EnvVar(2));
    press(&mut w, KeyCode::Enter);
    typing(&mut w, "bad line");
    press(&mut w, KeyCode::Enter);
    assert!(
        w.status
            .as_ref()
            .is_some_and(|(m, err)| *err && m.contains("KEY=value"))
    );
    assert_eq!(w.session.answers.environment.len(), 2);
    focus(&mut w, FieldId::EnvVar(0));
    press(&mut w, KeyCode::Enter);
    press_ctrl_u_and_type(&mut w, "");
    assert_eq!(w.session.answers.environment, ["EDITOR=helix"]);
}

#[test]
fn multilib_items_ask_before_turning_it_on() {
    let mut w = blank();
    let steam = ItemRef::new("gaming", "steam");
    w.toggle_item(&steam);
    assert!(
        matches!(&w.popup, Some(Popup::ConfirmMultilib { needs, .. }) if needs == &["gaming/steam"])
    );
    assert!(screen(&w, 100, 30).contains("Turn multilib on and pick them? (y/n)"));
    press(&mut w, KeyCode::Char('n'));
    assert!(!w.selection.contains(&steam) && !w.session.answers.multilib);
    w.toggle_item(&steam);
    press(&mut w, KeyCode::Char('y'));
    assert!(w.selection.contains(&steam) && w.session.answers.multilib);
    // On now: no more questions.
    w.toggle_item(&steam);
    w.toggle_item(&steam);
    assert!(w.popup.is_none() && w.selection.contains(&steam));
}

#[test]
fn gigas_aur_is_on_by_default_and_repos_dir_follows_documents() {
    let mut w = blank();
    w.session.answers.user.name = "gigas".into();
    let paru = ItemRef::new("aur-helper", "paru");
    let gigas_aur = ItemRef::new("aur-helper", "gigas-aur");
    assert!(w.selection.contains(&paru) && w.selection.contains(&gigas_aur));
    // Unpicking paru also unpicks gigas-aur.
    w.toggle_item(&paru);
    assert!(!w.selection.contains(&paru) && !w.selection.contains(&gigas_aur));
    // Picking gigas-aur brings paru back.
    w.toggle_item(&gigas_aur);
    assert!(w.selection.contains(&paru) && w.selection.contains(&gigas_aur));
    // Picking a PKGBUILD shows the repositories folder on the User page, without any popup.
    let kitty = ItemRef::new("terminals", "alacritty-kitty-git");
    w.toggle_item(&kitty);
    assert!(w.popup.is_none() && w.selection.contains(&kitty));
    w.go(Page::User);
    assert_eq!(value(&w, FieldId::ReposDir), "~/documents/repos");
    w.session.answers.home_dirs.documents = "docs".into();
    assert_eq!(value(&w, FieldId::ReposDir), "~/docs/repos");
    focus(&mut w, FieldId::ReposDir);
    press(&mut w, KeyCode::Enter);
    press_ctrl_u_and_type(&mut w, "~/src/");
    assert_eq!(w.session.answers.repos_dir, "src");
}

#[test]
fn cfdisk_runs_on_a_picked_disk_and_partitions_are_read_again() {
    let mut w = blank();
    w.go(Page::Disk);
    focus(&mut w, FieldId::DiskMode);
    press(&mut w, KeyCode::Right);
    focus(&mut w, FieldId::Partition);
    press(&mut w, KeyCode::Enter);
    assert!(matches!(&w.popup, Some(Popup::Picker(pk)) if pk.field == FieldId::Partition));
    // The live USB (/dev/sdc, last) is refused.
    press(&mut w, KeyCode::End);
    press(&mut w, KeyCode::Enter);
    assert!(w.request.is_none());
    assert!(w.status.as_ref().is_some_and(|(_, err)| *err));
    press(&mut w, KeyCode::Enter);
    typing(&mut w, "sda");
    press(&mut w, KeyCode::Enter);
    assert_eq!(w.request, Some(Request::Partition("/dev/sda".into())));
    // Picks of partitions that are gone are dropped.
    w.session.answers.disk = Layout::Manual {
        esp: "/dev/nvme0n1p1".into(),
        format_esp: false,
        root: vec![
            cachyinstall_core::answers::Member::new("/dev/nvme0n1p4"),
            cachyinstall_core::answers::Member::new("/dev/sda1"),
        ],
    };
    let mut disks = w.session.hardware.disks.clone();
    disks[0].partitions.pop();
    w.disks_changed(disks);
    let Layout::Manual { esp, root, .. } = &w.session.answers.disk else {
        panic!()
    };
    assert_eq!(esp, "/dev/nvme0n1p1");
    assert!(root.is_empty(), "{root:?}");
}

#[test]
fn source_kernels_are_only_on_the_boot_page() {
    let mut w = blank();
    w.go(Page::Packages);
    assert!(
        w.package_categories()
            .iter()
            .all(|c| c.id != "kernel-source")
    );
    w.packages.filter = "bcachefs".into();
    assert!(
        w.visible_items()
            .iter()
            .all(|r| r.category != "kernel-source")
    );
    w.go(Page::Boot);
    assert!(screen(&w, 100, 40).contains("linux-cachyos-bcachefs"));
}

#[test]
fn always_installed_packages_come_first_with_what_they_supersede() {
    let text = r#"
[[category]]
id = "hardware"
name = "Hardware"

[[category.item]]
id = "hwinfo"
why = "chwd does its job"
superseded_by = ["chwd"]
"#;
    let mut s = session(Answers::default());
    s.catalog = Catalog::parse(text, "test").unwrap();
    let mut w = Wizard::new(s);
    w.go(Page::Packages);
    let cats = w.package_categories();
    assert_eq!(cats[0].id, REQUIRED);
    let refs = w.visible_items();
    let chwd = refs.iter().position(|r| r.item == "chwd").unwrap();
    assert_eq!(refs[chwd + 1], ItemRef::new("hardware", "hwinfo"));
    let shown = screen(&w, 120, 60);
    assert!(shown.contains("[#] base"), "{shown}");
    assert!(shown.contains("└ hwinfo (superseded, Hardware)"), "{shown}");
    // Can't be unpicked.
    w.toggle_item(&ItemRef::new(REQUIRED, "base"));
    assert!(w.selection.is_empty());
    // The superseded item can still be picked from there.
    w.packages.on_items = true;
    w.packages.item = chwd + 1;
    press(&mut w, KeyCode::Char(' '));
    assert!(w.selection.contains(&ItemRef::new("hardware", "hwinfo")));
    let shown = screen(&w, 120, 60);
    assert!(
        shown.contains("Off by default: chwd does its job"),
        "{shown}"
    );
    assert!(
        shown.contains("superseded by: chwd (always installed)"),
        "{shown}"
    );
}

#[test]
fn replaced_base_packages_are_listed_as_left_out() {
    let mut w = blank();
    w.go(Page::Packages);
    let req = w.required_category();
    let sudo = req.items.iter().find(|i| i.id == "sudo").unwrap();
    assert!(sudo.repo_packages().is_empty());
    assert!(
        sudo.description.contains("sudo/sudo-rs replaces it"),
        "{}",
        sudo.description
    );
    assert!(screen(&w, 120, 60).contains("[-] sudo"));
}

#[test]
fn search_any_package_and_pick_repo_and_aur_results() {
    let mut w = blank();
    w.session.demo = true;
    w.toggle_item(&ItemRef::new("aur-helper", "paru"));
    w.go(Page::Packages);
    press(&mut w, KeyCode::Char('f'));
    typing(&mut w, "abc");
    press(&mut w, KeyCode::Enter);
    assert_eq!(w.request.take(), Some(Request::Search("abc".into())));
    let found = w.session.package_search("abc");
    w.show_search("abc".into(), found);
    assert!(screen(&w, 120, 40).contains("Search \"abc\": 3 found"));
    press(&mut w, KeyCode::Char(' '));
    press(&mut w, KeyCode::Down);
    press(&mut w, KeyCode::Char(' '));
    press(&mut w, KeyCode::Enter);
    let p = &w.session.answers.packages;
    assert_eq!(p.extra, ["abc"]);
    assert_eq!(p.extra_aur, ["abc-git"]);
    // AUR picks need a helper; searching again shows them ticked, unticking removes them.
    assert!(
        w.problems()
            .iter()
            .any(|m| m.contains("AUR packages need an AUR helper"))
    );
    let found = w.session.package_search("abc");
    w.show_search("abc".into(), found);
    press(&mut w, KeyCode::Char(' '));
    press(&mut w, KeyCode::Enter);
    assert!(w.session.answers.packages.extra.is_empty());
    assert_eq!(w.session.answers.packages.extra_aur, ["abc-git"]);
}

#[test]
fn info_shows_what_a_package_depends_on() {
    let mut w = blank();
    w.session.demo = true;
    w.go(Page::Packages);
    w.packages.on_items = true;
    press(&mut w, KeyCode::Char('i'));
    let Some(Request::Info(title, pkgs)) = w.request.take() else {
        panic!("no info request");
    };
    assert_eq!(
        (title.as_str(), pkgs.as_slice()),
        ("required/base", ["base".to_owned()].as_slice())
    );
    let found = w.session.package_info(&pkgs);
    w.show_info(&title, found);
    let shown = screen(&w, 100, 30);
    assert!(
        shown.contains("required/base: dependencies") && shown.contains("depends on:"),
        "{shown}"
    );
    // A config has no package of its own.
    w.popup = None;
    w.packages.category = w
        .package_categories()
        .iter()
        .position(|c| c.id == "aur-helper")
        .unwrap();
    w.packages.item = item_at(&w, "paru-config");
    press(&mut w, KeyCode::Char('i'));
    assert!(w.request.is_none());
    assert!(
        w.status
            .as_ref()
            .is_some_and(|(m, _)| m.contains("no repository or AUR package"))
    );
}

#[test]
fn config_items_open_in_an_editor_and_edits_can_be_dropped() {
    let mut w = blank();
    w.go(Page::Packages);
    w.packages.on_items = true;
    w.packages.category = w
        .package_categories()
        .iter()
        .position(|c| c.id == "aur-helper")
        .unwrap();
    // paru, then its config.
    w.packages.item = item_at(&w, "paru");
    press(&mut w, KeyCode::Char('c'));
    assert!(w.request.is_none());
    assert!(
        w.status
            .as_ref()
            .is_some_and(|(m, _)| m.contains("no config files"))
    );
    w.packages.item = item_at(&w, "paru-config");
    assert!(screen(&w, 120, 40).contains("c opens its files"));
    press(&mut w, KeyCode::Char('c'));
    assert_eq!(
        w.request.take(),
        Some(Request::EditConfig(ItemRef::new(
            "aur-helper",
            "paru-config"
        )))
    );
    // As if it had been edited: marked, and C forgets it.
    let run = tempfile::tempdir().unwrap();
    w.session.context.run_dir = run.path().display().to_string();
    w.session.context.staged.push("HOME/.config/paru".into());
    let shown = screen(&w, 120, 40);
    assert!(
        shown.contains("edited") && shown.contains("Config edited"),
        "{shown}"
    );
    press(&mut w, KeyCode::Char('C'));
    assert!(w.session.context.staged.is_empty());
    press(&mut w, KeyCode::Char('C'));
    assert!(w.status.as_ref().is_some_and(|(m, _)| m == "not edited"));
}

#[test]
fn a_meta_package_ticks_its_members_and_a_member_unticks_it() {
    let mut w = blank();
    let meta = ItemRef::new("plasma", "plasma-meta");
    let kwin = ItemRef::new("plasma", "kwin");
    w.toggle_item(&meta);
    let members = w.session.catalog.item(&meta).unwrap().members.len();
    assert!(members > 20);
    assert_eq!(
        w.selection
            .iter()
            .filter(|r| r.category == "plasma")
            .count(),
        members + 1
    );
    // Only the meta package is installed: the rest come as its dependencies.
    let r = w.session.catalog.resolve(&w.selection).unwrap();
    assert!(r.packages.contains("plasma-meta") && !r.packages.contains("kwin"));
    // Unpicking a member unpicks the meta; the other members stay, as packages.
    w.toggle_item(&kwin);
    assert!(!w.selection.contains(&meta) && !w.selection.contains(&kwin));
    assert_eq!(
        w.selection
            .iter()
            .filter(|r| r.category == "plasma")
            .count(),
        members - 1
    );
    let r = w.session.catalog.resolve(&w.selection).unwrap();
    assert!(r.packages.contains("plasma-desktop") && !r.packages.contains("plasma-meta"));
    // Unpicking the meta unpicks every member.
    w.toggle_item(&meta);
    w.toggle_item(&meta);
    assert_eq!(
        w.selection
            .iter()
            .filter(|r| r.category == "plasma")
            .count(),
        0
    );
}

#[test]
fn locked_items_stay_picked() {
    let mut w = blank();
    let bash = ItemRef::new("shells", "bash");
    assert!(w.selection.contains(&bash));
    w.toggle_item(&bash);
    assert!(w.selection.contains(&bash));
    assert!(
        w.status
            .as_ref()
            .is_some_and(|(m, _)| m.contains("can't be unpicked"))
    );
    w.go(Page::Packages);
    w.packages.category = w
        .package_categories()
        .iter()
        .position(|c| c.id == "shells")
        .unwrap();
    w.packages.on_items = true;
    w.packages.item = item_at(&w, "bash");
    assert!(screen(&w, 120, 40).contains("[#] bash always"));
}

#[test]
fn d_marks_an_item_to_be_installed_as_a_dependency() {
    let mut w = blank();
    w.go(Page::Packages);
    w.packages.on_items = true;
    w.packages.category = w
        .package_categories()
        .iter()
        .position(|c| c.id == "search")
        .unwrap();
    w.packages.item = item_at(&w, "jq");
    press(&mut w, KeyCode::Char('D'));
    assert_eq!(w.session.answers.packages.asdeps, ["search/jq"]);
    assert!(screen(&w, 120, 40).contains("jq asdep"));
    press(&mut w, KeyCode::Char('D'));
    assert!(w.session.answers.packages.asdeps.is_empty());
    // Configs install no package of their own; locked items are dependencies already.
    w.toggle_asdeps(&ItemRef::new("editors", "helix-config"));
    w.toggle_asdeps(&ItemRef::new("shells", "bash"));
    assert!(w.session.answers.packages.asdeps.is_empty());
}

#[test]
fn scheduler_and_priorities_are_chosen_on_the_boot_page() {
    let mut w = blank();
    w.go(Page::Packages);
    assert!(
        w.package_categories()
            .iter()
            .all(|c| c.id != "scheduler" && c.id != "ananicy")
    );
    w.go(Page::Boot);
    let shown = screen(&w, 120, 60);
    assert!(
        shown.contains("CPU scheduler") && shown.contains("scx_lavd"),
        "{shown}"
    );
    assert!(shown.contains("Process priorities"), "{shown}");
    let f = w
        .fields()
        .into_iter()
        .find(|f| f.label == "CPU scheduler")
        .unwrap();
    let super::fields::Kind::Choice { options, .. } = &f.kind else {
        panic!("not a choice");
    };
    let bpfland = options.iter().position(|o| o == "scx_bpfland").unwrap();
    super::fields::set_choice(&mut w, f.id, options, bpfland);
    assert!(
        w.selection
            .contains(&ItemRef::new("scheduler", "scx_bpfland"))
    );
    assert!(!w.selection.contains(&ItemRef::new("scheduler", "scx_lavd")));
}

#[test]
fn boot_page_tunes_the_kernel_and_the_journal() {
    let mut w = blank();
    w.go(Page::Boot);
    let shown = screen(&w, 160, 70);
    for s in [
        "AMD P-State",
        "guided",
        "No CPU mitigations",
        "Split lock slowdown",
        "500M",
    ] {
        assert!(shown.contains(s), "{s}: {shown}");
    }
    let field =
        |w: &Wizard, label: &str| w.fields().into_iter().find(|f| f.label == label).unwrap();
    let f = field(&w, "AMD P-State");
    let super::fields::Kind::Choice { options, .. } = &f.kind else {
        panic!("not a choice");
    };
    super::fields::set_choice(&mut w, f.id, options, 0);
    assert_eq!(w.session.answers.boot.amd_pstate, "");
    super::fields::set_choice(&mut w, f.id, options, 2);
    assert_eq!(w.session.answers.boot.amd_pstate, "active");
}

/// A real install that finished: Enter leaves the TUI to reboot at once, q leaves to the
/// shell without rebooting.
#[test]
fn after_a_real_install_enter_reboots_and_q_does_not() {
    let finished = || {
        let mut w = ready();
        w.session.demo = false;
        w.go(Page::Summary);
        focus(&mut w, FieldId::Install);
        press(&mut w, KeyCode::Enter);
        typing(&mut w, "yes");
        press(&mut w, KeyCode::Enter);
        assert!(matches!(w.request.take(), Some(Request::Install(_))));
        w.finished(Ok(()));
        w
    };
    let mut w = finished();
    press(&mut w, KeyCode::Enter);
    assert!(w.quit, "Enter must leave the loop, which then reboots");
    assert_eq!(w.request, Some(Request::Reboot));

    let mut w = finished();
    press(&mut w, KeyCode::Char('q'));
    assert!(w.quit);
    assert_eq!(w.request, None);
}

#[test]
fn locale_page_sets_individual_lc_fields() {
    let mut s = session(Answers::default());
    s.hardware.locales = vec!["en_US.UTF-8".into(), "ru_RU.UTF-8".into()];
    let mut w = Wizard::new(s);
    w.go(Page::Locale);
    let fields = w.fields();
    let lc_time = fields
        .iter()
        .find(|f| f.label == "LC_TIME")
        .expect("LC_TIME field present");
    let super::fields::Kind::Choice { options, .. } = &lc_time.kind else {
        panic!("LC_TIME must be a choice");
    };
    let ru_idx = options
        .iter()
        .position(|o| o == "ru_RU.UTF-8")
        .expect("ru_RU.UTF-8 in LC_TIME options");
    super::fields::set_choice(&mut w, lc_time.id, options, ru_idx);
    assert_eq!(w.session.answers.locale.lc_time, "ru_RU.UTF-8");
    // Resetting to index 0 clears the override.
    super::fields::set_choice(&mut w, lc_time.id, options, 0);
    assert_eq!(w.session.answers.locale.lc_time, "");

    // LC_ALL defaults to "none" (not "same as language") because setting it overrides all LC_*.
    let lc_all = fields
        .iter()
        .find(|f| f.label == "LC_ALL")
        .expect("LC_ALL field present");
    let super::fields::Kind::Choice {
        options: all_opts,
        current,
    } = &lc_all.kind
    else {
        panic!("LC_ALL must be a choice");
    };
    assert_eq!(all_opts[0], "none");
    assert_eq!(*current, 0);
}

#[test]
fn conflicting_items_auto_swap_and_keep_shared_config() {
    let mut w = blank();
    let alacritty = ItemRef::new("terminals", "alacritty");
    let kitty = ItemRef::new("terminals", "alacritty-kitty");
    let cfg = ItemRef::new("terminals", "alacritty-config");

    w.toggle_item(&cfg);
    assert!(w.selection.contains(&cfg));
    assert!(w.selection.contains(&alacritty));

    // Toggling alacritty-kitty replaces alacritty while keeping alacritty-config.
    w.toggle_item(&kitty);
    assert!(w.selection.contains(&kitty));
    assert!(!w.selection.contains(&alacritty));
    assert!(w.selection.contains(&cfg));
    assert!(
        w.status
            .as_ref()
            .is_some_and(|(m, err)| !*err && m.contains("replaced alacritty with alacritty-kitty")),
        "{:?}",
        w.status
    );
}
