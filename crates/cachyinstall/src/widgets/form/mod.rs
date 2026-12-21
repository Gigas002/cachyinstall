//! A form page: its introduction, then its fields, the selected one highlighted.

use cachyinstall_tui_ui::atoms::block::titled;
use cachyinstall_tui_ui::molecules::form_row::{Row, form_row};
use cachyinstall_tui_ui::tokens::theme::Tone;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph, StatefulWidget, Widget, Wrap};

use crate::screens::wizard::Wizard;
use crate::screens::wizard::fields::{Field, Kind, Page};

#[cfg(test)]
mod tests;

/// What a field's row is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    /// A heading over the fields after it.
    Heading,
    /// A label and its value; `cycles` when Left and Right change it.
    Value {
        /// Left and Right change it.
        cycles: bool,
    },
    /// A button.
    Button,
}

/// A field as a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldRow {
    /// What it is.
    pub kind: RowKind,
    /// Its label.
    pub label: String,
    /// Its value, as shown.
    pub value: String,
}

/// `fields` as rows.
pub fn rows(fields: &[Field]) -> Vec<FieldRow> {
    fields
        .iter()
        .map(|f| FieldRow {
            kind: match &f.kind {
                Kind::Heading => RowKind::Heading,
                Kind::Button => RowKind::Button,
                Kind::Choice { options, .. } => RowKind::Value {
                    cycles: options.len() > 1,
                },
                _ => RowKind::Value { cycles: false },
            },
            label: f.label.clone(),
            value: f.value.clone(),
        })
        .collect()
}

/// `rows` as list items `width` wide, `selected` highlighted.
pub fn items(rows: &[FieldRow], selected: Option<usize>, width: usize) -> Vec<ListItem<'static>> {
    rows.iter()
        .enumerate()
        .map(|(i, r)| {
            let row = match r.kind {
                RowKind::Heading => Row::Heading(&r.label),
                RowKind::Button => Row::Button(&r.label),
                RowKind::Value { cycles } => Row::Value {
                    label: &r.label,
                    value: &r.value,
                    cycles,
                },
            };
            form_row(&row, selected == Some(i), width)
        })
        .collect()
}

/// What a form page shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Props {
    /// The page's name.
    pub title: &'static str,
    /// What the page is for, above the fields.
    pub intro: Vec<Line<'static>>,
    /// The fields.
    pub rows: Vec<FieldRow>,
    /// The selected row, kept in view.
    pub cursor: usize,
    /// The selected row is highlighted (not while text is edited).
    pub focused: bool,
}

/// What `w`'s current form page shows.
pub fn props(w: &Wizard) -> Props {
    Props {
        title: w.page.name(),
        intro: intro(w),
        rows: rows(&w.fields()),
        cursor: w.cursor[w.page.index()],
        focused: w.edit.is_none(),
    }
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

/// Draws `p` in `area`.
pub fn render(p: &Props, area: Rect, buf: &mut Buffer) {
    let b = titled(p.title);
    let inner = b.inner(area);
    b.render(area, buf);
    let h = if p.intro.is_empty() {
        0
    } else {
        p.intro.len() as u16 + 1
    };
    let [top, list] = Layout::vertical([Constraint::Length(h), Constraint::Min(1)]).areas(inner);
    Paragraph::new(p.intro.clone())
        .wrap(Wrap { trim: false })
        .render(top, buf);
    let selected = p.focused.then_some(p.cursor);
    let mut state = ListState::default().with_selected(Some(p.cursor));
    StatefulWidget::render(
        List::new(items(&p.rows, selected, list.width as usize)),
        list,
        buf,
        &mut state,
    );
}
