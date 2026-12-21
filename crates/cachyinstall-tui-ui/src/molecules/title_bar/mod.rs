//! The top line: the program's name, what it is, and a mode the user must not miss.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Widget};

use crate::tokens::theme;

#[cfg(test)]
mod tests;

/// What the title bar shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitleBar<'a> {
    /// The program's name, on the accent.
    pub name: &'a str,
    /// After the name.
    pub tagline: &'a str,
    /// A mode, as a badge after the tagline.
    pub badge: Option<&'a str>,
}

impl Widget for TitleBar<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let badge = match self.badge {
            Some(b) => Span::styled(format!(" {b} "), theme::badge()),
            None => Span::raw(""),
        };
        Paragraph::new(Line::from(vec![
            Span::styled(format!(" {} ", self.name), theme::title()),
            Span::raw(format!(" {}  ", self.tagline)),
            badge,
        ]))
        .render(area, buf);
    }
}
