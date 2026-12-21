//! A long list in columns over nearly the whole screen: languages, keymaps, timezones.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph, Widget};

use crate::atoms::block::titled;
use crate::atoms::popup::overlay;
use crate::atoms::text::truncate;
use crate::tokens::theme;

#[cfg(test)]
mod tests;

/// Columns of a grid of `options` on a screen `width` wide: as many cells of the longest
/// option as fit.
pub fn columns(options: &[String], width: u16) -> usize {
    let cell = options.iter().map(|o| o.chars().count()).max().unwrap_or(1) + 2;
    let inner = usize::from(width.saturating_sub(6));
    (inner / cell.max(1)).max(1)
}

/// What a grid shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Grid<'a> {
    /// In the top border.
    pub title: &'a str,
    /// In the bottom border, as it is.
    pub footer: &'a str,
    /// The cells, row by row.
    pub cells: Vec<&'a str>,
    /// Cells per row ([`columns`]).
    pub columns: usize,
    /// The highlighted cell, kept in view.
    pub selected: usize,
}

/// Drawn on the whole screen: `area` is the screen.
impl Widget for Grid<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let r = overlay(area);
        Clear.render(r, buf);
        let cols = self.columns.max(1);
        let cell = usize::from(r.width.saturating_sub(2)) / cols;
        let b = titled(self.title).title_bottom(self.footer);
        let inner = b.inner(r);
        b.render(r, buf);
        let height = usize::from(inner.height).max(1);
        let first = (self.selected / cols).saturating_sub(height - 1);
        let lines: Vec<Line> = self
            .cells
            .chunks(cols)
            .enumerate()
            .skip(first)
            .take(height)
            .map(|(row, chunk)| {
                Line::from(
                    chunk
                        .iter()
                        .enumerate()
                        .map(|(c, o)| {
                            let text = format!(
                                " {:<w$}",
                                truncate(o, cell.saturating_sub(2)),
                                w = cell.saturating_sub(1)
                            );
                            if row * cols + c == self.selected {
                                Span::styled(text, theme::highlight())
                            } else {
                                Span::raw(text)
                            }
                        })
                        .collect::<Vec<_>>(),
                )
            })
            .collect();
        if lines.is_empty() {
            Paragraph::new(" nothing matches").render(inner, buf);
        } else {
            Paragraph::new(lines).render(inner, buf);
        }
    }
}
