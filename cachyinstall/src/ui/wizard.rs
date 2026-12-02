//! Wizard state and input handling. No terminal here: the run loop feeds keys and
//! install events in, and carries out the [`Request`]s that come out.

use std::collections::BTreeSet;

use libcachyinstall::answers::{Layout, RootLogin, Secret};
use libcachyinstall::catalog::{Category, Choice, Item, ItemRef};
use libcachyinstall::disk;
use libcachyinstall::plan::{self, Plan};
use libcachyinstall::runner::Event;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::fields::{self, Field, FieldId, Kind, Page};
use crate::app::Session;

/// Something only the run loop can do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// Leave the TUI, run nmtui, come back.
    Network,
    /// Leave the TUI, run cfdisk on this disk, come back and read the disks again.
    Partition(String),
    /// Run the plan in the background.
    Install(Box<Plan>),
    /// Leave the TUI and print this (dry run).
    PrintAndQuit(String),
    /// Reboot (real installs).
    Reboot,
    /// Look up what these packages depend on; the title names the item.
    Info(String, Vec<String>),
    /// Search the repositories and the AUR.
    Search(String),
    /// Copy an item's configs to the live system and open them in an editor.
    EditConfig(ItemRef),
}

/// A text being edited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    /// What it edits.
    pub target: EditTarget,
    /// The text so far.
    pub buffer: String,
    /// Shown as dots.
    pub secret: bool,
}

/// What an [`Edit`] goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditTarget {
    /// A form field.
    Field(FieldId),
    /// The package filter.
    Filter,
    /// Extra packages.
    Extra,
    /// The path of the answers file to save.
    SavePath,
    /// The install confirmation word.
    Confirm,
    /// A package search.
    Search,
}

/// A list to pick from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picker {
    /// Which field it sets.
    pub field: FieldId,
    /// Title.
    pub title: String,
    /// All options.
    pub options: Vec<String>,
    /// Typed filter.
    pub filter: String,
    /// Highlighted row of the filtered list.
    pub index: usize,
    /// Picks, for multi-select.
    pub picked: Option<Vec<bool>>,
    /// Laid out in columns (long single-choice lists: languages, keymaps, timezones).
    pub grid: bool,
}

/// Id of the Packages page's first category, what is always installed.
pub const REQUIRED: &str = "required";

/// Single-choice lists longer than this are shown as a grid.
const GRID_FROM: usize = 24;

/// Columns of a grid picker on a screen `width` wide: as many cells of the longest
/// option as fit in the popup.
pub fn grid_columns(options: &[String], width: u16) -> usize {
    let cell = options.iter().map(|o| o.chars().count()).max().unwrap_or(1) + 2;
    let inner = usize::from(width.saturating_sub(6));
    (inner / cell.max(1)).max(1)
}

impl Picker {
    /// Indexes into `options` that match the filter.
    pub fn visible(&self) -> Vec<usize> {
        let f = self.filter.to_lowercase();
        (0..self.options.len())
            .filter(|i| f.is_empty() || self.options[*i].to_lowercase().contains(&f))
            .collect()
    }
}

/// Popups over the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Popup {
    /// A list.
    Picker(Picker),
    /// Scrollable text (the plan, help).
    Text {
        /// Title.
        title: String,
        /// Lines.
        lines: Vec<String>,
        /// First visible line.
        scroll: usize,
    },
    /// Results of a package search, to pick from.
    Search {
        /// What was searched.
        query: String,
        /// What was found.
        results: Vec<libcachyinstall::query::Found>,
        /// Picks, one per result.
        picked: Vec<bool>,
        /// Highlighted result.
        index: usize,
    },
    /// "Really quit?"
    ConfirmQuit,
    /// "This item makes paru a local repository of PKGBUILDs at ...; fine?"
    ConfirmPrivate {
        /// The item to pick once confirmed.
        item: ItemRef,
        /// The repository's paru.conf section name.
        name: String,
        /// Where its PKGBUILDs will be, in the new system.
        path: String,
    },
    /// "This item needs multilib; turn it on?"
    ConfirmMultilib {
        /// The item to pick once confirmed.
        item: ItemRef,
        /// The items that need multilib (it and what it requires).
        needs: Vec<String>,
    },
    /// "Type yes to erase..."
    ConfirmInstall {
        /// What will be destroyed.
        warnings: Vec<String>,
        /// The plan to run.
        plan: Box<Plan>,
    },
}

/// Packages page state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Packages {
    /// Highlighted category.
    pub category: usize,
    /// Highlighted item (of the visible list).
    pub item: usize,
    /// Focus on the item list.
    pub on_items: bool,
    /// Filter text; non-empty shows matching items of every category.
    pub filter: String,
}

/// A step's state on the progress page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepState {
    /// Not started.
    Waiting,
    /// Running.
    Running,
    /// Done.
    Done,
    /// Where it failed.
    Failed,
}

/// The progress page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Install {
    /// Steps and their state.
    pub steps: Vec<(String, StepState)>,
    /// Output and actions, newest last.
    pub log: Vec<String>,
    /// Lines scrolled up from the bottom.
    pub scroll: usize,
    /// Warnings seen.
    pub warnings: usize,
    /// `None` while running.
    pub result: Option<Result<(), String>>,
}

/// Most log lines kept for the progress page (the log file has everything).
const LOG_LINES: usize = 2000;

