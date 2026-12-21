//! Fakes for the TUI loop's ports, for tests: a terminal that plays keys from a script
//! and a machine that answers from fields, both writing what happens to one shared log.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::io;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use cachyinstall_core::answers::Answers;
use cachyinstall_core::catalog::{Catalog, Item};
use cachyinstall_core::hardware::{Disk, Hardware};
use cachyinstall_core::plan::{Context, Plan};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;

use crate::app::Session;
use crate::screens::wizard::Wizard;
use crate::ui::{Foreground, System, Terminal, Update};

/// What the fakes did, in order, shared by both.
pub type Log = Rc<RefCell<Vec<String>>>;

/// A demo session on the demo machine, with `answers`.
pub fn session(answers: Answers, demo: bool) -> Session {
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
        demo,
        dry_run: false,
        log: None,
    }
}

/// A wizard on the example answers, every problem fixed.
pub fn ready(demo: bool) -> Wizard {
    let text = include_str!("../../../examples/answers.toml");
    Wizard::new(session(Answers::parse(text, "example").unwrap(), demo))
}

/// A wizard on the default answers: problems to fix.
pub fn blank(demo: bool) -> Wizard {
    Wizard::new(session(Answers::default(), demo))
}

/// What `render` draws in an area `width` by `height`, row by row.
pub fn drawn(width: u16, height: u16, render: impl FnOnce(Rect, &mut Buffer)) -> Vec<String> {
    let area = Rect::new(0, 0, width, height);
    let mut buf = Buffer::empty(area);
    render(area, &mut buf);
    (0..height)
        .map(|y| (0..width).map(|x| buf[(x, y)].symbol()).collect())
        .collect()
}

/// A plain key press.
pub fn key(code: KeyCode) -> Option<KeyEvent> {
    Some(KeyEvent::new(code, KeyModifiers::NONE))
}

/// Each character of `s` as a key press.
pub fn typed(s: &str) -> Vec<Option<KeyEvent>> {
    s.chars().map(|c| key(KeyCode::Char(c))).collect()
}

/// `q` then `y`: quit.
pub fn quit() -> Vec<Option<KeyEvent>> {
    typed("qy")
}

/// A terminal `width` wide whose keys come from a script; `None` is a turn without a
/// key. An empty script is an error, which ends the loop.
pub struct FakeTerminal {
    /// What comes next.
    pub keys: VecDeque<Option<KeyEvent>>,
    /// Its width.
    pub width: u16,
    log: Log,
}

impl FakeTerminal {
    /// A terminal playing `keys`, logging to `log`.
    pub fn new(keys: Vec<Option<KeyEvent>>, log: &Log) -> Self {
        Self {
            keys: keys.into(),
            width: 100,
            log: Rc::clone(log),
        }
    }
}

impl Terminal for FakeTerminal {
    fn width(&mut self) -> io::Result<u16> {
        Ok(self.width)
    }

    fn draw(&mut self, w: &Wizard) -> io::Result<()> {
        let status = w.status.as_ref().map_or("", |(m, _)| m.as_str());
        self.log.borrow_mut().push(format!("draw {status}"));
        Ok(())
    }

    fn poll_key(&mut self, _timeout: Duration) -> io::Result<Option<KeyEvent>> {
        self.keys
            .pop_front()
            .ok_or_else(|| io::Error::other("the key script ended"))
    }

    fn suspend(&mut self, run: &mut dyn FnMut()) -> io::Result<()> {
        self.log.borrow_mut().push("suspend".into());
        run();
        self.log.borrow_mut().push("resume".into());
        Ok(())
    }
}

/// A machine answering from its fields.
pub struct FakeSystem {
    /// What `network` says.
    pub network: String,
    /// Why `foreground` fails, if it does.
    pub foreground_error: Option<String>,
    /// What `disks` returns.
    pub disks: Result<Vec<Disk>, String>,
    /// What `stage` returns.
    pub staged: Result<Vec<PathBuf>, String>,
    /// What `editor` returns.
    pub editor: Option<Vec<String>>,
    /// What `updates` returns once the install started, one batch per call.
    pub reports: VecDeque<Vec<Update>>,
    /// Async lookup results queued for delivery; when `defer_lookups` is true, tests
    /// deliver them via `reports` instead so they can simulate slow/cancelled lookups.
    pub defer_lookups: bool,
    lookup_updates: VecDeque<Update>,
    installing: bool,
    log: Log,
}

impl FakeSystem {
    /// A connected machine with the demo disks, an editor, and staged files.
    pub fn new(log: &Log) -> Self {
        Self {
            network: "connected".into(),
            foreground_error: None,
            disks: Ok(Hardware::demo().disks),
            staged: Ok(vec![PathBuf::from("/tmp/x.conf")]),
            editor: Some(vec!["hx".into()]),
            reports: VecDeque::new(),
            defer_lookups: false,
            lookup_updates: VecDeque::new(),
            installing: false,
            log: Rc::clone(log),
        }
    }

    fn note(&self, what: String) {
        self.log.borrow_mut().push(what);
    }
}

impl System for FakeSystem {
    fn network(&mut self) -> String {
        self.note("network".into());
        self.network.clone()
    }

    fn foreground(&mut self, command: &Foreground) -> Result<(), String> {
        self.note(format!("foreground {command:?}"));
        self.foreground_error.clone().map_or(Ok(()), Err)
    }

    fn disks(&mut self) -> Result<Vec<Disk>, String> {
        self.note("disks".into());
        self.disks.clone()
    }

    fn package_info(&mut self, id: u64, title: String, packages: Vec<String>, demo: bool) {
        self.note(format!("info {}", packages.join(" ")));
        if !self.defer_lookups {
            let result = Session::package_info_for(demo, &packages);
            self.lookup_updates
                .push_back(Update::Info { id, title, result });
        }
    }

    fn package_search(&mut self, id: u64, query: String, demo: bool) {
        self.note(format!("search {query}"));
        if !self.defer_lookups {
            let result = Session::package_search_for(demo, &query);
            self.lookup_updates
                .push_back(Update::Search { id, query, result });
        }
    }

    fn stage(
        &mut self,
        _session: &mut Session,
        item: &Item,
        _answers: &Answers,
    ) -> Result<Vec<PathBuf>, String> {
        self.note(format!("stage {}", item.id));
        self.staged.clone()
    }

    fn editor(&mut self) -> Option<Vec<String>> {
        self.note("editor".into());
        self.editor.clone()
    }

    fn install(&mut self, plan: Plan, _session: &Session) {
        self.note(format!("install {} steps", plan.steps.len()));
        self.installing = true;
    }

    fn updates(&mut self) -> Vec<Update> {
        let mut out: Vec<Update> = self.lookup_updates.drain(..).collect();
        if self.installing || self.defer_lookups {
            out.extend(self.reports.pop_front().unwrap_or_default());
        }
        out
    }
}
