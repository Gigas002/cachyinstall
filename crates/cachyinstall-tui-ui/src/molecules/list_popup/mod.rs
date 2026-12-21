//! A list to choose from, over the screen, scrolled to keep the selected row in view.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::{Clear, List, ListItem, ListState, StatefulWidget, Widget};

use crate::atoms::block::titled;
use crate::atoms::popup::{centered, overlay};
use crate::tokens::theme;

#[cfg(test)]
mod tests;

/// What a list popup shows.
#[derive(Debug, Clone, PartialEq)]
pub struct ListPopup<'a> {
    /// In the top border.
    pub title: &'a str,
    /// In the bottom border, as it is.
    pub footer: Option<&'a str>,
    /// Width and height wanted, borders included; `None`: nearly the whole screen.
    pub size: Option<(u16, u16)>,
    /// The rows, styled by the caller.
    pub items: Vec<ListItem<'a>>,
    /// The selected row, kept in view.
    pub selected: usize,
    /// The list highlights the selected row itself.
    pub highlight: bool,
}

/// Drawn on the whole screen: `area` is the screen.
impl Widget for ListPopup<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let r = match self.size {
            Some((w, h)) => centered(area, w, h),
            None => overlay(area),
        };
        Clear.render(r, buf);
        let mut block = titled(self.title);
        if let Some(footer) = self.footer {
            block = block.title_bottom(footer);
        }
        let mut list = List::new(self.items).block(block);
        if self.highlight {
            list = list.highlight_style(theme::highlight());
        }
        let mut state = ListState::default().with_selected(Some(self.selected));
        StatefulWidget::render(list, r, buf, &mut state);
    }
}
