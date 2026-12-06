use ratatui::style::Style;
use ratatui::text::Line;
use ratatui::widgets::ListItem;

use super::{Row, form_row};
use crate::tokens::theme::{self, Tone};

#[test]
fn rows() {
    assert_eq!(
        form_row(&Row::Heading("Disk"), true, 80),
        ListItem::new(Line::styled("-- Disk --", Tone::Accent.strong()))
    );
    assert_eq!(
        form_row(&Row::Button("Install"), true, 80),
        ListItem::new("[ Install ]").style(theme::highlight())
    );
    let value = Row::Value {
        label: "Name",
        value: "x",
        cycles: false,
    };
    assert_eq!(
        form_row(&value, false, 80),
        ListItem::new(format!("{:<26} x", "Name")).style(Style::new())
    );
    // Narrow lists give the label half the width.
    assert_eq!(
        form_row(&value, false, 10),
        ListItem::new("Name  x").style(Style::new())
    );
    let cycles = Row::Value {
        label: "Fs",
        value: "ext4",
        cycles: true,
    };
    assert_eq!(
        form_row(&cycles, false, 8),
        ListItem::new("Fs   < ext4 >").style(Style::new())
    );
}
