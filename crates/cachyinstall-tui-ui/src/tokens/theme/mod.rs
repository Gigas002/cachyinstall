//! The colours and styles every view uses: 16-colour only.

use ratatui::style::{Color, Modifier, Style};

#[cfg(test)]
mod tests;

/// What can be changed or matters now: headings, values, the highlight.
pub const ACCENT: Color = Color::Cyan;
/// What may be wrong: warnings, tags.
pub const WARNING: Color = Color::Yellow;
/// What is wrong: errors, problems, what will be destroyed.
pub const BAD: Color = Color::Red;
/// What went right.
pub const GOOD: Color = Color::Green;
/// Secondary text: hints, what doesn't apply.
pub const DIM: Color = Color::DarkGray;

/// What a piece of text reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tone {
    /// Nothing special.
    #[default]
    Plain,
    /// [`ACCENT`].
    Accent,
    /// [`WARNING`].
    Warning,
    /// [`BAD`].
    Bad,
    /// [`GOOD`].
    Good,
    /// [`DIM`].
    Dim,
}

impl Tone {
    /// Its style: plain, or the tone's colour.
    pub fn style(self) -> Style {
        let fg = match self {
            Self::Plain => return Style::new(),
            Self::Accent => ACCENT,
            Self::Warning => WARNING,
            Self::Bad => BAD,
            Self::Good => GOOD,
            Self::Dim => DIM,
        };
        Style::new().fg(fg)
    }

    /// Its style, bold.
    pub fn strong(self) -> Style {
        self.style().add_modifier(Modifier::BOLD)
    }
}

/// The selected row: black on the accent.
pub fn highlight() -> Style {
    Style::new().fg(Color::Black).bg(ACCENT)
}

/// The program's name in the title bar: bold black on the accent.
pub fn title() -> Style {
    highlight().add_modifier(Modifier::BOLD)
}

/// A mode the user must not miss (demo, dry run): black on the warning colour.
pub fn badge() -> Style {
    Style::new().fg(Color::Black).bg(WARNING)
}

/// The keys line at the bottom: black on grey.
pub fn key_bar() -> Style {
    Style::new().fg(Color::Black).bg(Color::Gray)
}
