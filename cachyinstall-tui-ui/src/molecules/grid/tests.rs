use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::Widget;

use super::{Grid, columns};
use crate::tokens::theme;

#[test]
fn as_many_columns_as_cells_fit() {
    let opts: Vec<String> = ["ab", "abcd"].map(str::to_owned).to_vec();
    assert_eq!(columns(&opts, 30), 4);
    assert_eq!(columns(&opts, 5), 1);
    assert_eq!(columns(&[], 30), 8);
}

fn grid(cells: Vec<&'static str>, selected: usize) -> Grid<'static> {
    Grid {
        title: "G",
        footer: " f ",
        cells,
        columns: 2,
        selected,
    }
}

#[test]
fn cells_in_rows_with_the_selected_one_highlighted() {
    let area = Rect::new(0, 0, 16, 5);
    let mut buf = Buffer::empty(area);
    grid(vec!["a", "b", "c"], 1).render(area, &mut buf);
    let mut want = Buffer::with_lines([
        "                ",
        "  ┌ G ───────┐  ",
        "  │ a    b   │  ",
        "  └ f ───────┘  ",
        "                ",
    ]);
    want.set_style(Rect::new(8, 2, 5, 1), theme::highlight());
    assert_eq!(buf, want);
}

#[test]
fn the_selected_row_stays_in_view_and_nothing_says_so() {
    let area = Rect::new(0, 0, 16, 5);
    let mut buf = Buffer::empty(area);
    grid(vec!["a", "b", "c"], 2).render(area, &mut buf);
    assert_eq!(buf[(4, 2)].symbol(), "c");
    let mut buf = Buffer::empty(area);
    grid(Vec::new(), 0).render(area, &mut buf);
    assert_eq!(buf[(4, 2)].symbol(), "n");
}
