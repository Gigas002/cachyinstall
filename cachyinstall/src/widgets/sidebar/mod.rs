//! The pages down the left side, the current one marked.

use cachyinstall_tui_ui::molecules::menu::{Entry, Menu};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::Widget;

use crate::screens::wizard::Wizard;
use crate::screens::wizard::fields::Page;

#[cfg(test)]
mod tests;

/// What the sidebar shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Props {
    /// Every page's name and how it is drawn.
    pub entries: Vec<(&'static str, Entry)>,
}

/// What `w`'s sidebar shows: the progress page is closed until the install starts.
pub fn props(w: &Wizard) -> Props {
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
    Props { entries }
}

/// Draws `p` in `area`.
pub fn render(p: &Props, area: Rect, buf: &mut Buffer) {
    Menu {
        title: "Steps",
        entries: p.entries.clone(),
    }
    .render(area, buf);
}
