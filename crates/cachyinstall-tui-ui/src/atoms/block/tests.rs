use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::Widget;

use super::titled;

#[test]
fn the_title_is_padded_in_the_top_border() {
    let area = Rect::new(0, 0, 12, 3);
    let mut buf = Buffer::empty(area);
    titled("Log").render(area, &mut buf);
    assert_eq!(
        buf,
        Buffer::with_lines(["┌ Log ─────┐", "│          │", "└──────────┘"])
    );
}
