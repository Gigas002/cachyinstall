//! The two bottom lines: the text being typed, a status, or the field's help; then the
//! keys of the moment.

use cachyinstall_tui_ui::atoms::lines;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::Line;
use ratatui::widgets::{Paragraph, Widget};

use crate::screens::wizard::fields::Page;
use crate::screens::wizard::{EditTarget, Wizard};

#[cfg(test)]
mod tests;

/// What the bottom lines show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Props {
    /// The first line.
    pub first: Line<'static>,
    /// The keys.
    pub keys: &'static str,
}

/// What `w`'s bottom lines show.
pub fn props(w: &Wizard) -> Props {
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
    Props { first, keys }
}

/// Draws `p` in `area`, two lines high.
pub fn render(p: &Props, area: Rect, buf: &mut Buffer) {
    let [l1, l2] = Layout::vertical([Constraint::Length(1), Constraint::Length(1)]).areas(area);
    Paragraph::new(p.first.clone()).render(l1, buf);
    Paragraph::new(lines::key_bar(p.keys)).render(l2, buf);
}
