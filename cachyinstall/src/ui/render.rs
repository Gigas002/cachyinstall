//! Drawing. Only the 16 basic colours and ASCII markers, so it looks the same on the
//! Linux console as in a terminal emulator.

use cachyinstall_tui_ui::atoms::block::titled as block;
use cachyinstall_tui_ui::atoms::lines;
use cachyinstall_tui_ui::atoms::marker::{self, Progress};
use cachyinstall_tui_ui::atoms::popup::overlay;
use cachyinstall_tui_ui::atoms::text::{truncate, wrap_words};
use cachyinstall_tui_ui::molecules::dialog::Dialog;
use cachyinstall_tui_ui::molecules::form_row::{Row, form_row};
use cachyinstall_tui_ui::molecules::grid::{self, Grid};
use cachyinstall_tui_ui::molecules::list_popup::ListPopup;
use cachyinstall_tui_ui::molecules::menu::{Entry, Menu};
use cachyinstall_tui_ui::molecules::text_view::TextView;
use cachyinstall_tui_ui::molecules::title_bar::TitleBar;
use cachyinstall_tui_ui::tokens::theme::{self, Tone};
use libcachyinstall::answers::{Layout as DiskLayout, RootLogin};
use libcachyinstall::catalog::{Choice, ItemRef};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph, Wrap};

use super::fields::{Field, Kind, Page};
use super::wizard::{EditTarget, Picker, Popup, REQUIRED, StepState, Wizard};

fn hl() -> Style {
    theme::highlight()
}

/// Draws the whole screen.
pub fn draw(f: &mut Frame, w: &Wizard) {
    let [top, body, bottom] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(5),
        Constraint::Length(2),
    ])
    .areas(f.area());
    let badge = if w.session.demo {
        Some("DEMO: fake disks, nothing runs")
    } else if w.session.dry_run {
        Some("DRY RUN: the plan is printed, nothing runs")
    } else {
        None
    };
    f.render_widget(
        TitleBar {
            name: "cachyinstall",
            tagline: "minimal CachyOS",
            badge,
        },
        top,
    );
    let [side, main] =
        Layout::horizontal([Constraint::Length(16), Constraint::Min(30)]).areas(body);
    draw_sidebar(f, w, side);
    match w.page {
        Page::Packages => draw_packages(f, w, main),
        Page::Install => draw_install(f, w, main),
        Page::Summary => draw_summary(f, w, main),
        _ => draw_form(f, w, main, &intro(w)),
    }
    draw_bottom(f, w, bottom);
    if let Some(p) = &w.popup {
        draw_popup(f, w, p);
    }
}

fn draw_sidebar(f: &mut Frame, w: &Wizard, area: Rect) {
    let entries = Page::ALL
        .iter()
        .map(|p| {
            let entry = if *p == w.page {
                Entry::Current
            } else if *p == Page::Install && w.install.is_none() {
                Entry::Closed
            } else {
                Entry::Plain
            };
            (p.name(), entry)
        })
        .collect();
    f.render_widget(
        Menu {
            title: "Steps",
            entries,
        },
        area,
    );
}

fn intro(w: &Wizard) -> Vec<Line<'static>> {
    let t = |s: &str| Line::from(s.to_owned());
    match w.page {
        Page::Welcome => {
            let mut v = vec![
                t("Installs a minimal CachyOS: the CachyOS base system, repositories, kernels,"),
                t("drivers and services, without any graphical environment. bcachefs is the"),
                t("default root filesystem. Pick extra software on the Packages page."),
                t(""),
                t("Tab moves between pages, F1 shows every key."),
            ];
            if !w.network.is_empty() {
                v.push(t(""));
                v.push(Line::from(vec![
                    Span::raw("Network: "),
                    Span::styled(w.network.clone(), Tone::Accent.style()),
                ]));
            }
            if !w.session.hardware.uefi {
                v.push(Line::styled(
                    "This machine did not boot in UEFI mode: the installer needs UEFI.",
                    Tone::Bad.style(),
                ));
            }
            v
        }
        Page::Disk => vec![
            t("Where to install. Erasing a disk makes a GPT with an EFI partition (/boot) and"),
            t("the root partition."),
        ],
        Page::Filesystem => vec![
            t("Root filesystem and, for bcachefs, its format options. \"default\" leaves the"),
            t("option to bcachefs."),
        ],
        _ => Vec::new(),
    }
}

