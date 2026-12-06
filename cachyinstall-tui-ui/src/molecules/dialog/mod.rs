//! A dialog: a bordered box of lines in the middle of the screen, over what's there.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::Line;
use ratatui::widgets::{Clear, Paragraph, Widget};

use crate::atoms::block::titled;
use crate::atoms::popup::centered;

#[cfg(test)]
mod tests;

/// What a dialog shows, and how big it wants to be.
#[derive(Debug, Clone, PartialEq)]
pub struct Dialog<'a> {
    /// In the top border.
    pub title: &'a str,
    /// The width wanted, borders included; clamped to the screen.
    pub width: u16,
    /// The height wanted, borders included; clamped to the screen.
    pub height: u16,
    /// The content, cut at the border.
    pub lines: Vec<Line<'a>>,
}

/// Drawn on the whole screen: `area` is the screen, the dialog takes its middle.
impl Widget for Dialog<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let r = centered(area, self.width, self.height);
        Clear.render(r, buf);
        Paragraph::new(self.lines)
            .block(titled(self.title))
            .render(r, buf);
    }
}
