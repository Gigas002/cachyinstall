use super::*;

#[test]
fn truncation_marks_the_cut() {
    assert_eq!(truncate("abc", 3), "abc");
    assert_eq!(truncate("abcdef", 4), "abc~");
    assert_eq!(truncate("äöüß", 2), "ä~");
    assert_eq!(truncate("abc", 0), "~");
}

#[test]
fn words_wrap_at_the_width() {
    assert_eq!(wrap_words("one two three", 7), ["one two", "three"]);
    assert_eq!(
        wrap_words("a verylongword b", 4),
        ["a", "verylongword", "b"]
    );
    assert_eq!(wrap_words("a bb ccc dddd", 6), ["a bb", "ccc", "dddd"]);
    assert_eq!(wrap_words("toolongword x", 4), ["toolongword", "x"]);
    assert_eq!(wrap_words("", 5), [""]);
    assert_eq!(wrap_words("   ", 10), [""]);
}