fn field_line(fld: &Field, selected: bool, width: usize) -> ListItem<'static> {
    let row = match &fld.kind {
        Kind::Heading => Row::Heading(&fld.label),
        Kind::Button => Row::Button(&fld.label),
        kind => Row::Value {
            label: &fld.label,
            value: &fld.value,
            cycles: matches!(kind, Kind::Choice { options, .. } if options.len() > 1),
        },
    };
    form_row(&row, selected, width)
}

fn draw_form(f: &mut Frame, w: &Wizard, area: Rect, intro: &[Line<'static>]) {
    let b = block(w.page.name());
    let inner = b.inner(area);
    f.render_widget(b, area);
    let h = if intro.is_empty() {
        0
    } else {
        intro.len() as u16 + 1
    };
    let [top, list] = Layout::vertical([Constraint::Length(h), Constraint::Min(1)]).areas(inner);
    f.render_widget(
        Paragraph::new(intro.to_vec()).wrap(Wrap { trim: false }),
        top,
    );
    let fields = w.fields();
    let cur = w.cursor[w.page.index()];
    let items: Vec<ListItem> = fields
        .iter()
        .enumerate()
        .map(|(i, x)| field_line(x, i == cur && w.edit.is_none(), list.width as usize))
        .collect();
    let mut state = ListState::default().with_selected(Some(cur));
    f.render_stateful_widget(List::new(items), list, &mut state);
}

const KEY_W: usize = 14;

fn summary_lines(w: &Wizard, width: usize) -> Vec<Line<'static>> {
    let a = w.answers();
    let mut v: Vec<Line<'static>> = Vec::new();
    let value_w = width.saturating_sub(KEY_W).max(10);
    let kv = |v: &mut Vec<Line<'static>>, k: &str, val: String| {
        for (i, part) in wrap_words(&val, value_w).into_iter().enumerate() {
            let key = if i == 0 { k } else { "" };
            v.push(lines::key_value(key, KEY_W, part));
        }
    };
    let l = &a.locale;
    kv(
        &mut v,
        "Locale",
        format!("{}  keymap {}  {}", l.lang, l.keymap, l.timezone),
    );
    kv(&mut v, "Hostname", a.hostname.clone());
    let disk = match &a.disk {
        DiskLayout::Wipe {
            disk,
            esp_size_mib,
            extra,
        } => {
            let mut s = format!("erase {} ({esp_size_mib} MiB EFI + root)", disk.device);
            for m in extra {
                s.push_str(&format!(", erase {}", m.device));
            }
            s
        }
        DiskLayout::Manual {
            esp,
            format_esp,
            root,
        } => {
            let roots: Vec<&str> = root.iter().map(|m| m.device.as_str()).collect();
            format!(
                "EFI {esp}{}, root {}",
                if *format_esp { " (formatted)" } else { "" },
                roots.join(" + ")
            )
        }
    };
    kv(&mut v, "Disks", disk);
    let mut fs = a.filesystem.name().to_owned();
    if a.filesystem == libcachyinstall::answers::Filesystem::Bcachefs {
        let o = &a.bcachefs;
        if let Some(c) = &o.compression {
            fs.push_str(&format!(", {c}"));
        }
        if o.encrypted {
            fs.push_str(", encrypted");
        }
        if let Some(r) = o.data_replicas {
            fs.push_str(&format!(", {r} replicas"));
        }
    }
    kv(&mut v, "Filesystem", fs);
    kv(
        &mut v,
        "Boot",
        format!("{}  {}", a.boot.loader.name(), a.boot.kernels.join(" ")),
    );
    let root = match a.user.root {
        RootLogin::Locked => "root locked",
        RootLogin::Same => "root: same password",
        RootLogin::Separate => "root: own password",
    };
    kv(&mut v, "User", format!("{} (wheel), {root}", a.user.name));
    let by_cat = libcachyinstall::catalog::group(&w.selection);
    let mut pk: Vec<String> = by_cat
        .iter()
        .map(|(c, items)| format!("{c}: {}", items.join(" ")))
        .collect();
    if !a.packages.extra.is_empty() {
        pk.push(format!("extra: {}", a.packages.extra.join(" ")));
    }
    kv(
        &mut v,
        "Packages",
        pk.first().cloned().unwrap_or_else(|| "none".into()),
    );
    for p in pk.iter().skip(1) {
        kv(&mut v, "", p.clone());
    }
    v.push(Line::from(""));
    let problems = w.problems();
    if problems.is_empty() {
        v.push(Line::styled("Ready to install.", Tone::Good.style()));
    } else {
        v.push(Line::styled(
            format!("{} problem(s) to fix first:", problems.len()),
            Tone::Bad.style(),
        ));
        for p in problems {
            for (i, part) in wrap_words(&p, width.saturating_sub(4).max(10))
                .into_iter()
                .enumerate()
            {
                let lead = if i == 0 { "  - " } else { "    " };
                v.push(Line::styled(format!("{lead}{part}"), Tone::Bad.style()));
            }
        }
    }
    v
}

