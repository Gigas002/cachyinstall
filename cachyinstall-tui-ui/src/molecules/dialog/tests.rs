use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::Line;
use ratatui::widgets::Widget;

use super::Dialog;

#[test]
fn centred_over_what_is_there() {
    let area = Rect::new(0, 0, 14, 5);
    let mut buf = Buffer::with_lines(["##############"; 5]);
    Dialog {
        title: "Q",
        width: 10,
        height: 3,
        lines: vec![Line::from("sure?")],
    }
    .render(area, &mut buf);
    assert_eq!(
        buf,
        Buffer::with_lines([
            "##############",
            "##┌ Q ─────┐##",
            "##│sure?   │##",
            "##└────────┘##",
            "##############",
        ])
    );
}
