//! Where a popup goes.

use ratatui::layout::Rect;

#[cfg(test)]
mod tests;

/// A `w` by `h` rectangle in the middle of `area`, clamped to it.
pub fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width);
    let h = h.min(area.height);
    Rect::new(
        area.x + (area.width - w) / 2,
        area.y + (area.height - h) / 2,
        w,
        h,
    )
}

/// Nearly all of `area`: two columns and a row free on each side.
pub fn overlay(area: Rect) -> Rect {
    centered(
        area,
        area.width.saturating_sub(4),
        area.height.saturating_sub(2),
    )
}
