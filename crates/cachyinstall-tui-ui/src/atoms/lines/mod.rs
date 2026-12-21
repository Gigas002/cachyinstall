//! One-line messages: a hint, a status, a prompt, the keys.

use ratatui::text::{Line, Span};

use crate::tokens::theme::{self, Tone};

#[cfg(test)]
mod tests;

/// A dim hint, one column in.
pub fn hint(text: &str) -> Line<'static> {
    Line::styled(format!(" {text}"), Tone::Dim.style())
}

/// A status message, one column in: bad when `error`, good otherwise.
pub fn status(message: &str, error: bool) -> Line<'static> {
    let tone = if error { Tone::Bad } else { Tone::Good };
    Line::styled(format!(" {message}"), tone.style())
}

/// Text being typed: ` what: ` on the accent, then the text and a `_` cursor.
pub fn prompt(what: &str, shown: &str) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!(" {what}: "), theme::highlight()),
        Span::raw(format!(" {shown}_")),
    ])
}

/// The keys of the moment, one column in, black on grey.
pub fn key_bar(keys: &str) -> Line<'static> {
    Line::styled(format!(" {keys}"), theme::key_bar())
}

/// `key` padded to `width` in the accent, then `value`: a row of a summary.
pub fn key_value(key: &str, width: usize, value: String) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("{key:<width$}"), Tone::Accent.style()),
        Span::raw(value),
    ])
}
