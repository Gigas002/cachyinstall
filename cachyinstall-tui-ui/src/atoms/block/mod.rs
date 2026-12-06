//! The frame of every pane and popup.

use ratatui::widgets::{Block, Borders};

#[cfg(test)]
mod tests;

/// A block with every border and ` title ` in the top one.
pub fn titled(title: &str) -> Block<'static> {
    Block::new()
        .borders(Borders::ALL)
        .title(format!(" {title} "))
}
