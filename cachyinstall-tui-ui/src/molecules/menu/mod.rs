//! A titled list of names with the current one marked: where the user is.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::{List, ListItem, Widget};

use crate::atoms::block::titled;
use crate::tokens::theme::{self, Tone};

#[cfg(test)]
mod tests;

/// How a menu entry is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entry {
    /// Where the user is: `>` and the highlight.
    Current,
    /// Somewhere to go.
    Plain,
    /// Not open yet: dim.
    Closed,
}

/// The menu: a title and its entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Menu<'a> {
    /// In the top border.
    pub title: &'a str,
    /// Each name and how it is drawn.
    pub entries: Vec<(&'a str, Entry)>,
}

impl Widget for Menu<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let items: Vec<ListItem> = self
            .entries
            .iter()
            .map(|(name, e)| {
                let (marker, style) = match e {
                    Entry::Current => (">", theme::highlight()),
                    Entry::Plain => (" ", Tone::Plain.style()),
                    Entry::Closed => (" ", Tone::Dim.style()),
                };
                ListItem::new(format!("{marker} {name}")).style(style)
            })
            .collect();
        Widget::render(List::new(items).block(titled(self.title)), area, buf);
    }
}