fn draw_summary(f: &mut Frame, w: &Wizard, area: Rect) {
    let b = block("Summary");
    let inner = b.inner(area);
    f.render_widget(b, area);
    let fields = w.fields();
    let [top, list] =
        Layout::vertical([Constraint::Min(3), Constraint::Length(fields.len() as u16)])
            .areas(inner);
    f.render_widget(Paragraph::new(summary_lines(w, top.width as usize)), top);
    let cur = w.cursor[w.page.index()];
    let items: Vec<ListItem> = fields
        .iter()
        .enumerate()
        .map(|(i, x)| field_line(x, i == cur && w.edit.is_none(), list.width as usize))
        .collect();
    f.render_widget(List::new(items), list);
}

fn draw_packages(f: &mut Frame, w: &Wizard, area: Rect) {
    let c = &w.session.catalog;
    let p = &w.packages;
    let [lists, detail] = Layout::vertical([Constraint::Min(5), Constraint::Length(8)]).areas(area);
    let [left, right] =
        Layout::horizontal([Constraint::Length(30), Constraint::Min(20)]).areas(lists);
    let filtering = !p.filter.is_empty();
    let shown = w.package_categories();
    let cats: Vec<ListItem> = shown
        .iter()
        .enumerate()
        .map(|(i, cat)| {
            let n = w.selection.iter().filter(|r| r.category == cat.id).count();
            let text = if cat.id == REQUIRED {
                format!("{:<22}   all", truncate(&cat.name, 22))
            } else {
                format!(
                    "{:<22} {n:>2}/{:<2}",
                    truncate(&cat.name, 22),
                    cat.items.len()
                )
            };
            let style = if i == p.category && !p.on_items && !filtering {
                hl()
            } else if i == p.category {
                Tone::Plain.strong()
            } else {
                Style::new()
            };
            ListItem::new(text).style(style)
        })
        .collect();
    let mut cs = ListState::default().with_selected(Some(p.category));
    f.render_stateful_widget(List::new(cats).block(block("Categories")), left, &mut cs);

    let refs = w.visible_items();
    // The always-installed category is built for the current answers, not the catalog's.
    let required = &shown[0];
    let lookup = |r: &ItemRef| {
        let cat = if r.category == REQUIRED {
            Some(required)
        } else {
            c.category(&r.category)
        }?;
        Some((cat, cat.items.iter().find(|i| i.id == r.item)?))
    };
    let in_required = !filtering && shown.get(p.category).is_some_and(|x| x.id == REQUIRED);
    let items: Vec<ListItem> = refs
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let Some((cat, item)) = lookup(r) else {
                return ListItem::new("?");
            };
            let on = w.selection.contains(r);
            let mark = match (cat.id == REQUIRED || item.locked, cat.is_choice(item), on) {
                (true, ..) if cat.id == REQUIRED && item.repo_packages().is_empty() => "[-]",
                (true, ..) => "[#]",
                (false, true, on) => marker::radio(on),
                (false, false, on) => marker::check(on),
            };
            let mut tags = String::new();
            if !item.aur.is_empty() {
                tags.push_str(" AUR");
            }
            if !item.pkgbuilds.is_empty() {
                tags.push_str(" PKGBUILD");
            }
            if item.multilib {
                tags.push_str(" multilib");
            }
            if let Some(only) = item.only_with() {
                tags.push_str(&format!(" {only} only"));
            }
            if item.gui {
                tags.push_str(" GUI");
            }
            if item.locked {
                tags.push_str(" always");
            }
            if w.session.answers.packages.asdeps.contains(&r.to_string()) {
                tags.push_str(" asdep");
            }
            if w.config_edited(item) {
                tags.push_str(" edited");
            }
            let name = if filtering {
                format!("{}/{}", r.category, item.display_name())
            } else if in_required && r.category != REQUIRED {
                // A catalog item an always-installed package supersedes.
                format!("  └ {} (superseded, {})", item.display_name(), cat.name)
            } else if cat.is_sub_item(i) {
                // A config (or other add-on) of the item above it.
                format!("  └ {}", item.display_name())
            } else {
                item.display_name().to_owned()
            };
            let style = if i == p.item && (p.on_items || filtering) {
                hl()
            } else if item.locked {
                // Greyed: nothing to change.
                Tone::Dim.style()
            } else {
                Style::new()
            };
            ListItem::new(Line::from(vec![
                Span::raw(format!("{mark} {name}")),
                Span::styled(tags, Tone::Warning.style()),
            ]))
            .style(style)
        })
        .collect();
    let title = if filtering {
        format!("Search \"{}\": {} items", p.filter, refs.len())
    } else {
        shown.get(p.category).map_or_else(String::new, |cat| {
            let kind = if cat.choice == Choice::One {
                "pick one"
            } else {
                "pick any"
            };
            format!("{} ({kind})", cat.name)
        })
    };
    let mut is = ListState::default().with_selected(Some(p.item));
    f.render_stateful_widget(List::new(items).block(block(&title)), right, &mut is);

    let mut lines: Vec<Line> = Vec::new();
    let focused = if p.on_items || filtering {
        refs.get(p.item)
    } else {
        None
    };
    if let Some((cat, item)) = focused.and_then(lookup) {
        if cat.id == REQUIRED {
            let head = if item.repo_packages().is_empty() {
                ""
            } else {
                "Always installed: "
            };
            lines.push(Line::from(format!("{head}{}", item.description)));
        } else {
            lines.push(Line::from(item.description.clone()));
            let picked = w
                .selection
                .contains(focused.unwrap_or(&ItemRef::new("", "")));
            if item.locked {
                lines.push(Line::styled(
                    "Always installed: the base system depends on it, so it can't be unpicked",
                    Tone::Dim.style(),
                ));
            } else if !item.why.is_empty() {
                let on = if item.selected { "On" } else { "Off" };
                lines.push(Line::styled(
                    format!("{on} by default: {}", item.why),
                    Tone::Accent.style(),
                ));
            }
            if !item.superseded_by.is_empty() {
                let by: Vec<String> = item
                    .superseded_by
                    .iter()
                    .map(|s| match ItemRef::parse(s) {
                        Some(x) => {
                            let state = if w.selection.contains(&x) {
                                "picked"
                            } else {
                                "not picked"
                            };
                            format!("{s} ({state})")
                        }
                        None => format!("{s} (always installed)"),
                    })
                    .collect();
                lines.push(Line::styled(
                    format!("superseded by: {}", by.join(", ")),
                    Tone::Dim.style(),
                ));
            }
            if !item.members.is_empty() {
                lines.push(Line::styled(
                    format!(
                        "Installs {} packages, listed under it: picked, they come as its dependencies",
                        item.members.len()
                    ),
                    Tone::Dim.style(),
                ));
            }
            for m in cat.metas_of(&item.id) {
                let state = if w.selection.contains(&ItemRef::new(&cat.id, &m.id)) {
                    "picked: installed as its dependency"
                } else {
                    "not picked: installed on its own"
                };
                lines.push(Line::styled(
                    format!("Part of {} ({state})", m.display_name()),
                    Tone::Dim.style(),
                ));
            }
            if item.gui && !picked {
                lines.push(Line::styled(
                    "Recommended with a graphical session",
                    Tone::Dim.style(),
                ));
            }
            if w.config_edited(item) {
                lines.push(Line::styled(
                    "Config edited: the edited copy is installed (C drops it)",
                    Tone::Accent.style(),
                ));
            } else if !item.dotfiles.is_empty() {
                lines.push(Line::styled(
                    "c opens its files, fitted to this machine, in an editor",
                    Tone::Dim.style(),
                ));
            }
        }
        let mut pk: Vec<String> = item
            .repo_packages()
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        pk.extend(item.aur.iter().map(|a| format!("{a} (AUR)")));
        pk.extend(item.pkgbuilds.iter().map(|b| {
            format!(
                "{} (PKGBUILD)",
                b.path.rsplit('/').next().unwrap_or(&b.path)
            )
        }));
        if !pk.is_empty() {
            lines.push(Line::styled(
                format!("packages: {}", pk.join(" ")),
                Tone::Dim.style(),
            ));
        }
        if !item.services.is_empty() || !item.user_services.is_empty() {
            let mut s = item.services.clone();
            s.extend(item.user_services.iter().map(|u| format!("{u} (user)")));
            lines.push(Line::styled(
                format!("enables: {}", s.join(" ")),
                Tone::Dim.style(),
            ));
        }
    } else if let Some(cat) = shown.get(p.category) {
        lines.push(Line::from(cat.description.clone()));
    }
    let extra = &w.session.answers.packages.extra;
    if !extra.is_empty() {
        lines.push(Line::styled(
            format!("extra packages: {}", extra.join(" ")),
            Tone::Accent.style(),
        ));
    }
    let extra_aur = &w.session.answers.packages.extra_aur;
    if !extra_aur.is_empty() {
        lines.push(Line::styled(
            format!("extra AUR packages: {}", extra_aur.join(" ")),
            Tone::Accent.style(),
        ));
    }
    f.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: true })
            .block(block("Details")),
        detail,
    );
}

