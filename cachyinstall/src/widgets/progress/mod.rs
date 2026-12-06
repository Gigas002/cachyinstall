//! The progress page: the plan's steps and the tail of the install log.

use cachyinstall_tui_ui::atoms::block::titled;
use cachyinstall_tui_ui::atoms::marker::{self, Progress};
use cachyinstall_tui_ui::atoms::text::truncate;
use cachyinstall_tui_ui::tokens::theme::Tone;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::Line;
use ratatui::widgets::{List, ListItem, Paragraph, Widget};

use crate::screens::wizard::{Install, StepState};

#[cfg(test)]
mod tests;

/// What the progress page shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Props<'a> {
    /// Each step's title and where it is.
    pub steps: Vec<(&'a str, Progress)>,
    /// The whole log kept; the lines that fit are drawn.
    pub log: &'a [String],
    /// Lines scrolled up from the bottom.
    pub scroll: usize,
}

/// What the install `i` shows.
pub fn props(i: &Install) -> Props<'_> {
    Props {
        steps: i
            .steps
            .iter()
            .map(|(t, s)| {
                let p = match s {
                    StepState::Waiting => Progress::Waiting,
                    StepState::Running => Progress::Running,
                    StepState::Done => Progress::Done,
                    StepState::Failed => Progress::Failed,
                };
                (t.as_str(), p)
            })
            .collect(),
        log: &i.log,
        scroll: i.scroll,
    }
}

/// A log line's style, by what it starts with: a step, a warning, an error, an action, or
/// output.
fn log_style(l: &str) -> Style {
    if l.starts_with("==>") {
        Tone::Accent.strong()
    } else if l.starts_with("warning:") {
        Tone::Warning.style()
    } else if l.starts_with("error:") {
        Tone::Bad.style()
    } else if l.starts_with("  ->") {
        Style::new()
    } else {
        Tone::Dim.style()
    }
}

/// Draws `p` in `area`: the steps on the left, the log's tail on the right.
pub fn render(p: &Props<'_>, area: Rect, buf: &mut Buffer) {
    let [left, right] =
        Layout::horizontal([Constraint::Length(42), Constraint::Min(20)]).areas(area);
    let steps: Vec<ListItem> = p
        .steps
        .iter()
        .map(|(t, s)| {
            let (m, st) = marker::progress(*s);
            ListItem::new(format!("{m} {}", truncate(t, 36))).style(st)
        })
        .collect();
    Widget::render(List::new(steps).block(titled("Progress")), left, buf);
    let b = titled(if p.scroll > 0 {
        "Log (scrolled; Down to follow)"
    } else {
        "Log"
    });
    let inner = b.inner(right);
    let h = inner.height as usize;
    let end = p.log.len().saturating_sub(p.scroll);
    let start = end.saturating_sub(h);
    let lines: Vec<Line> = p.log[start..end]
        .iter()
        .map(|l| Line::styled(l.clone(), log_style(l)))
        .collect();
    b.render(right, buf);
    Paragraph::new(lines).render(inner, buf);
}