/// The whole UI state.
#[derive(Debug, Clone)]
pub struct Wizard {
    /// Catalog, answers, machine.
    pub session: Session,
    /// Current page.
    pub page: Page,
    /// Selected row per page.
    pub cursor: [usize; 9],
    /// Repeated user password.
    pub password2: Secret,
    /// Repeated root password.
    pub root_password2: Secret,
    /// Repeated bcachefs passphrase.
    pub passphrase2: Secret,
    /// Picked catalog items.
    pub selection: BTreeSet<ItemRef>,
    /// Packages page.
    pub packages: Packages,
    /// Text being edited.
    pub edit: Option<Edit>,
    /// Popup.
    pub popup: Option<Popup>,
    /// Status line: message and whether it's an error.
    pub status: Option<(String, bool)>,
    /// Progress, once the install started.
    pub install: Option<Install>,
    /// Network state shown on the welcome page.
    pub network: String,
    /// The user agreed to the private PKGBUILD repository.
    pub private_ok: bool,
    /// Terminal width, for grid pickers (set by the run loop).
    pub width: u16,
    /// The loop should exit.
    pub quit: bool,
    /// For the run loop.
    pub request: Option<Request>,
}

impl Wizard {
    /// A wizard at the welcome page.
    pub fn new(session: Session) -> Self {
        let selection = session
            .catalog
            .with_requirements(&session.answers.selection(&session.catalog));
        Self {
            session,
            page: Page::Welcome,
            cursor: [0; 9],
            password2: Secret::default(),
            root_password2: Secret::default(),
            passphrase2: Secret::default(),
            selection,
            packages: Packages::default(),
            edit: None,
            popup: None,
            status: None,
            install: None,
            network: String::new(),
            private_ok: false,
            width: 80,
            quit: false,
            request: None,
        }
    }

    /// The fields of the current page.
    pub fn fields(&self) -> Vec<Field> {
        fields::fields(self, self.page)
    }

    /// Answers with the current selection stored in them.
    pub fn answers(&self) -> libcachyinstall::answers::Answers {
        let mut a = self.session.answers.clone();
        a.set_selection(&self.selection);
        a
    }

    /// Everything that keeps the install from starting.
    pub fn problems(&self) -> Vec<String> {
        let a = self.answers();
        let mut p = a.problems(&self.session.catalog, &self.session.hardware);
        let u = &a.user;
        if !u.password.is_empty() && u.password != self.password2 {
            p.push("the passwords don't match".into());
        }
        if u.root == RootLogin::Separate
            && !u.root_password.is_empty()
            && u.root_password != self.root_password2
        {
            p.push("the root passwords don't match".into());
        }
        if a.bcachefs.encrypted
            && !a.bcachefs.passphrase.is_empty()
            && a.bcachefs.passphrase != self.passphrase2
        {
            p.push("the bcachefs passphrases don't match".into());
        }
        p
    }

    fn set_status(&mut self, msg: impl Into<String>, error: bool) {
        self.status = Some((msg.into(), error));
    }

    /// Moves to a page (not the install page, which only the install button opens).
    pub fn go(&mut self, page: Page) {
        if page != Page::Install && self.install.is_none() {
            self.page = page;
            self.edit = None;
            let fields = self.fields();
            let c = &mut self.cursor[page.index()];
            if !fields.get(*c).is_some_and(Field::selectable) {
                *c = fields.iter().position(Field::selectable).unwrap_or(0);
            }
        }
    }

    fn next_page(&mut self, forward: bool) {
        let i = self.page.index();
        let last = Page::Summary.index();
        let j = if forward {
            (i + 1).min(last)
        } else {
            i.saturating_sub(1)
        };
        self.go(Page::ALL[j]);
    }

