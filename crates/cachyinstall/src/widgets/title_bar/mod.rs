//! The top line: the program, and the mode when nothing will really be installed.

use cachyinstall_tui_ui::molecules::title_bar::TitleBar;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::Widget;

use crate::screens::wizard::Wizard;

#[cfg(test)]
mod tests;

/// What the title bar shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Props {
    /// The demo or the dry run, which change nothing.
    pub badge: Option<&'static str>,
}

/// What `w`'s title bar shows.
pub fn props(w: &Wizard) -> Props {
    let badge = if w.session.demo {
        Some("DEMO: fake disks, nothing runs")
    } else if w.session.dry_run {
        Some("DRY RUN: the plan is printed, nothing runs")
    } else {
        None
    };
    Props { badge }
}

/// Draws `p` in `area`.
pub fn render(p: &Props, area: Rect, buf: &mut Buffer) {
    TitleBar {
        name: "cachyinstall",
        tagline: "minimal CachyOS",
        badge: p.badge,
    }
    .render(area, buf);
}
