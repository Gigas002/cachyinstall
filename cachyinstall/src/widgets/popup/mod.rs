//! The popup over the page: a question, a text, search results, or a list to pick from.

use cachyinstall_tui_ui::atoms::marker;
use cachyinstall_tui_ui::atoms::popup::overlay;
use cachyinstall_tui_ui::atoms::text::truncate;
use cachyinstall_tui_ui::molecules::dialog::Dialog;
use cachyinstall_tui_ui::molecules::grid::{self, Grid};
use cachyinstall_tui_ui::molecules::list_popup::ListPopup;
use cachyinstall_tui_ui::molecules::text_view::TextView;
use cachyinstall_tui_ui::tokens::theme::{self, Tone};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{ListItem, Widget};

use crate::screens::wizard::{EditTarget, Popup, Wizard};

#[cfg(test)]
mod tests;

/// A search result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found<'a> {
    /// Picked to install.
    pub picked: bool,
    /// The package.
    pub name: &'a str,
    /// Its version.
    pub version: &'a str,
    /// From the AUR.
    pub aur: bool,
    /// What it is.
    pub description: &'a str,
}

/// What the popup shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Props<'a> {
    /// "Quit?", saying where to.
    Quit {
        /// The question.
        text: &'static str,
    },
    /// "This item makes paru a local repository; fine?"
    Private {
        /// The repository's name.
        name: &'a str,
        /// Where its PKGBUILDs will be.
        path: &'a str,
    },
    /// "These need multilib; turn it on?"
    Multilib {
        /// What needs it.
        needs: &'a [String],
    },
    /// "Type yes to erase ..."
    Confirm {
        /// What will be destroyed.
        warnings: &'a [String],
        /// What was typed so far.
        typed: &'a str,
    },
    /// Scrollable text.
    Text {
        /// Its title.
        title: &'a str,
        /// Every line.
        lines: &'a [String],
        /// Lines scrolled past.
        scroll: usize,
    },
    /// Search results to pick from.
    Search {
        /// What was searched.
        query: &'a str,
        /// What was found.
        found: Vec<Found<'a>>,
        /// The highlighted result.
        index: usize,
    },
    /// A list to pick from.
    Picker {
        /// Its title, with the filter.
        title: String,
        /// The rows that match the filter, with their marks.
        rows: Vec<String>,
        /// The highlighted row.
        index: usize,
    },
    /// A long list in columns.
    Grid {
        /// Its title, with the filter.
        title: String,
        /// Every option: the columns fit the longest.
        options: &'a [String],
        /// The options that match the filter.
        visible: Vec<usize>,
        /// The highlighted cell.
        index: usize,
    },
}

/// What `w`'s popup shows, if one is open.
pub fn props(w: &Wizard) -> Option<Props<'_>> {
    Some(match w.popup.as_ref()? {
        Popup::ConfirmQuit => Props::Quit {
            text: if w.install.as_ref().is_some_and(|i| i.result == Some(Ok(()))) {
                "Quit to the shell? (y/n)"
            } else {
                "Quit without installing? (y/n)"
            },
        },
        Popup::ConfirmPrivate { name, path, .. } => Props::Private { name, path },
        Popup::ConfirmMultilib { needs, .. } => Props::Multilib { needs },
        Popup::ConfirmInstall { warnings, .. } => Props::Confirm {
            warnings,
            // What was typed, in the popup itself: the bottom line is easy to miss.
            typed: w
                .edit
                .as_ref()
                .filter(|e| e.target == EditTarget::Confirm)
                .map_or("", |e| e.buffer.as_str()),
        },
        Popup::Text {
            title,
            lines,
            scroll,
        } => Props::Text {
            title,
            lines,
            scroll: *scroll,
        },
        Popup::Search {
            query,
            results,
            picked,
            index,
        } => Props::Search {
            query,
            found: results
                .iter()
                .zip(picked)
                .map(|(x, on)| Found {
                    picked: *on,
                    name: &x.name,
                    version: &x.version,
                    aur: x.aur,
                    description: &x.description,
                })
                .collect(),
            index: *index,
        },
        Popup::Picker(pk) if pk.grid => {
            let visible = pk.visible();
            let title = if pk.filter.is_empty() {
                format!("{} (type to filter; arrows move)", pk.title)
            } else {
                format!(
                    "{}  filter: {}_  ({} of {})",
                    pk.title,
                    pk.filter,
                    visible.len(),
                    pk.options.len()
                )
            };
            Props::Grid {
                title,
                options: &pk.options,
                visible,
                index: pk.index,
            }
        }
        Popup::Picker(pk) => {
            let title = if pk.filter.is_empty() {
                format!("{} (type to filter)", pk.title)
            } else {
                format!("{} [{}]", pk.title, pk.filter)
            };
            let rows = pk
                .visible()
                .iter()
                .map(|&o| {
                    let mark = match &pk.picked {
                        Some(picked) => format!("{} ", marker::check(picked[o])),
                        None => String::new(),
                    };
                    format!("{mark}{}", pk.options[o])
                })
                .collect();
            Props::Picker {
                title,
                rows,
                index: pk.index,
            }
        }
    })
}

