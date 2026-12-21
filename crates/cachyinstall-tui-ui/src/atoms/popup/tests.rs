use ratatui::layout::Rect;

use super::*;

#[test]
fn centred_and_clamped() {
    let screen = Rect::new(0, 0, 80, 24);
    assert_eq!(centered(screen, 44, 5), Rect::new(18, 9, 44, 5));
    assert_eq!(centered(screen, 100, 30), screen);
    assert_eq!(
        centered(Rect::new(10, 5, 20, 10), 10, 4),
        Rect::new(15, 8, 10, 4)
    );
}

#[test]
fn an_overlay_leaves_a_margin() {
    assert_eq!(overlay(Rect::new(0, 0, 80, 24)), Rect::new(2, 1, 76, 22));
    assert_eq!(overlay(Rect::new(0, 0, 3, 1)), Rect::new(1, 0, 0, 0));
}
