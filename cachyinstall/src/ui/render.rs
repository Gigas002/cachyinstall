//! Drawing. Only the 16 basic colours and ASCII markers, so it looks the same on the
//! Linux console as in a terminal emulator.

use libcachyinstall::answers::{Layout as DiskLayout, RootLogin};
use libcachyinstall::catalog::{Choice, ItemRef};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap};

use super::fields::{Field, Kind, Page};
use super::wizard::{EditTarget, Picker, Popup, REQUIRED, StepState, Wizard, grid_columns};

const ACCENT: Color = Color::Cyan;
const WARN: Color = Color::Yellow;
const BAD: Color = Color::Red;
const GOOD: Color = Color::Green;
const DIM: Color = Color::DarkGray;

fn hl() -> Style {
    Style::new().fg(Color::Black).bg(ACCENT)
}

fn block(title: &str) -> Block<'_> {
    Block::new()
        .borders(Borders::ALL)
        .title(format!(" {title} "))
}

/// Draws the whole screen.
pub fn draw(f: &mut Frame, w: &Wizard) {
    let [top, body, bottom] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(5),
        Constraint::Length(2),
    ])
    .areas(f.area());
    let mode = if w.session.demo {
        Span::styled(
            " DEMO: fake disks, nothing runs ",
            Style::new().fg(Color::Black).bg(WARN),
        )
    } else if w.session.dry_run {
        Span::styled(
            " DRY RUN: the plan is printed, nothing runs ",
            Style::new().fg(Color::Black).bg(WARN),
        )
    } else {
        Span::raw("")
    };
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(
                " cachyinstall ",
                Style::new()
                    .fg(Color::Black)
                    .bg(ACCENT)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(" minimal CachyOS  "),
            mode,
        ])),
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
    let items: Vec<ListItem> = Page::ALL
        .iter()
        .map(|p| {
            let marker = if *p == w.page { ">" } else { " " };
            let style = if *p == w.page {
                hl()
            } else if *p == Page::Install && w.install.is_none() {
                Style::new().fg(DIM)
            } else {
                Style::new()
            };
            ListItem::new(format!("{marker} {}", p.name())).style(style)
        })
        .collect();
    f.render_widget(List::new(items).block(block("Steps")), area);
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
                    Span::styled(w.network.clone(), Style::new().fg(ACCENT)),
                ]));
            }
            if !w.session.hardware.uefi {
                v.push(Line::styled(
                    "This machine did not boot in UEFI mode: the installer needs UEFI.",
                    Style::new().fg(BAD),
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
    if fld.kind == Kind::Heading {
        return ListItem::new(Line::styled(
            format!("-- {} --", fld.label),
            Style::new().fg(ACCENT).add_modifier(Modifier::BOLD),
        ));
    }
    let label_w = 26.min(width / 2);
    let value = match &fld.kind {
        Kind::Choice { options, .. } if options.len() > 1 => format!("< {} >", fld.value),
        Kind::Button => format!("[ {} ]", fld.label),
        _ => fld.value.clone(),
    };
    let text = if fld.kind == Kind::Button {
        value
    } else {
        format!("{:<label_w$} {value}", fld.label)
    };
    let style = if selected { hl() } else { Style::new() };
    ListItem::new(text).style(style)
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

/// Words of `text` in lines of at most `width` columns (a longer word gets its own line).
pub fn wrap_words(text: &str, width: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width {
            out.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() || out.is_empty() {
        out.push(line);
    }
    out
}

const KEY_W: usize = 14;

fn summary_lines(w: &Wizard, width: usize) -> Vec<Line<'static>> {
    let a = w.answers();
    let mut v: Vec<Line<'static>> = Vec::new();
    let value_w = width.saturating_sub(KEY_W).max(10);
    let kv = |v: &mut Vec<Line<'static>>, k: &str, val: String| {
        for (i, part) in wrap_words(&val, value_w).into_iter().enumerate() {
            let key = if i == 0 {
                format!("{k:<KEY_W$}")
            } else {
                " ".repeat(KEY_W)
            };
            v.push(Line::from(vec![
                Span::styled(key, Style::new().fg(ACCENT)),
                Span::raw(part),
            ]));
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
        v.push(Line::styled("Ready to install.", Style::new().fg(GOOD)));
    } else {
        v.push(Line::styled(
            format!("{} problem(s) to fix first:", problems.len()),
            Style::new().fg(BAD),
        ));
        for p in problems {
            for (i, part) in wrap_words(&p, width.saturating_sub(4).max(10))
                .into_iter()
                .enumerate()
            {
                let lead = if i == 0 { "  - " } else { "    " };
                v.push(Line::styled(format!("{lead}{part}"), Style::new().fg(BAD)));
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
                Style::new().add_modifier(Modifier::BOLD)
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
                (false, true, true) => "(*)",
                (false, true, false) => "( )",
                (false, false, true) => "[x]",
                (false, false, false) => "[ ]",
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
                Style::new().fg(DIM)
            } else {
                Style::new()
            };
            ListItem::new(Line::from(vec![
                Span::raw(format!("{mark} {name}")),
                Span::styled(tags, Style::new().fg(WARN)),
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
                    Style::new().fg(DIM),
                ));
            } else if !item.why.is_empty() {
                let on = if item.selected { "On" } else { "Off" };
                lines.push(Line::styled(
                    format!("{on} by default: {}", item.why),
                    Style::new().fg(ACCENT),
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
                    Style::new().fg(DIM),
                ));
            }
            if !item.members.is_empty() {
                lines.push(Line::styled(
                    format!(
                        "Installs {} packages, listed under it: picked, they come as its dependencies",
                        item.members.len()
                    ),
                    Style::new().fg(DIM),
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
                    Style::new().fg(DIM),
                ));
            }
            if item.gui && !picked {
                lines.push(Line::styled(
                    "Recommended with a graphical session",
                    Style::new().fg(DIM),
                ));
            }
            if w.config_edited(item) {
                lines.push(Line::styled(
                    "Config edited: the edited copy is installed (C drops it)",
                    Style::new().fg(ACCENT),
                ));
            } else if !item.dotfiles.is_empty() {
                lines.push(Line::styled(
                    "c opens its files, fitted to this machine, in an editor",
                    Style::new().fg(DIM),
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
                Style::new().fg(DIM),
            ));
        }
        if !item.services.is_empty() || !item.user_services.is_empty() {
            let mut s = item.services.clone();
            s.extend(item.user_services.iter().map(|u| format!("{u} (user)")));
            lines.push(Line::styled(
                format!("enables: {}", s.join(" ")),
                Style::new().fg(DIM),
            ));
        }
    } else if let Some(cat) = shown.get(p.category) {
        lines.push(Line::from(cat.description.clone()));
    }
    let extra = &w.session.answers.packages.extra;
    if !extra.is_empty() {
        lines.push(Line::styled(
            format!("extra packages: {}", extra.join(" ")),
            Style::new().fg(ACCENT),
        ));
    }
    let extra_aur = &w.session.answers.packages.extra_aur;
    if !extra_aur.is_empty() {
        lines.push(Line::styled(
            format!("extra AUR packages: {}", extra_aur.join(" ")),
            Style::new().fg(ACCENT),
        ));
    }
    f.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: true })
            .block(block("Details")),
        detail,
    );
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_owned()
    } else {
        let mut t: String = s.chars().take(n.saturating_sub(1)).collect();
        t.push('~');
        t
    }
}