fn draw_install(f: &mut Frame, w: &Wizard, area: Rect) {
    let Some(i) = &w.install else { return };
    let [left, right] =
        Layout::horizontal([Constraint::Length(42), Constraint::Min(20)]).areas(area);
    let steps: Vec<ListItem> = i
        .steps
        .iter()
        .map(|(t, s)| {
            let (m, st) = marker::progress(match s {
                StepState::Waiting => Progress::Waiting,
                StepState::Running => Progress::Running,
                StepState::Done => Progress::Done,
                StepState::Failed => Progress::Failed,
            });
            ListItem::new(format!("{m} {}", truncate(t, 36))).style(st)
        })
        .collect();
    f.render_widget(List::new(steps).block(block("Progress")), left);
    let b = block(if i.scroll > 0 {
        "Log (scrolled; Down to follow)"
    } else {
        "Log"
    });
    let inner = b.inner(right);
    let h = inner.height as usize;
    let end = i.log.len().saturating_sub(i.scroll);
    let start = end.saturating_sub(h);
    let lines: Vec<Line> = i.log[start..end]
        .iter()
        .map(|l| {
            let st = if l.starts_with("==>") {
                Tone::Accent.strong()
            } else if l.starts_with("warning:") {
                Tone::Warning.style()
            } else if l.starts_with("error:") {
                Tone::Bad.style()
            } else if l.starts_with("  ->") {
                Style::new()
            } else {
                Tone::Dim.style()
            };
            Line::styled(l.clone(), st)
        })
        .collect();
    f.render_widget(b, right);
    f.render_widget(Paragraph::new(lines), inner);
}