    /// Handles a key.
    pub fn key(&mut self, k: KeyEvent) {
        if k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) {
            if self.install.as_ref().is_some_and(|i| i.result.is_none()) {
                self.set_status("the install is running; it can't be stopped safely", true);
            } else {
                self.popup = Some(Popup::ConfirmQuit);
            }
            return;
        }
        let confirming = matches!(self.popup, Some(Popup::ConfirmInstall { .. }));
        if confirming && self.edit.is_some() && k.code != KeyCode::Esc {
            self.edit_key(k);
        } else if self.popup.is_some() {
            self.popup_key(k);
        } else if self.edit.is_some() {
            self.edit_key(k);
        } else if self.page == Page::Install {
            self.install_key(k);
        } else if self.global_key(k) {
        } else if self.page == Page::Packages {
            self.packages_key(k);
        } else {
            self.form_key(k);
        }
    }

    fn global_key(&mut self, k: KeyEvent) -> bool {
        match k.code {
            KeyCode::Tab => self.next_page(true),
            KeyCode::BackTab => self.next_page(false),
            KeyCode::F(2) => self.start_edit(
                EditTarget::SavePath,
                "cachyinstall-answers.toml".into(),
                false,
            ),
            KeyCode::F(1) | KeyCode::Char('?') => self.popup = Some(help()),
            KeyCode::Char('q') | KeyCode::Esc
                if self.packages.filter.is_empty() || self.page != Page::Packages =>
            {
                self.popup = Some(Popup::ConfirmQuit);
            }
            _ => return false,
        }
        true
    }

    fn start_edit(&mut self, target: EditTarget, buffer: String, secret: bool) {
        self.edit = Some(Edit {
            target,
            buffer,
            secret,
        });
    }

    fn edit_key(&mut self, k: KeyEvent) {
        let Some(e) = &mut self.edit else { return };
        match k.code {
            KeyCode::Char(c) if !k.modifiers.contains(KeyModifiers::CONTROL) => {
                e.buffer.push(c);
                if e.target == EditTarget::Filter {
                    self.packages.filter = e.buffer.clone();
                    self.packages.item = 0;
                }
            }
            KeyCode::Char('u') => {
                e.buffer.clear();
            }
            KeyCode::Backspace => {
                e.buffer.pop();
                if e.target == EditTarget::Filter {
                    self.packages.filter = e.buffer.clone();
                    self.packages.item = 0;
                }
            }
            KeyCode::Esc => {
                if e.target == EditTarget::Filter {
                    self.packages.filter.clear();
                }
                self.edit = None;
            }
            KeyCode::Enter => {
                let e = self.edit.take().expect("edit is set");
                self.commit_edit(e);
            }
            _ => {}
        }
    }

    fn commit_edit(&mut self, e: Edit) {
        match e.target {
            EditTarget::Field(id) => match fields::set_text(self, id, e.buffer) {
                Ok(()) => self.status = None,
                Err(m) => self.set_status(m, true),
            },
            EditTarget::Filter => {
                self.packages.on_items = true;
            }
            EditTarget::Extra => {
                self.session.answers.packages.extra =
                    e.buffer.split_whitespace().map(str::to_owned).collect();
            }
            EditTarget::SavePath => self.save_answers(&e.buffer),
            EditTarget::Search => {
                let q = e.buffer.trim().to_owned();
                if !q.is_empty() {
                    self.set_status(format!("searching for {q}..."), false);
                    self.request = Some(Request::Search(q));
                }
            }
            EditTarget::Confirm => {
                if e.buffer.trim() == "yes" {
                    if let Some(Popup::ConfirmInstall { plan, .. }) = self.popup.take() {
                        self.begin_install(plan);
                    }
                } else {
                    self.popup = None;
                    self.set_status("not confirmed; nothing was changed", false);
                }
            }
        }
    }

    /// Shows what a lookup found about an item's packages.
    pub fn show_info(
        &mut self,
        title: &str,
        found: Result<Vec<libcachyinstall::query::PackageInfo>, String>,
    ) {
        match found {
            Err(e) => self.set_status(e, true),
            Ok(v) if v.is_empty() => self.set_status("no such package found", true),
            Ok(v) => {
                self.status = None;
                let mut lines = Vec::new();
                for p in v {
                    lines.extend(p.lines());
                    lines.push(String::new());
                }
                self.popup = Some(Popup::Text {
                    title: format!("{title}: dependencies"),
                    lines,
                    scroll: 0,
                });
            }
        }
    }

    /// Shows search results to pick from; extra packages already picked are ticked.
    pub fn show_search(
        &mut self,
        query: String,
        found: Result<Vec<libcachyinstall::query::Found>, String>,
    ) {
        match found {
            Err(e) => self.set_status(e, true),
            Ok(v) if v.is_empty() => self.set_status(format!("nothing found for {query}"), false),
            Ok(results) => {
                self.status = None;
                let p = &self.session.answers.packages;
                let picked = results
                    .iter()
                    .map(|f| if f.aur { &p.extra_aur } else { &p.extra }.contains(&f.name))
                    .collect();
                self.popup = Some(Popup::Search {
                    query,
                    results,
                    picked,
                    index: 0,
                });
            }
        }
    }

    /// Search picks become extra packages (repository or AUR); unticked ones go.
    fn apply_search(&mut self, results: &[libcachyinstall::query::Found], picked: &[bool]) {
        let p = &mut self.session.answers.packages;
        for (f, on) in results.iter().zip(picked) {
            let list = if f.aur {
                &mut p.extra_aur
            } else {
                &mut p.extra
            };
            let has = list.contains(&f.name);
            if *on && !has {
                list.push(f.name.clone());
            } else if !on && has {
                list.retain(|x| *x != f.name);
            }
        }
        let n = p.extra.len() + p.extra_aur.len();
        self.set_status(format!("{n} extra packages"), false);
    }

    fn save_answers(&mut self, path: &str) {
        let path = path.trim();
        if path.is_empty() {
            return;
        }
        let text = self.answers().to_toml();
        match libcachyinstall::runner::write_file(
            std::path::Path::new(path),
            text.as_bytes(),
            0o600,
        ) {
            Ok(()) => self.set_status(
                format!("answers saved to {path} (passwords left out)"),
                false,
            ),
            Err(e) => self.set_status(e.to_string(), true),
        }
    }

    fn move_cursor(&mut self, down: bool) {
        let fields = self.fields();
        let c = &mut self.cursor[self.page.index()];
        let mut i = *c;
        loop {
            let next = if down { i + 1 } else { i.wrapping_sub(1) };
            match fields.get(next) {
                None => break,
                Some(f) if f.selectable() => {
                    *c = next;
                    break;
                }
                Some(_) => i = next,
            }
        }
    }

    fn current_field(&self) -> Option<Field> {
        let fields = self.fields();
        let c = self.cursor[self.page.index()].min(fields.len().saturating_sub(1));
        fields.into_iter().nth(c).filter(Field::selectable)
    }

    fn form_key(&mut self, k: KeyEvent) {
        match k.code {
            KeyCode::Up | KeyCode::Char('k') => self.move_cursor(false),
            KeyCode::Down | KeyCode::Char('j') => self.move_cursor(true),
            KeyCode::Left | KeyCode::Char('h') => self.cycle(false),
            KeyCode::Right | KeyCode::Char('l') => self.cycle(true),
            KeyCode::Char(' ') => self.cycle(true),
            KeyCode::Enter => self.activate(),
            _ => {}
        }
        // A changed form can have fewer rows (e.g. encryption turned off).
        let n = self.fields().len();
        let c = &mut self.cursor[self.page.index()];
        if *c >= n {
            *c = n.saturating_sub(1);
        }
    }

    fn cycle(&mut self, forward: bool) {
        let Some(f) = self.current_field() else {
            return;
        };
        match f.kind {
            Kind::Choice { options, current } if !options.is_empty() => {
                let n = options.len();
                let mut i = if forward {
                    (current + 1) % n
                } else {
                    (current + n - 1) % n
                };
                // Disks in use can't be picked.
                if f.id == FieldId::WipeDisk {
                    for _ in 0..n {
                        if !self.session.hardware.disks[i].in_use {
                            break;
                        }
                        i = if forward {
                            (i + 1) % n
                        } else {
                            (i + n - 1) % n
                        };
                    }
                }
                self.choose(f.id, &options, i);
            }
            Kind::Toggle(_) => fields::toggle_field(self, f.id),
            _ => {}
        }
    }

    fn choose(&mut self, id: FieldId, options: &[String], i: usize) {
        let in_use = self.session.hardware.disks.get(i).is_some_and(|d| d.in_use);
        if id == FieldId::Partition {
            if in_use {
                self.set_status("that disk is in use (mounted, or the live system)", true);
            } else if let Some(d) = self.session.hardware.disks.get(i) {
                self.request = Some(Request::Partition(d.path.clone()));
            }
            return;
        }
        if id == FieldId::WipeDisk && in_use {
            self.set_status(
                "that disk is in use (mounted, or the live system); pick another",
                true,
            );
            return;
        }
        fields::set_choice(self, id, options, i);
    }

    fn activate(&mut self) {
        let Some(f) = self.current_field() else {
            return;
        };
        match f.kind {
            Kind::Choice { options, current } => {
                let grid = options.len() > GRID_FROM;
                self.popup = Some(Popup::Picker(Picker {
                    field: f.id,
                    title: f.label.clone(),
                    options,
                    filter: String::new(),
                    index: current,
                    picked: None,
                    grid,
                }));
            }
            Kind::Multi { options, picked } => {
                self.popup = Some(Popup::Picker(Picker {
                    field: f.id,
                    title: format!("{} (Space picks, Enter done)", f.label),
                    options,
                    filter: String::new(),
                    index: 0,
                    picked: Some(picked),
                    grid: false,
                }));
            }
            Kind::Text => {
                let v = fields::text_value(self, f.id);
                self.start_edit(EditTarget::Field(f.id), v, false);
            }
            Kind::Secret => self.start_edit(EditTarget::Field(f.id), String::new(), true),
            Kind::Toggle(_) => fields::toggle_field(self, f.id),
            Kind::Button => self.button(f.id),
            Kind::Heading => {}
        }
    }

    fn button(&mut self, id: FieldId) {
        match id {
            FieldId::Next => self.next_page(true),
            FieldId::Network => self.request = Some(Request::Network),
            FieldId::Partition => {
                let options: Vec<String> = self
                    .session
                    .hardware
                    .disks
                    .iter()
                    .map(fields::disk_line)
                    .collect();
                self.popup = Some(Popup::Picker(Picker {
                    field: FieldId::Partition,
                    title: "Partition which disk? (cfdisk)".into(),
                    options,
                    filter: String::new(),
                    index: 0,
                    picked: None,
                    grid: false,
                }));
            }
            FieldId::SaveAnswers => self.start_edit(
                EditTarget::SavePath,
                "cachyinstall-answers.toml".into(),
                false,
            ),
            FieldId::ViewPlan => match self.build_plan() {
                Ok(p) => {
                    let script = p.to_script(&self.session.context.target);
                    self.popup = Some(Popup::Text {
                        title: format!(
                            "Install plan: {} steps, {} actions",
                            p.steps.len(),
                            p.len()
                        ),
                        lines: script.lines().map(str::to_owned).collect(),
                        scroll: 0,
                    });
                }
                Err(e) => self.set_status(e, true),
            },
            FieldId::Install => self.confirm_install(),
            _ => {}
        }
    }

    /// The plan for the current answers, or why there is none.
    pub fn build_plan(&self) -> Result<Plan, String> {
        let problems = self.problems();
        if !problems.is_empty() {
            return Err(format!(
                "fix {} problem(s) first (listed above)",
                problems.len()
            ));
        }
        let s = &self.session;
        plan::build(&self.answers(), &s.catalog, &s.hardware, &s.context).map_err(|e| e.to_string())
    }

    fn confirm_install(&mut self) {
        let plan = match self.build_plan() {
            Ok(p) => p,
            Err(e) => return self.set_status(e, true),
        };
        if self.session.dry_run {
            self.request = Some(Request::PrintAndQuit(
                plan.to_script(&self.session.context.target),
            ));
            self.quit = true;
            return;
        }
        let a = self.answers();
        let d = disk::plan(&a);
        let mut warnings: Vec<String> = d
            .wipe
            .iter()
            .map(|w| format!("ERASE the whole disk {}", w.disk))
            .collect();
        if let Layout::Manual { .. } = a.disk {
            for (p, _) in &d.root {
                warnings.push(format!("FORMAT partition {p}"));
            }
            if d.format_esp {
                warnings.push(format!("FORMAT the EFI partition {}", d.esp));
            }
            if let Some(swap) = &d.swap {
                warnings.push(format!("FORMAT partition {swap} as swap"));
            }
        }
        if self.session.demo {
            warnings.push("(demo: nothing is really erased)".into());
        }
        self.popup = Some(Popup::ConfirmInstall {
            warnings,
            plan: Box::new(plan),
        });
        self.start_edit(EditTarget::Confirm, String::new(), false);
    }

    fn begin_install(&mut self, plan: Box<Plan>) {
        self.install = Some(Install {
            steps: plan
                .steps
                .iter()
                .map(|s| (s.title.clone(), StepState::Waiting))
                .collect(),
            log: Vec::new(),
            scroll: 0,
            warnings: 0,
            result: None,
        });
        self.page = Page::Install;
        self.status = None;
        self.request = Some(Request::Install(plan));
    }

    /// The disks after cfdisk ran: the picks of partitions that are gone are dropped.
    pub fn disks_changed(&mut self, disks: Vec<libcachyinstall::hardware::Disk>) {
        self.session.hardware.disks = disks;
        let hw = &self.session.hardware;
        let exists = |p: &str| hw.partition(p).is_some();
        let a = &mut self.session.answers;
        if let Layout::Manual { esp, root, .. } = &mut a.disk {
            if !exists(esp) {
                esp.clear();
            }
            root.retain(|m| exists(&m.device));
        }
        if !exists(&a.swap.partition) {
            a.swap.partition.clear();
        }
        self.set_status("partitions read again", false);
    }

    /// Takes an install event.
    pub fn event(&mut self, e: &Event) {
        let Some(i) = &mut self.install else { return };
        match e {
            Event::Step { index, .. } => {
                for (j, s) in i.steps.iter_mut().enumerate() {
                    if j < *index {
                        s.1 = StepState::Done;
                    } else if j == *index {
                        s.1 = StepState::Running;
                    }
                }
            }
            Event::Warning(_) => i.warnings += 1,
            Event::Action(_) | Event::Output(_) => {}
        }
        i.log.push(crate::app::event_line(e));
        if i.log.len() > LOG_LINES {
            i.log.drain(..i.log.len() - LOG_LINES);
        }
    }

    /// The install ended.
    pub fn finished(&mut self, result: Result<(), String>) {
        let Some(i) = &mut self.install else { return };
        for s in &mut i.steps {
            if s.1 == StepState::Running {
                s.1 = if result.is_ok() {
                    StepState::Done
                } else {
                    StepState::Failed
                };
            }
        }
        match &result {
            Err(e) => i.log.push(format!("error: {e}")),
            Ok(()) if self.session.demo => {
                i.log.push("==> Demo finished; nothing was changed.".into())
            }
            Ok(()) => i
                .log
                .push("==> Done. Press Enter to reboot, then remove the install medium.".into()),
        }
        i.result = Some(result);
        i.scroll = 0;
    }

    fn install_key(&mut self, k: KeyEvent) {
        let Some(i) = &mut self.install else { return };
        match k.code {
            KeyCode::Up | KeyCode::Char('k') => i.scroll = (i.scroll + 1).min(i.log.len()),
            KeyCode::Down | KeyCode::Char('j') => i.scroll = i.scroll.saturating_sub(1),
            KeyCode::PageUp => i.scroll = (i.scroll + 20).min(i.log.len()),
            KeyCode::PageDown => i.scroll = i.scroll.saturating_sub(20),
            KeyCode::Enter if i.result == Some(Ok(())) => {
                if self.session.demo {
                    self.quit = true;
                } else {
                    self.request = Some(Request::Reboot);
                }
            }
            KeyCode::Char('q') | KeyCode::Esc if i.result.is_some() => self.quit = true,
            _ => {}
        }
    }

    fn popup_key(&mut self, k: KeyEvent) {
        let Some(p) = &mut self.popup else { return };
        match p {
            Popup::Search {
                results,
                picked,
                index,
                ..
            } => {
                let last = results.len().saturating_sub(1);
                match k.code {
                    KeyCode::Up | KeyCode::Char('k') => *index = index.saturating_sub(1),
                    KeyCode::Down | KeyCode::Char('j') => *index = (*index + 1).min(last),
                    KeyCode::PageUp => *index = index.saturating_sub(15),
                    KeyCode::PageDown => *index = (*index + 15).min(last),
                    KeyCode::Home => *index = 0,
                    KeyCode::End => *index = last,
                    KeyCode::Char(' ') => {
                        if let Some(p) = picked.get_mut(*index) {
                            *p = !*p;
                        }
                    }
                    KeyCode::Enter => {
                        let (r, p) = (results.clone(), picked.clone());
                        self.popup = None;
                        self.apply_search(&r, &p);
                    }
                    KeyCode::Esc => self.popup = None,
                    _ => {}
                }
            }
            Popup::ConfirmQuit => match k.code {
                KeyCode::Char('y') | KeyCode::Enter => self.quit = true,
                _ => self.popup = None,
            },
            Popup::ConfirmPrivate { item, .. } => {
                let item = item.clone();
                self.popup = None;
                if matches!(k.code, KeyCode::Char('y') | KeyCode::Enter) {
                    self.private_ok = true;
                    // On to the multilib question, if it has one.
                    self.toggle_item(&item);
                } else {
                    self.set_status("not picked", false);
                }
            }
            Popup::ConfirmMultilib { item, .. } => {
                let item = item.clone();
                self.popup = None;
                if matches!(k.code, KeyCode::Char('y') | KeyCode::Enter) {
                    self.session.answers.multilib = true;
                    self.flip_item(&item);
                    self.set_status("multilib turned on (Welcome page)", false);
                } else {
                    self.set_status("not picked: multilib stays off", false);
                }
            }
            Popup::ConfirmInstall { .. } => {
                // Typing goes to the confirmation edit; Esc here cancels.
                if k.code == KeyCode::Esc {
                    self.popup = None;
                    self.edit = None;
                }
            }
            Popup::Text { lines, scroll, .. } => match k.code {
                KeyCode::Up | KeyCode::Char('k') => *scroll = scroll.saturating_sub(1),
                KeyCode::Down | KeyCode::Char('j') => {
                    *scroll = (*scroll + 1).min(lines.len().saturating_sub(1))
                }
                KeyCode::PageUp => *scroll = scroll.saturating_sub(20),
                KeyCode::PageDown | KeyCode::Char(' ') => {
                    *scroll = (*scroll + 20).min(lines.len().saturating_sub(1))
                }
                KeyCode::Home | KeyCode::Char('g') => *scroll = 0,
                KeyCode::End | KeyCode::Char('G') => *scroll = lines.len().saturating_sub(1),
                _ => self.popup = None,
            },
            Popup::Picker(pk) => {
                let visible = pk.visible();
                let last = visible.len().saturating_sub(1);
                // In a grid, Up/Down move a row and Left/Right a cell.
                let row = if pk.grid {
                    grid_columns(&pk.options, self.width)
                } else {
                    1
                };
                match k.code {
                    KeyCode::Esc => self.popup = None,
                    KeyCode::Up => pk.index = pk.index.saturating_sub(row),
                    KeyCode::Down => pk.index = (pk.index + row).min(last),
                    KeyCode::Left if pk.grid => pk.index = pk.index.saturating_sub(1),
                    KeyCode::Right if pk.grid => pk.index = (pk.index + 1).min(last),
                    KeyCode::Home => pk.index = 0,
                    KeyCode::End => pk.index = last,
                    KeyCode::PageUp => pk.index = pk.index.saturating_sub(15 * row),
                    KeyCode::PageDown => pk.index = (pk.index + 15 * row).min(last),
                    KeyCode::Char(' ') if pk.picked.is_some() => {
                        if let (Some(picked), Some(&o)) = (&mut pk.picked, visible.get(pk.index)) {
                            picked[o] = !picked[o];
                        }
                    }
                    KeyCode::Backspace => {
                        pk.filter.pop();
                        pk.index = 0;
                    }
                    KeyCode::Char(c) => {
                        pk.filter.push(c);
                        pk.index = 0;
                    }
                    KeyCode::Enter => {
                        let pk = pk.clone();
                        self.popup = None;
                        match &pk.picked {
                            Some(picked) => fields::set_multi(self, pk.field, picked),
                            None => {
                                if let Some(&o) = visible.get(pk.index) {
                                    self.choose(pk.field, &pk.options, o);
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// The categories listed on the packages page, in order: what is always installed,
    /// then the catalog's.
    pub fn package_categories(&self) -> Vec<Category> {
        std::iter::once(self.required_category())
            .chain(
                self.session
                    .catalog
                    .categories
                    .iter()
                    .filter(|c| !c.hidden)
                    .cloned(),
            )
            .collect()
    }

    /// Every package the installer adds whatever is picked, as a category: the base
    /// system, kernels, microcode, bootloader and filesystem tools for these answers,
    /// each with why. Base packages a picked item replaces are listed with no packages.
    pub fn required_category(&self) -> Category {
        let a = self.answers();
        let c = &self.session.catalog;
        let r = c.resolve(&self.selection).unwrap_or_default();
        let as_item = |id: String, why: String, packages: Vec<String>| Item {
            id,
            description: why,
            packages: Some(packages),
            ..Item::default()
        };
        let mut items: Vec<Item> = libcachyinstall::pacman::required(
            &a,
            &self.session.hardware,
            &r.replaces,
            &r.kernel_modules,
        )
        .into_iter()
        .map(|q| as_item(q.package.clone(), q.why, vec![q.package]))
        .collect();
        for (p, _) in libcachyinstall::pacman::BASE {
            if !r.replaces.contains(*p) {
                continue;
            }
            let by: Vec<String> = self
                .selection
                .iter()
                .filter(|s| c.item(s).is_some_and(|i| i.replaces.iter().any(|x| x == p)))
                .map(ToString::to_string)
                .collect();
            items.push(as_item(
                (*p).to_owned(),
                format!("Left out: {} replaces it", by.join(", ")),
                Vec::new(),
            ));
        }
        Category {
            id: REQUIRED.into(),
            name: "Always installed".into(),
            description: "Installed whatever is picked: the base system, the kernels, microcode, the bootloader and filesystem tools for the choices made so far. Items an always-installed package supersedes are drawn under it.".into(),
            choice: Choice::Many,
            hidden: false,
            items,
        }
    }

    /// Items shown in the right pane of the packages page.
    pub fn visible_items(&self) -> Vec<ItemRef> {
        let cats = self.package_categories();
        let f = self.packages.filter.to_lowercase();
        if f.is_empty() {
            let Some(cat) = cats.get(self.packages.category) else {
                return Vec::new();
            };
            let mut v = Vec::new();
            for i in &cat.items {
                v.push(ItemRef::new(&cat.id, &i.id));
                // Under an always-installed package, the items it supersedes.
                if cat.id == REQUIRED {
                    for c in &self.session.catalog.categories {
                        for x in c.items.iter().filter(|x| x.superseded_by.contains(&i.id)) {
                            v.push(ItemRef::new(&c.id, &x.id));
                        }
                    }
                }
            }
            return v;
        }
        cats.iter()
            .flat_map(|cat| cat.items.iter().map(move |i| (cat, i)))
            .filter(|(_, i)| {
                i.id.contains(&f)
                    || i.display_name().to_lowercase().contains(&f)
                    || i.description.to_lowercase().contains(&f)
                    || i.repo_packages()
                        .iter()
                        .chain(i.aur.iter().map(String::as_str).collect::<Vec<_>>().iter())
                        .any(|p| p.contains(&f))
            })
            .map(|(cat, i)| ItemRef::new(&cat.id, &i.id))
            .collect()
    }

    /// Toggles an item, asking first when picking it needs the multilib repository and
    /// that's off.
    pub fn toggle_item(&mut self, r: &ItemRef) {
        if r.category == REQUIRED {
            self.set_status("always installed: it can't be unpicked", false);
            return;
        }
        let c = &self.session.catalog;
        if c.item(r).is_some_and(|i| i.locked) {
            self.set_status(
                "always installed (the base system needs it): it can't be unpicked",
                false,
            );
            return;
        }
        if !self.private_ok
            && !self.selection.contains(r)
            && let Some(pr) = &c.private_repo
        {
            let from_it = c
                .with_requirements(&BTreeSet::from([r.clone()]))
                .iter()
                .filter_map(|x| c.item(x))
                .any(|i| i.pkgbuilds.iter().any(|p| pr.holds(p)));
            if from_it {
                let a = &self.session.answers;
                let user = if a.user.name.is_empty() {
                    "<user>"
                } else {
                    &a.user.name
                };
                self.popup = Some(Popup::ConfirmPrivate {
                    item: r.clone(),
                    name: pr.name.clone(),
                    path: format!(
                        "/home/{user}/{}/{}/{}",
                        a.repos_dir(),
                        libcachyinstall::plan::repo_dir(&pr.repo),
                        pr.path
                    ),
                });
                return;
            }
        }
        if !self.session.answers.multilib && !self.selection.contains(r) {
            let needs: Vec<String> = c
                .with_requirements(&BTreeSet::from([r.clone()]))
                .iter()
                .filter(|x| c.item(x).is_some_and(|i| i.multilib))
                .map(ToString::to_string)
                .collect();
            if !needs.is_empty() {
                self.popup = Some(Popup::ConfirmMultilib {
                    item: r.clone(),
                    needs,
                });
                return;
            }
        }
        self.flip_item(r);
    }

    /// Marks an item to be installed as a dependency, or not any more.
    pub fn toggle_asdeps(&mut self, r: &ItemRef) {
        let c = &self.session.catalog;
        let Some(item) = c.item(r).filter(|_| r.category != REQUIRED) else {
            self.set_status("always installed: pacman decides how", false);
            return;
        };
        if item.locked {
            self.set_status("already a dependency of the base system", false);
            return;
        }
        if item.repo_packages().is_empty() && item.aur.is_empty() && item.pkgbuilds.is_empty() {
            self.set_status("this item installs no package of its own", false);
            return;
        }
        let list = &mut self.session.answers.packages.asdeps;
        let key = r.to_string();
        if let Some(at) = list.iter().position(|x| *x == key) {
            list.remove(at);
            self.set_status("installed explicitly", false);
        } else {
            list.push(key);
            self.set_status(
                "installed as a dependency (pacman -D --asdeps): pacman -Qdt lists it once nothing needs it",
                false,
            );
        }
    }

    /// Toggles an item; in a single-choice category it becomes the choice. Picking an
    /// item picks what it requires; unpicking one unpicks the items that require it.
    fn flip_item(&mut self, r: &ItemRef) {
        let catalog = &self.session.catalog;
        let Some(cat) = catalog.category(&r.category) else {
            return;
        };
        let Some(item) = catalog.item(r) else { return };
        if cat.is_choice(item) {
            // The old choice goes, and with it what needed it (its config).
            let old: Vec<ItemRef> = self
                .selection
                .iter()
                .filter(|x| {
                    x.category == r.category
                        && *x != r
                        && catalog.item(x).is_some_and(|i| cat.is_choice(i))
                })
                .cloned()
                .collect();
            for o in &old {
                for d in catalog.dependents(&self.selection, o) {
                    self.selection.remove(&d);
                }
                self.selection.remove(o);
            }
            self.selection.insert(r.clone());
        } else if self.selection.contains(r) {
            let mut gone = catalog.dependents(&self.selection, r);
            // A meta package's members go with it; a member unpicked unpicks its meta,
            // which would install it anyway.
            let related = item
                .members
                .iter()
                .map(|m| ItemRef::new(&cat.id, m))
                .chain(cat.metas_of(&item.id).map(|m| ItemRef::new(&cat.id, &m.id)));
            for x in related.filter(|x| self.selection.contains(x)) {
                gone.extend(catalog.dependents(&self.selection, &x));
                gone.insert(x);
            }
            gone.remove(r);
            self.selection.remove(r);
            if !gone.is_empty() {
                for g in &gone {
                    self.selection.remove(g);
                }
                let msg = if gone.len() > 8 {
                    format!("also unpicked {} items", gone.len())
                } else {
                    let names: Vec<String> = gone.iter().map(ToString::to_string).collect();
                    format!("also unpicked: {}", names.join(", "))
                };
                self.status = Some((msg, false));
            }
        } else {
            self.selection.insert(r.clone());
            for m in &item.members {
                self.selection.insert(ItemRef::new(&cat.id, m));
            }
        }
        let before = self.selection.len();
        self.selection = catalog.with_requirements(&self.selection);
        if self.selection.len() > before {
            self.status = Some(("picked what it needs too".into(), false));
        }
    }

    fn packages_key(&mut self, k: KeyEvent) {
        let ncat = self.package_categories().len();
        let items = self.visible_items();
        let p = &mut self.packages;
        match k.code {
            KeyCode::Left | KeyCode::Char('h') => p.on_items = false,
            KeyCode::Right | KeyCode::Char('l') => p.on_items = true,
            KeyCode::Up | KeyCode::Char('k') => {
                if p.on_items {
                    p.item = p.item.saturating_sub(1);
                } else {
                    p.category = p.category.saturating_sub(1);
                    p.item = 0;
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if p.on_items {
                    p.item = (p.item + 1).min(items.len().saturating_sub(1));
                } else {
                    p.category = (p.category + 1).min(ncat.saturating_sub(1));
                    p.item = 0;
                }
            }
            KeyCode::Enter | KeyCode::Char(' ') => {
                if p.on_items || !p.filter.is_empty() {
                    if let Some(r) = items.get(p.item).cloned() {
                        self.toggle_item(&r);
                    }
                } else {
                    p.on_items = true;
                }
            }
            KeyCode::Char('/') => {
                let f = p.filter.clone();
                self.start_edit(EditTarget::Filter, f, false);
            }
            KeyCode::Esc => {
                p.filter.clear();
                p.item = 0;
            }
            KeyCode::Char('a') if p.filter.is_empty() => {
                let at = p.category;
                if let Some(cat) = self.package_categories().get(at).cloned()
                    && cat.choice == Choice::Many
                    && cat.id != REQUIRED
                {
                    let refs: Vec<ItemRef> = cat
                        .items
                        .iter()
                        .filter(|i| !i.locked)
                        .map(|i| ItemRef::new(&cat.id, &i.id))
                        .collect();
                    let all = refs.iter().all(|r| self.selection.contains(r));
                    for r in refs {
                        if all {
                            for d in self.session.catalog.dependents(&self.selection, &r) {
                                self.selection.remove(&d);
                            }
                            self.selection.remove(&r);
                        } else {
                            self.selection.insert(r);
                        }
                    }
                    self.selection = self.session.catalog.with_requirements(&self.selection);
                }
            }
            KeyCode::Char('d') => {
                let c = &self.session.catalog;
                self.selection = c.with_requirements(&c.defaults());
                self.set_status("package selection reset to the defaults", false);
            }
            KeyCode::Char('e') => {
                let v = self.session.answers.packages.extra.join(" ");
                self.start_edit(EditTarget::Extra, v, false);
            }
            KeyCode::Char('f') => self.start_edit(EditTarget::Search, String::new(), false),
            KeyCode::Char('D') => {
                let Some(r) = items
                    .get(p.item)
                    .filter(|_| p.on_items || !p.filter.is_empty())
                    .cloned()
                else {
                    return;
                };
                self.toggle_asdeps(&r);
            }
            KeyCode::Char('c') | KeyCode::Char('C') => {
                let Some(r) = items
                    .get(p.item)
                    .filter(|_| p.on_items || !p.filter.is_empty())
                else {
                    return;
                };
                let Some(item) = self
                    .session
                    .catalog
                    .item(r)
                    .filter(|i| !i.dotfiles.is_empty())
                else {
                    self.set_status("this item has no config files", false);
                    return;
                };
                if k.code == KeyCode::Char('c') {
                    self.request = Some(Request::EditConfig(r.clone()));
                } else if libcachyinstall::stage::unstage(item, &mut self.session.context) {
                    self.set_status("edits dropped: the repository's config is installed", false);
                } else {
                    self.set_status("not edited", false);
                }
            }
            KeyCode::Char('i') => {
                if let Some(r) = items
                    .get(p.item)
                    .filter(|_| p.on_items || !p.filter.is_empty())
                {
                    self.request_info(r);
                }
            }
            KeyCode::Char('n') => self.next_page(true),
            _ => {}
        }
    }

    /// Whether some of `item`'s configs were edited before the install.
    pub fn config_edited(&self, item: &libcachyinstall::catalog::Item) -> bool {
        item.dotfiles
            .iter()
            .any(|d| self.session.context.staged.contains(d))
    }

    /// Asks the run loop for the dependencies of an item's packages.
    fn request_info(&mut self, r: &ItemRef) {
        let pkgs: Vec<String> = if r.category == REQUIRED {
            vec![r.item.clone()]
        } else {
            match self.session.catalog.item(r) {
                Some(i) => i
                    .repo_packages()
                    .iter()
                    .map(|s| (*s).to_owned())
                    .chain(i.aur.iter().cloned())
                    .collect(),
                None => Vec::new(),
            }
        };
        if pkgs.is_empty() {
            self.set_status(
                "no repository or AUR package here (a config, or built from a PKGBUILD)",
                false,
            );
            return;
        }
        self.set_status("looking up dependencies...", false);
        self.request = Some(Request::Info(r.to_string(), pkgs));
    }
}

fn help() -> Popup {
    let text = "\
Keys
  Tab / Shift-Tab   next / previous page
  Up / Down, j / k  move
  Left / Right      change a value (choices, toggles)
  Space             toggle / next value
  Enter             edit text, open a list, press a button
  F2                save the answers to a file (for --answers)
  q / Esc           quit (asks first)

Lists
  type              filter
  arrows            move (long lists are grids: Left/Right too)
  Home / End        first / last
  Space             pick (multi-select lists)
  Enter             done

Packages page
  Left / Right      categories / items
  Space / Enter     pick an item
  /                 search every category
  a                 all / none in the category
  d                 back to the defaults
  D                 install the highlighted item as a dependency (pacman --asdeps), or not
  e                 extra packages (any repository package, typed)
  f                 find any package in the repositories and the AUR
  i                 what the highlighted package depends on
  c / C             edit the highlighted config before the install / drop the edits
  n                 next page

Text fields
  Enter             done
  Esc               cancel
  Ctrl-U            clear";
    Popup::Text {
        title: "Help".into(),
        lines: text.lines().map(str::to_owned).collect(),
        scroll: 0,
    }
}