fn draw_install(f: &mut Frame, w: &Wizard, area: Rect) {
    let Some(i) = &w.install else { return };
    let [left, right] =
        Layout::horizontal([Constraint::Length(42), Constraint::Min(20)]).areas(area);
    let steps: Vec<ListItem> = i
        .steps
        .iter()
        .map(|(t, s)| {
            let (m, st) = match s {
                StepState::Waiting => ("[ ]", Style::new().fg(DIM)),
                StepState::Running => ("[>]", Style::new().fg(ACCENT).add_modifier(Modifier::BOLD)),
                StepState::Done => ("[x]", Style::new().fg(GOOD)),
                StepState::Failed => ("[!]", Style::new().fg(BAD).add_modifier(Modifier::BOLD)),
            };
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
                Style::new().fg(ACCENT).add_modifier(Modifier::BOLD)
            } else if l.starts_with("warning:") {
                Style::new().fg(WARN)
            } else if l.starts_with("error:") {
                Style::new().fg(BAD)
            } else if l.starts_with("  ->") {
                Style::new()
            } else {
                Style::new().fg(DIM)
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
        Line::from(vec![
            Span::styled(
                format!(" {what}: "),
                Style::new().fg(Color::Black).bg(ACCENT),
            ),
            Span::raw(format!(" {shown}_")),
        ])
    } else if let Some((m, err)) = &w.status {
        Line::styled(
            format!(" {m}"),
            Style::new().fg(if *err { BAD } else { GOOD }),
        )
    } else {
        let help = match w.page {
            Page::Packages | Page::Install | Page::Summary => String::new(),
            _ => w
                .fields()
                .get(w.cursor[w.page.index()])
                .map_or(String::new(), |x| x.help.to_string()),
        };
        Line::styled(format!(" {help}"), Style::new().fg(DIM))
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
    f.render_widget(
        Paragraph::new(Line::styled(
            format!(" {keys}"),
            Style::new().fg(Color::Black).bg(Color::Gray),
        )),
        l2,
    );
}

fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width);
    let h = h.min(area.height);
    Rect::new(
        area.x + (area.width - w) / 2,
        area.y + (area.height - h) / 2,
        w,
        h,
    )
}