fn draw_bottom(f: &mut Frame, w: &Wizard, area: Rect) {
    let [l1, l2] = Layout::vertical([Constraint::Length(1), Constraint::Length(1)]).areas(area);
    let first = if let Some(e) = &w.edit {
        let shown = if e.secret {
            "*".repeat(e.buffer.chars().count())
        } else {
            e.buffer.clone()
        };
        let what = match e.target {
            EditTarget::Field(_) => "edit",
            EditTarget::Filter => "search",
            EditTarget::Extra => "extra packages",
            EditTarget::SavePath => "save answers to",
            EditTarget::Confirm => "type yes",
            EditTarget::Search => "find package (repositories and AUR)",
        };
        lines::prompt(what, &shown)
    } else if let Some((m, err)) = &w.status {
        lines::status(m, *err)
    } else {
        let help = match w.page {
            Page::Packages | Page::Install | Page::Summary => String::new(),
            _ => w
                .fields()
                .get(w.cursor[w.page.index()])
                .map_or(String::new(), |x| x.help.to_string()),
        };
        lines::hint(&help)
    };
    f.render_widget(Paragraph::new(first), l1);
    let keys = if w.edit.is_some() {
        "Enter done  Esc cancel  Ctrl-U clear"
    } else {
        match (w.page, &w.install) {
            (Page::Install, Some(i)) => match &i.result {
                None => "Up/Down/PgUp/PgDn scroll the log",
                Some(Ok(())) if w.session.demo => "Enter quit (demo done)  Up/Down scroll",
                Some(Ok(())) => "Enter reboot  q quit to the shell  Up/Down scroll",
                Some(Err(_)) => "q quit (the log is in the log file)  Up/Down scroll",
            },
            (Page::Packages, _) => {
                "Left/Right panes  Space pick  / search  a all  d defaults  e extra  Tab next  F1 help"
            }
            _ => {
                "Up/Down move  Left/Right change  Enter edit  Tab next page  F2 save  F1 help  q quit"
            }
        }
    };
    f.render_widget(Paragraph::new(lines::key_bar(keys)), l2);
}

