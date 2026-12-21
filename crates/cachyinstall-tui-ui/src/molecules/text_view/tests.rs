use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::Line;
use ratatui::widgets::Widget;

use super::TextView;

#[test]
fn scrolled_lines_are_skipped() {
    let area = Rect::new(0, 0, 16, 6);
    let mut buf = Buffer::empty(area);
    TextView {
        title: "T",
        footer: " keys ",
        lines: ["one", "two", "three"].map(Line::from).to_vec(),
        scroll: 1,
    }
    .render(area, &mut buf);
    assert_eq!(
        buf,
        Buffer::with_lines([
            "                ",
            "  ┌ T ───────┐  ",
            "  │two       │  ",
            "  │three     │  ",
            "  └ keys ────┘  ",
            "                ",
        ])
    );
}