fn draw_popup(f: &mut Frame, w: &Wizard, p: &Popup) {
    let area = f.area();
    match p {
        Popup::ConfirmQuit => {
            let r = centered(area, 44, 5);
            f.render_widget(Clear, r);
            let text = if w.install.as_ref().is_some_and(|i| i.result == Some(Ok(()))) {
                "Quit to the shell? (y/n)"
            } else {
                "Quit without installing? (y/n)"
            };
            f.render_widget(Paragraph::new(text).block(block("Quit")), r);
        }
        Popup::ConfirmPrivate { name, path, .. } => {
            let r = centered(area, 76, 10);
            f.render_widget(Clear, r);
            let lines = vec![
                Line::from(" This is one of the private PKGBUILDs. Picking it clones their"),
                Line::from(" repository into the new home and, with paru, adds a local"),
                Line::from(format!(
                    " [{name}] repository to paru.conf so paru updates them:"
                )),
                Line::styled(format!("   {path}"), Style::new().fg(ACCENT)),
                Line::from(" (the folder is set on the User page)"),
                Line::from(""),
                Line::from(" Go ahead? (y/n)"),
            ];
            f.render_widget(Paragraph::new(lines).block(block("private PKGBUILDs")), r);
        }
        Popup::ConfirmMultilib { needs, .. } => {
            let r = centered(area, 72, needs.len() as u16 + 8);
            f.render_widget(Clear, r);
            let mut lines = vec![
                Line::from(" You're going to install packages that need the multilib"),
                Line::from(" repository (32-bit libraries), which is off:"),
            ];
            lines.extend(needs.iter().map(|n| {
                Line::styled(
                    format!("   {n}"),
                    Style::new().fg(WARN).add_modifier(Modifier::BOLD),
                )
            }));
            lines.push(Line::from(""));
            lines.push(Line::from(" Turn multilib on and pick them? (y/n)"));
            f.render_widget(Paragraph::new(lines).block(block("multilib")), r);
        }
        Popup::ConfirmInstall { warnings, .. } => {
            let r = centered(area, 64, warnings.len() as u16 + 7);
            f.render_widget(Clear, r);
            let mut lines: Vec<Line> = warnings
                .iter()
                .map(|x| {
                    Line::styled(
                        format!(" {x}"),
                        Style::new().fg(BAD).add_modifier(Modifier::BOLD),
                    )
                })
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
                Span::styled(
                    format!("{typed}_"),
                    Style::new().fg(ACCENT).add_modifier(Modifier::BOLD),
                ),
            ]));
            f.render_widget(Paragraph::new(lines).block(block("Confirm")), r);
        }
        Popup::Text {
            title,
            lines,
            scroll,
        } => {
            let r = centered(
                area,
                area.width.saturating_sub(4),
                area.height.saturating_sub(2),
            );
            f.render_widget(Clear, r);
            let b =
                block(title).title_bottom(" Up/Down/PgUp/PgDn/g/G scroll, any other key closes ");
            let text: Vec<Line> = lines
                .iter()
                .skip(*scroll)
                .map(|l| Line::from(l.clone()))
                .collect();
            f.render_widget(Paragraph::new(text).block(b), r);
        }
        Popup::Search {
            query,
            results,
            picked,
            index,
        } => {
            let r = centered(
                area,
                area.width.saturating_sub(4),
                area.height.saturating_sub(2),
            );
            f.render_widget(Clear, r);
            let width = usize::from(r.width.saturating_sub(4));
            let rows: Vec<ListItem> = results
                .iter()
                .zip(picked)
                .map(|(x, on)| {
                    let mark = if *on { "[x]" } else { "[ ]" };
                    let src = if x.aur { " AUR" } else { "" };
                    let head = format!("{mark} {} {}", x.name, x.version);
                    let room = width.saturating_sub(head.chars().count() + src.len() + 3);
                    ListItem::new(Line::from(vec![
                        Span::raw(head),
                        Span::styled(src, Style::new().fg(WARN)),
                        Span::styled(
                            format!("  {}", truncate(&x.description, room)),
                            Style::new().fg(DIM),
                        ),
                    ]))
                })
                .collect();
            let title = format!("Search \"{query}\": {} found", results.len());
            let b = block(&title)
                .title_bottom(" Space pick, Enter done, Esc cancel; AUR ones need an AUR helper ");
            let mut st = ListState::default().with_selected(Some(*index));
            f.render_stateful_widget(List::new(rows).block(b).highlight_style(hl()), r, &mut st);
        }
        Popup::Picker(pk) if pk.grid => draw_grid(f, pk),
        Popup::Picker(pk) => {
            let visible = pk.visible();
            let h = (visible.len() as u16 + 3).clamp(6, area.height.saturating_sub(4));
            let r = centered(area, 70, h);
            f.render_widget(Clear, r);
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
                        Some(picked) if picked[o] => "[x] ",
                        Some(_) => "[ ] ",
                        None => "",
                    };
                    let st = if row == pk.index { hl() } else { Style::new() };
                    ListItem::new(format!("{mark}{}", pk.options[o])).style(st)
                })
                .collect();
            let mut s = ListState::default().with_selected(Some(pk.index));
            f.render_stateful_widget(List::new(items).block(block(&title)), r, &mut s);
        }
    }
}

