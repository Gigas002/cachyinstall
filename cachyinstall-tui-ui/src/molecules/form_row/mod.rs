//! A row of a form: a heading, a label and its value, or a button.

use ratatui::style::Style;
use ratatui::text::Line;
use ratatui::widgets::ListItem;

use crate::tokens::theme::{self, Tone};

#[cfg(test)]
mod tests;

/// What a row shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row<'a> {
    /// `-- label --`, bold in the accent; never selected.
    Heading(&'a str),
    /// The label, padded, then the value; `< value >` when it cycles through choices.
    Value {
        /// What it is.
        label: &'a str,
        /// What it is set to.
        value: &'a str,
        /// Left and Right change it.
        cycles: bool,
    },
    /// `[ label ]`.
    Button(&'a str),
}

/// `row` as a list item in a list `width` columns wide, highlighted when `selected`.
pub fn form_row(row: &Row<'_>, selected: bool, width: usize) -> ListItem<'static> {
    let text = match row {
        Row::Heading(label) => {
            return ListItem::new(Line::styled(
                format!("-- {label} --"),
                Tone::Accent.strong(),
            ));
        }
        Row::Button(label) => format!("[ {label} ]"),
        Row::Value {
            label,
            value,
            cycles,
        } => {
            let label_w = 26.min(width / 2);
            let value = if *cycles {
                format!("< {value} >")
            } else {
                (*value).to_owned()
            };
            format!("{label:<label_w$} {value}")
        }
    };
    let style = if selected {
        theme::highlight()
    } else {
        Style::new()
    };
    ListItem::new(text).style(style)
}
