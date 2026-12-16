//! The installer's one screen, the wizard: its state, and what changes it. No terminal
//! here: the loop feeds keys ([`keys`]) and install events in, and carries out the
//! [`Request`]s that come out.

use std::collections::BTreeSet;

use libcachyinstall::answers::{Layout, RootLogin, Secret};
use libcachyinstall::catalog::{Category, Choice, Item, ItemRef};
use libcachyinstall::disk;
use libcachyinstall::plan::{self, Plan};
use libcachyinstall::runner::Event;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

pub mod fields;
mod keys;
#[cfg(test)]
mod tests;
pub mod view;
pub mod view_model;

use self::fields::{Field, FieldId, Kind, Page};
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

/// Columns of a grid picker on a screen `width` wide.
pub use cachyinstall_tui_ui::molecules::grid::columns as grid_columns;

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
    /// Scroll offset for the Summary page's facts list.
    pub summary_scroll: usize,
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
    /// Terminal width, for grid pickers (set by the run loop).
    pub width: u16,
    /// The loop should exit.
    pub quit: bool,
    /// For the run loop.
    pub request: Option<Request>,
    /// Monotonic id for background package lookups.
    next_lookup: u64,
    /// Currently active background lookup id, if any (`Esc` cancels it).
    pub pending_lookup: Option<u64>,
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
            summary_scroll: 0,
            edit: None,
            popup: None,
            status: None,
            install: None,
            network: String::new(),
            width: 80,
            quit: false,
            request: None,
            next_lookup: 0,
            pending_lookup: None,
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
            self.pending_lookup = None;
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

    fn start_edit(&mut self, target: EditTarget, buffer: String, secret: bool) {
        self.edit = Some(Edit {
            target,
            buffer,
            secret,
        });
    }

    /// Allocates and records a new background lookup id, superseding any older one.
    pub fn begin_lookup(&mut self) -> u64 {
        self.next_lookup += 1;
        let id = self.next_lookup;
        self.pending_lookup = Some(id);
        id
    }

    /// Cancels an in-flight background lookup; returns whether one was running.
    pub fn cancel_lookup(&mut self) -> bool {
        if self.pending_lookup.take().is_some() {
            self.set_status("lookup cancelled", false);
            true
        } else {
            false
        }
    }

    /// Applies an async dependency lookup result if it still matches the active lookup.
    pub fn lookup_info_ready(
        &mut self,
        id: u64,
        title: &str,
        found: Result<Vec<libcachyinstall::query::PackageInfo>, String>,
    ) {
        if self.pending_lookup == Some(id) {
            self.pending_lookup = None;
            self.show_info(title, found);
        }
    }

    /// Applies an async package search result if it still matches the active lookup.
    pub fn lookup_search_ready(
        &mut self,
        id: u64,
        query: String,
        found: Result<Vec<libcachyinstall::query::Found>, String>,
    ) {
        if self.pending_lookup == Some(id) {
            self.pending_lookup = None;
            self.show_search(query, found);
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
            FieldId::ViewPlan => {
                let problems = self.problems();
                if !problems.is_empty() {
                    self.show_problems(&problems);
                    return;
                }
                match self.build_plan() {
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
                }
            }
            FieldId::Install => self.confirm_install(),
            _ => {}
        }
    }

    /// Shows the current problems in a popup and status bar so they can't be missed.
    fn show_problems(&mut self, problems: &[String]) {
        self.set_status(
            format!("fix {} problem(s) first (listed at top)", problems.len()),
            true,
        );
        self.popup = Some(Popup::Text {
            title: format!("{} problem(s) to fix first", problems.len()),
            lines: problems.iter().map(|p| format!("- {p}")).collect(),
            scroll: 0,
        });
    }

    /// The plan for the current answers, or why there is none.
    pub fn build_plan(&self) -> Result<Plan, String> {
        let problems = self.problems();
        if !problems.is_empty() {
            return Err(format!(
                "fix {} problem(s) first (listed at top)",
                problems.len()
            ));
        }
        let s = &self.session;
        plan::build(&self.answers(), &s.catalog, &s.hardware, &s.context).map_err(|e| e.to_string())
    }

    fn confirm_install(&mut self) {
        let problems = self.problems();
        if !problems.is_empty() {
            self.show_problems(&problems);
            return;
        }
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
        let mut replaced: Vec<ItemRef> = Vec::new();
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
            self.selection.insert(r.clone());
            for o in &old {
                for d in catalog.dependents(&self.selection, o) {
                    self.selection.remove(&d);
                }
                self.selection.remove(o);
            }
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
            // Auto-swap mutually conflicting items, keeping shared dependents (requires_any).
            let conflicts = catalog.conflicts_of(r);
            replaced = self
                .selection
                .iter()
                .filter(|x| conflicts.contains(*x))
                .cloned()
                .collect();
            for c in &replaced {
                for d in catalog.dependents(&self.selection, c) {
                    self.selection.remove(&d);
                }
                self.selection.remove(c);
            }
        }
        let before = self.selection.len();
        self.selection = catalog.with_requirements(&self.selection);
        if !replaced.is_empty() {
            let names: Vec<&str> = replaced.iter().map(|x| x.item.as_str()).collect();
            self.status = Some((
                format!("replaced {} with {}", names.join(", "), r.item),
                false,
            ));
        } else if self.selection.len() > before {
            self.status = Some(("picked what it needs too".into(), false));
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
        self.set_status("looking up dependencies... (Esc to cancel)", false);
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
