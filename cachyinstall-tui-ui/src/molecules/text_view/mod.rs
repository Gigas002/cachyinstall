//! Scrollable text over nearly the whole screen: help, a plan, what a lookup found.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::Line;
use ratatui::widgets::{Clear, Paragraph, Widget};

use crate::atoms::block::titled;
use crate::atoms::popup::overlay;

#[cfg(test)]
mod tests;

/// What a text view shows.
#[derive(Debug, Clone, PartialEq)]
pub struct TextView<'a> {
    /// In the top border.
    pub title: &'a str,
    /// In the bottom border, as it is: the keys that scroll it.
    pub footer: &'a str,
    /// Every line.
    pub lines: Vec<Line<'a>>,
    /// Lines scrolled past.
    pub scroll: usize,
}

/// Drawn on the whole screen: `area` is the screen.
impl Widget for TextView<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let r = overlay(area);
        Clear.render(r, buf);
        let lines: Vec<Line> = self.lines.into_iter().skip(self.scroll).collect();
        Paragraph::new(lines)
            .block(titled(self.title).title_bottom(self.footer))
            .render(r, buf);
    }
}