/// Draws `p` over the whole screen, `area`.
pub fn render(p: &Props<'_>, area: Rect, buf: &mut Buffer) {
    match p {
        Props::Quit { text } => Dialog {
            title: "Quit",
            width: 44,
            height: 5,
            lines: vec![Line::from(*text)],
        }
        .render(area, buf),
        Props::Private { name, path } => Dialog {
            title: "private PKGBUILDs",
            width: 76,
            height: 10,
            lines: vec![
                Line::from(" This is one of the private PKGBUILDs. Picking it clones their"),
                Line::from(" repository into the new home and, with paru, adds a local"),
                Line::from(format!(
                    " [{name}] repository to paru.conf so paru updates them:"
                )),
                Line::styled(format!("   {path}"), Tone::Accent.style()),
                Line::from(" (the folder is set on the User page)"),
                Line::from(""),
                Line::from(" Go ahead? (y/n)"),
            ],
        }
        .render(area, buf),
        Props::Multilib { needs } => {
            let mut lines = vec![
                Line::from(" You're going to install packages that need the multilib"),
                Line::from(" repository (32-bit libraries), which is off:"),
            ];
            lines.extend(
                needs
                    .iter()
                    .map(|n| Line::styled(format!("   {n}"), Tone::Warning.strong())),
            );
            lines.push(Line::from(""));
            lines.push(Line::from(" Turn multilib on and pick them? (y/n)"));
            Dialog {
                title: "multilib",
                width: 72,
                height: needs.len() as u16 + 8,
                lines,
            }
            .render(area, buf);
        }
        Props::Confirm { warnings, typed } => {
            let mut lines: Vec<Line> = warnings
                .iter()
                .map(|x| Line::styled(format!(" {x}"), Tone::Bad.strong()))
                .collect();
            lines.push(Line::from(""));
            lines.push(Line::from(" Type yes and Enter to install; Esc cancels."));
            lines.push(Line::from(vec![
                Span::raw(" > "),
                Span::styled(format!("{typed}_"), Tone::Accent.strong()),
            ]));
            Dialog {
                title: "Confirm",
                width: 64,
                height: warnings.len() as u16 + 7,
                lines,
            }
            .render(area, buf);
        }
        Props::Text {
            title,
            lines,
            scroll,
        } => TextView {
            title,
            footer: " Up/Down/PgUp/PgDn/g/G scroll, any other key closes ",
            lines: lines.iter().map(|l| Line::from(l.as_str())).collect(),
            scroll: *scroll,
        }
        .render(area, buf),
        Props::Search {
            query,
            found,
            index,
        } => {
            let width = usize::from(overlay(area).width.saturating_sub(4));
            let items: Vec<ListItem> = found
                .iter()
                .map(|x| {
                    let src = if x.aur { " AUR" } else { "" };
                    let head = format!("{} {} {}", marker::check(x.picked), x.name, x.version);
                    let room = width.saturating_sub(head.chars().count() + src.len() + 3);
                    ListItem::new(Line::from(vec![
                        Span::raw(head),
                        Span::styled(src, Tone::Warning.style()),
                        Span::styled(
                            format!("  {}", truncate(x.description, room)),
                            Tone::Dim.style(),
                        ),
                    ]))
                })
                .collect();
            let title = format!("Search \"{query}\": {} found", found.len());
            ListPopup {
                title: &title,
                footer: Some(" Space pick, Enter done, Esc cancel; AUR ones need an AUR helper "),
                size: None,
                items,
                selected: *index,
                highlight: true,
            }
            .render(area, buf);
        }
        Props::Picker { title, rows, index } => {
            // At least 6 rows, but never more than the screen leaves (`clamp` panics when
            // that is under 6).
            let h = (rows.len() as u16 + 3)
                .max(6)
                .min(area.height.saturating_sub(4));
            let items: Vec<ListItem> = rows
                .iter()
                .enumerate()
                .map(|(row, text)| {
                    let st = if row == *index {
                        theme::highlight()
                    } else {
                        Style::new()
                    };
                    ListItem::new(text.clone()).style(st)
                })
                .collect();
            ListPopup {
                title,
                footer: None,
                size: Some((70, h)),
                items,
                selected: *index,
                highlight: false,
            }
            .render(area, buf);
        }
        Props::Grid {
            title,
            options,
            visible,
            index,
        } => Grid {
            title,
            footer: " Enter picks  Esc cancels  Backspace edits the filter ",
            cells: visible.iter().map(|&o| options[o].as_str()).collect(),
            columns: grid::columns(options, area.width),
            selected: *index,
        }
        .render(area, buf),
    }
}