fn draw_popup(f: &mut Frame, w: &Wizard, p: &Popup) {
    let area = f.area();
    match p {
        Popup::ConfirmQuit => {
            let text = if w.install.as_ref().is_some_and(|i| i.result == Some(Ok(()))) {
                "Quit to the shell? (y/n)"
            } else {
                "Quit without installing? (y/n)"
            };
            f.render_widget(
                Dialog {
                    title: "Quit",
                    width: 44,
                    height: 5,
                    lines: vec![Line::from(text)],
                },
                area,
            );
        }
        Popup::ConfirmPrivate { name, path, .. } => {
            let lines = vec![
                Line::from(" This is one of the private PKGBUILDs. Picking it clones their"),
                Line::from(" repository into the new home and, with paru, adds a local"),
                Line::from(format!(
                    " [{name}] repository to paru.conf so paru updates them:"
                )),
                Line::styled(format!("   {path}"), Tone::Accent.style()),
                Line::from(" (the folder is set on the User page)"),
                Line::from(""),
                Line::from(" Go ahead? (y/n)"),
            ];
            f.render_widget(
                Dialog {
                    title: "private PKGBUILDs",
                    width: 76,
                    height: 10,
                    lines,
                },
                area,
            );
        }
        Popup::ConfirmMultilib { needs, .. } => {
            let mut lines = vec![
                Line::from(" You're going to install packages that need the multilib"),
                Line::from(" repository (32-bit libraries), which is off:"),
            ];
            lines.extend(
                needs
                    .iter()
                    .map(|n| Line::styled(format!("   {n}"), Tone::Warning.strong())),
            );
            lines.push(Line::from(""));
            lines.push(Line::from(" Turn multilib on and pick them? (y/n)"));
            f.render_widget(
                Dialog {
                    title: "multilib",
                    width: 72,
                    height: needs.len() as u16 + 8,
                    lines,
                },
                area,
            );
        }
        Popup::ConfirmInstall { warnings, .. } => {
            let mut lines: Vec<Line> = warnings
                .iter()
                .map(|x| Line::styled(format!(" {x}"), Tone::Bad.strong()))
                .collect();
            lines.push(Line::from(""));
            lines.push(Line::from(" Type yes and Enter to install; Esc cancels."));
            // What was typed, in the popup itself: the bottom line is easy to miss.
            let typed = w
                .edit
                .as_ref()
                .filter(|e| e.target == EditTarget::Confirm)
                .map_or("", |e| e.buffer.as_str());
            lines.push(Line::from(vec![
                Span::raw(" > "),
                Span::styled(format!("{typed}_"), Tone::Accent.strong()),
            ]));
            f.render_widget(
                Dialog {
                    title: "Confirm",
                    width: 64,
                    height: warnings.len() as u16 + 7,
                    lines,
                },
                area,
            );
        }
        Popup::Text {
            title,
            lines,
            scroll,
        } => f.render_widget(
            TextView {
                title,
                footer: " Up/Down/PgUp/PgDn/g/G scroll, any other key closes ",
                lines: lines.iter().map(|l| Line::from(l.as_str())).collect(),
                scroll: *scroll,
            },
            area,
        ),
        Popup::Search {
            query,
            results,
            picked,
            index,
        } => {
            let width = usize::from(overlay(area).width.saturating_sub(4));
            let items: Vec<ListItem> = results
                .iter()
                .zip(picked)
                .map(|(x, on)| {
                    let src = if x.aur { " AUR" } else { "" };
                    let head = format!("{} {} {}", marker::check(*on), x.name, x.version);
                    let room = width.saturating_sub(head.chars().count() + src.len() + 3);
                    ListItem::new(Line::from(vec![
                        Span::raw(head),
                        Span::styled(src, Tone::Warning.style()),
                        Span::styled(
                            format!("  {}", truncate(&x.description, room)),
                            Tone::Dim.style(),
                        ),
                    ]))
                })
                .collect();
            let title = format!("Search \"{query}\": {} found", results.len());
            f.render_widget(
                ListPopup {
                    title: &title,
                    footer: Some(
                        " Space pick, Enter done, Esc cancel; AUR ones need an AUR helper ",
                    ),
                    size: None,
                    items,
                    selected: *index,
                    highlight: true,
                },
                area,
            );
        }
        Popup::Picker(pk) if pk.grid => draw_grid(f, pk),
        Popup::Picker(pk) => {
            let visible = pk.visible();
            let h = (visible.len() as u16 + 3).clamp(6, area.height.saturating_sub(4));
            let title = if pk.filter.is_empty() {
                format!("{} (type to filter)", pk.title)
            } else {
                format!("{} [{}]", pk.title, pk.filter)
            };
            let items: Vec<ListItem> = visible
                .iter()
                .enumerate()
                .map(|(row, &o)| {
                    let mark = match &pk.picked {
                        Some(picked) => format!("{} ", marker::check(picked[o])),
                        None => String::new(),
                    };
                    let st = if row == pk.index { hl() } else { Style::new() };
                    ListItem::new(format!("{mark}{}", pk.options[o])).style(st)
                })
                .collect();
            f.render_widget(
                ListPopup {
                    title: &title,
                    footer: None,
                    size: Some((70, h)),
                    items,
                    selected: pk.index,
                    highlight: false,
                },
                area,
            );
        }
    }
}

/// A long single-choice list in columns, filling the screen: type to narrow it.
fn draw_grid(f: &mut Frame, pk: &Picker) {
    let area = f.area();
    let visible = pk.visible();
    let title = if pk.filter.is_empty() {
        format!("{} (type to filter; arrows move)", pk.title)
    } else {
        format!(
            "{}  filter: {}_  ({} of {})",
            pk.title,
            pk.filter,
            visible.len(),
            pk.options.len()
        )
    };
    f.render_widget(
        Grid {
            title: &title,
            footer: " Enter picks  Esc cancels  Backspace edits the filter ",
            cells: visible.iter().map(|&o| pk.options[o].as_str()).collect(),
            columns: grid::columns(&pk.options, area.width),
            selected: pk.index,
        },
        area,
    );
}
