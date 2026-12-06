use ratatui::style::{Color, Modifier, Style};

use super::*;

#[test]
fn tones_colour_the_foreground_only() {
    assert_eq!(Tone::Plain.style(), Style::new());
    assert_eq!(Tone::Accent.style(), Style::new().fg(Color::Cyan));
    assert_eq!(Tone::Warning.style(), Style::new().fg(Color::Yellow));
    assert_eq!(Tone::Bad.style(), Style::new().fg(Color::Red));
    assert_eq!(Tone::Good.style(), Style::new().fg(Color::Green));
    assert_eq!(Tone::Dim.style(), Style::new().fg(Color::DarkGray));
}

#[test]
fn strong_adds_bold() {
    assert_eq!(
        Tone::Bad.strong(),
        Style::new().fg(Color::Red).add_modifier(Modifier::BOLD)
    );
}

#[test]
fn the_bars_are_black_on_a_colour() {
    assert_eq!(highlight(), Style::new().fg(Color::Black).bg(Color::Cyan));
    assert_eq!(title(), highlight().add_modifier(Modifier::BOLD));
    assert_eq!(badge(), Style::new().fg(Color::Black).bg(Color::Yellow));
    assert_eq!(key_bar(), Style::new().fg(Color::Black).bg(Color::Gray));
}
