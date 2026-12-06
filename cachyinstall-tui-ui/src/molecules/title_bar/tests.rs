use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::Widget;

use super::TitleBar;
use crate::tokens::theme;

#[test]
fn name_tagline_and_badge() {
    let area = Rect::new(0, 0, 24, 1);
    let mut buf = Buffer::empty(area);
    TitleBar {
        name: "app",
        tagline: "does it",
        badge: Some("DEMO"),
    }
    .render(area, &mut buf);
    let mut want = Buffer::with_lines([" app  does it   DEMO    "]);
    want.set_style(Rect::new(0, 0, 5, 1), theme::title());
    want.set_style(Rect::new(15, 0, 6, 1), theme::badge());
    assert_eq!(buf, want);
}
