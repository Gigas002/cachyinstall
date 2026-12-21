use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::Widget;

use super::{Entry, Menu};
use crate::tokens::theme::{self, Tone};

#[test]
fn the_current_entry_is_marked_and_closed_ones_dim() {
    let area = Rect::new(0, 0, 10, 5);
    let mut buf = Buffer::empty(area);
    Menu {
        title: "Go",
        entries: vec![
            ("a", Entry::Plain),
            ("b", Entry::Current),
            ("c", Entry::Closed),
        ],
    }
    .render(area, &mut buf);
    let mut want = Buffer::with_lines([
        "┌ Go ────┐",
        "│  a     │",
        "│> b     │",
        "│  c     │",
        "└────────┘",
    ]);
    want.set_style(Rect::new(1, 2, 8, 1), theme::highlight());
    want.set_style(Rect::new(1, 3, 8, 1), Tone::Dim.style());
    assert_eq!(buf, want);
}
