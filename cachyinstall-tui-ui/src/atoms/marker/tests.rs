use super::*;
use crate::tokens::theme::Tone;

#[test]
fn picks() {
    assert_eq!(check(true), "[x]");
    assert_eq!(check(false), "[ ]");
    assert_eq!(radio(true), "(*)");
    assert_eq!(radio(false), "( )");
}

#[test]
fn steps() {
    assert_eq!(progress(Progress::Waiting), ("[ ]", Tone::Dim.style()));
    assert_eq!(progress(Progress::Running), ("[>]", Tone::Accent.strong()));
    assert_eq!(progress(Progress::Done), ("[x]", Tone::Good.style()));
    assert_eq!(progress(Progress::Failed), ("[!]", Tone::Bad.strong()));
}