/// A long single-choice list in columns, filling the screen: type to narrow it.
fn draw_grid(f: &mut Frame, pk: &Picker) {
    let area = f.area();
    let r = centered(
        area,
        area.width.saturating_sub(4),
        area.height.saturating_sub(2),
    );
    f.render_widget(Clear, r);
    let visible = pk.visible();
    let cols = grid_columns(&pk.options, area.width);
    let cell = usize::from(r.width.saturating_sub(2)) / cols;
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
    let b = block(&title).title_bottom(" Enter picks  Esc cancels  Backspace edits the filter ");
    let inner = b.inner(r);
    f.render_widget(b, r);
    let height = usize::from(inner.height).max(1);
    let sel_row = pk.index / cols;
    let first = sel_row.saturating_sub(height - 1);
    let lines: Vec<Line> = visible
        .chunks(cols)
        .enumerate()
        .skip(first)
        .take(height)
        .map(|(row, chunk)| {
            Line::from(
                chunk
                    .iter()
                    .enumerate()
                    .map(|(c, &o)| {
                        let text = format!(
                            " {:<w$}",
                            truncate(&pk.options[o], cell.saturating_sub(2)),
                            w = cell.saturating_sub(1)
                        );
                        if row * cols + c == pk.index {
                            Span::styled(text, hl())
                        } else {
                            Span::raw(text)
                        }
                    })
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    if lines.is_empty() {
        f.render_widget(Paragraph::new(" nothing matches"), inner);
    } else {
        f.render_widget(Paragraph::new(lines), inner);
    }
}
