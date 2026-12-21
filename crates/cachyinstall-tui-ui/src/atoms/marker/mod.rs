//! ASCII markers: picks and the state of a step.

use ratatui::style::Style;

use crate::tokens::theme::Tone;

#[cfg(test)]
mod tests;

/// `[x]` or `[ ]`: picked among many.
pub fn check(on: bool) -> &'static str {
    if on { "[x]" } else { "[ ]" }
}

/// `(*)` or `( )`: the one picked.
pub fn radio(on: bool) -> &'static str {
    if on { "(*)" } else { "( )" }
}

/// Where a step of a long task is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    /// Not started.
    Waiting,
    /// Running.
    Running,
    /// Done.
    Done,
    /// Where it failed.
    Failed,
}

/// The step's marker and the style of its row: `[ ]` dim, `[>]` bold accent, `[x]` good,
/// `[!]` bold bad.
pub fn progress(p: Progress) -> (&'static str, Style) {
    match p {
        Progress::Waiting => ("[ ]", Tone::Dim.style()),
        Progress::Running => ("[>]", Tone::Accent.strong()),
        Progress::Done => ("[x]", Tone::Good.style()),
        Progress::Failed => ("[!]", Tone::Bad.strong()),
    }
}
