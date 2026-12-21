use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::{ListItem, Widget};

use super::ListPopup;
use crate::tokens::theme;

fn popup(selected: usize, highlight: bool) -> ListPopup<'static> {
    ListPopup {
        title: "L",
        footer: Some(" k "),
        size: Some((8, 4)),
        items: ["a", "b", "c"].map(ListItem::new).to_vec(),
        selected,
        highlight,
    }
}

#[test]
fn the_selected_row_stays_in_view() {
    let area = Rect::new(0, 0, 8, 4);
    let mut buf = Buffer::empty(area);
    popup(2, false).render(area, &mut buf);
    assert_eq!(
        buf,
        Buffer::with_lines(["┌ L ───┐", "│b     │", "│c     │", "└ k ───┘"])
    );
}

#[test]
fn it_can_highlight_the_selected_row() {
    let area = Rect::new(0, 0, 8, 4);
    let mut buf = Buffer::empty(area);
    popup(0, true).render(area, &mut buf);
    let hl = theme::highlight();
    assert_eq!((Some(buf[(1, 1)].fg), Some(buf[(1, 1)].bg)), (hl.fg, hl.bg));
    assert_eq!(buf[(1, 2)].bg, ratatui::style::Color::Reset);
}
