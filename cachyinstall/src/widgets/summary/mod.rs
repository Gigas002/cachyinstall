//! The summary page: what will be installed, what must be fixed first, and its buttons.

use cachyinstall_tui_ui::atoms::block::titled;
use cachyinstall_tui_ui::atoms::lines;
use cachyinstall_tui_ui::atoms::text::wrap_words;
use cachyinstall_tui_ui::tokens::theme::Tone;
use libcachyinstall::answers::{Filesystem, Layout as DiskLayout, RootLogin};
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::Line;
use ratatui::widgets::{List, Paragraph, Widget};

use super::form::{self, FieldRow};
use crate::screens::wizard::Wizard;

#[cfg(test)]
mod tests;

/// Width of the facts' keys.
const KEY_W: usize = 14;

/// What the summary shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Props {
    /// What will be installed, as key and value; an empty key continues the one above.
    pub facts: Vec<(&'static str, String)>,
    /// What must be fixed before installing.
    pub problems: Vec<String>,
    /// The buttons.
    pub rows: Vec<FieldRow>,
    /// The selected button.
    pub cursor: usize,
    /// The selected button is highlighted (not while text is edited).
    pub focused: bool,
}

/// What `w`'s summary shows.
pub fn props(w: &Wizard) -> Props {
    let a = w.answers();
    let mut facts = Vec::new();
    let l = &a.locale;
    facts.push((
        "Locale",
        format!("{}  keymap {}  {}", l.lang, l.keymap, l.timezone),
    ));
    facts.push(("Hostname", a.hostname.clone()));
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
    facts.push(("Disks", disk));
    let mut fs = a.filesystem.name().to_owned();
    if a.filesystem == Filesystem::Bcachefs {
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
    facts.push(("Filesystem", fs));
    facts.push((
        "Boot",
        format!("{}  {}", a.boot.loader.name(), a.boot.kernels.join(" ")),
    ));
    let root = match a.user.root {
        RootLogin::Locked => "root locked",
        RootLogin::Same => "root: same password",
        RootLogin::Separate => "root: own password",
    };
    facts.push(("User", format!("{} (wheel), {root}", a.user.name)));
    let by_cat = libcachyinstall::catalog::group(&w.selection);
    let mut pk: Vec<String> = by_cat
        .iter()
        .map(|(c, items)| format!("{c}: {}", items.join(" ")))
        .collect();
    if !a.packages.extra.is_empty() {
        pk.push(format!("extra: {}", a.packages.extra.join(" ")));
    }
    facts.push((
        "Packages",
        pk.first().cloned().unwrap_or_else(|| "none".into()),
    ));
    for p in pk.iter().skip(1) {
        facts.push(("", p.clone()));
    }
    Props {
        facts,
        problems: w.problems(),
        rows: form::rows(&w.fields()),
        cursor: w.cursor[w.page.index()],
        focused: w.edit.is_none(),
    }
}

/// The facts and the problems as lines `width` wide.
fn lines(p: &Props, width: usize) -> Vec<Line<'static>> {
    let mut v: Vec<Line<'static>> = Vec::new();
    let value_w = width.saturating_sub(KEY_W).max(10);
    for (k, val) in &p.facts {
        for (i, part) in wrap_words(val, value_w).into_iter().enumerate() {
            let key = if i == 0 { k } else { "" };
            v.push(lines::key_value(key, KEY_W, part));
        }
    }
    v.push(Line::from(""));
    if p.problems.is_empty() {
        v.push(Line::styled("Ready to install.", Tone::Good.style()));
    } else {
        v.push(Line::styled(
            format!("{} problem(s) to fix first:", p.problems.len()),
            Tone::Bad.style(),
        ));
        for problem in &p.problems {
            for (i, part) in wrap_words(problem, width.saturating_sub(4).max(10))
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

/// Draws `p` in `area`: the facts on top, the buttons at the bottom.
pub fn render(p: &Props, area: Rect, buf: &mut Buffer) {
    let b = titled("Summary");
    let inner = b.inner(area);
    b.render(area, buf);
    let [top, list] =
        Layout::vertical([Constraint::Min(3), Constraint::Length(p.rows.len() as u16)])
            .areas(inner);
    Paragraph::new(lines(p, top.width as usize)).render(top, buf);
    let selected = p.focused.then_some(p.cursor);
    Widget::render(
        List::new(form::items(&p.rows, selected, list.width as usize)),
        list,
        buf,
    );
}
