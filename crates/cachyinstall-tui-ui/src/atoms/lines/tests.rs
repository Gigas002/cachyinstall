use ratatui::style::Style;
use ratatui::text::{Line, Span};

use super::*;
use crate::tokens::theme::{self, Tone};

#[test]
fn messages_are_indented_and_toned() {
    assert_eq!(
        hint("Tab next"),
        Line::styled(" Tab next", Tone::Dim.style())
    );
    assert_eq!(
        status("saved", false),
        Line::styled(" saved", Tone::Good.style())
    );
    assert_eq!(
        status("failed", true),
        Line::styled(" failed", Tone::Bad.style())
    );
    assert_eq!(key_bar("q quit"), Line::styled(" q quit", theme::key_bar()));
}

#[test]
fn a_prompt_shows_the_cursor() {
    assert_eq!(
        prompt("edit", "abc"),
        Line::from(vec![
            Span::styled(" edit: ", theme::highlight()),
            Span::raw(" abc_"),
        ])
    );
}

#[test]
fn a_key_is_padded() {
    let l = key_value("Disks", 8, "sda".into());
    assert_eq!(l.spans[0], Span::styled("Disks   ", Tone::Accent.style()));
    assert_eq!(l.spans[1], Span::styled("sda", Style::new()));
}
