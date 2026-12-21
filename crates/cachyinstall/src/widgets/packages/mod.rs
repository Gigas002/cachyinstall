//! The packages page: the categories, the items of the highlighted one (or of a search),
//! and the details of the highlighted item.

use cachyinstall_core::catalog::{Choice, ItemRef};
use cachyinstall_tui_ui::atoms::block::titled;
use cachyinstall_tui_ui::atoms::marker;
use cachyinstall_tui_ui::atoms::text::truncate;
use cachyinstall_tui_ui::tokens::theme::{self, Tone};
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph, StatefulWidget, Widget, Wrap};

use crate::screens::wizard::{REQUIRED, Wizard};

#[cfg(test)]
mod tests;

/// An item's row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemRow {
    /// Its marker and name.
    pub text: String,
    /// What is special about it (AUR, multilib, ...), in the warning colour.
    pub tags: String,
    /// The row's style: highlighted, dim when it can't change, or plain.
    pub style: Style,
}

/// What the packages page shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Props {
    /// Each category's row and its style.
    pub categories: Vec<(String, Style)>,
    /// The highlighted category, kept in view.
    pub category: usize,
    /// Over the items: the category, or the search.
    pub title: String,
    /// The items.
    pub items: Vec<ItemRow>,
    /// The highlighted item, kept in view.
    pub item: usize,
    /// About the highlighted item (or category), and the extra packages.
    pub details: Vec<Line<'static>>,
}

/// What `w`'s packages page shows.
pub fn props(w: &Wizard) -> Props {
    let c = &w.session.catalog;
    let p = &w.packages;
    let filtering = !p.filter.is_empty();
    let shown = w.package_categories();
    let categories: Vec<(String, Style)> = shown
        .iter()
        .enumerate()
        .map(|(i, cat)| {
            let n = w.selection.iter().filter(|r| r.category == cat.id).count();
            let text = if cat.id == REQUIRED {
                format!("{:<22}   all", truncate(&cat.name, 22))
            } else {
                format!(
                    "{:<22} {n:>2}/{:<2}",
                    truncate(&cat.name, 22),
                    cat.items.len()
                )
            };
            let style = if i == p.category && !p.on_items && !filtering {
                theme::highlight()
            } else if i == p.category {
                Tone::Plain.strong()
            } else {
                Style::new()
            };
            (text, style)
        })
        .collect();

    let refs = w.visible_items();
    // The always-installed category is built for the current answers, not the catalog's.
    let required = &shown[0];
    let lookup = |r: &ItemRef| {
        let cat = if r.category == REQUIRED {
            Some(required)
        } else {
            c.category(&r.category)
        }?;
        Some((cat, cat.items.iter().find(|i| i.id == r.item)?))
    };
    let in_required = !filtering && shown.get(p.category).is_some_and(|x| x.id == REQUIRED);
    let items: Vec<ItemRow> = refs
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let Some((cat, item)) = lookup(r) else {
                return ItemRow {
                    text: "?".into(),
                    tags: String::new(),
                    style: Style::new(),
                };
            };
            let on = w.selection.contains(r);
            let mark = match (cat.id == REQUIRED || item.locked, cat.is_choice(item), on) {
                (true, ..) if cat.id == REQUIRED && item.repo_packages().is_empty() => "[-]",
                (true, ..) => "[#]",
                (false, true, on) => marker::radio(on),
                (false, false, on) => marker::check(on),
            };
            let mut tags = String::new();
            if !item.aur.is_empty() {
                tags.push_str(" AUR");
            }
            if !item.pkgbuilds.is_empty() {
                tags.push_str(" PKGBUILD");
            }
            if item.multilib {
                tags.push_str(" multilib");
            }
            if let Some(only) = item.only_with() {
                tags.push_str(&format!(" {only} only"));
            }
            if item.locked {
                tags.push_str(" always");
            }
            if w.session.answers.packages.asdeps.contains(&r.to_string()) {
                tags.push_str(" asdep");
            }
            if w.config_edited(item) {
                tags.push_str(" edited");
            }
            let name = if filtering {
                format!("{}/{}", r.category, item.display_name())
            } else if in_required && r.category != REQUIRED {
                // A catalog item an always-installed package supersedes.
                format!("  └ {} (superseded, {})", item.display_name(), cat.name)
            } else if cat.is_sub_item(i) {
                // A config (or other add-on) of the item above it.
                format!("  └ {}", item.display_name())
            } else {
                item.display_name().to_owned()
            };
            let style = if i == p.item && (p.on_items || filtering) {
                theme::highlight()
            } else if item.locked {
                // Greyed: nothing to change.
                Tone::Dim.style()
            } else {
                Style::new()
            };
            ItemRow {
                text: format!("{mark} {name}"),
                tags,
                style,
            }
        })
        .collect();
    let title = if filtering {
        format!("Search \"{}\": {} items", p.filter, refs.len())
    } else {
        shown.get(p.category).map_or_else(String::new, |cat| {
            let kind = if cat.choice == Choice::One {
                "pick one"
            } else {
                "pick any"
            };
            format!("{} ({kind})", cat.name)
        })
    };

    let mut details: Vec<Line<'static>> = Vec::new();
    let focused = if p.on_items || filtering {
        refs.get(p.item)
    } else {
        None
    };
    if let Some((cat, item)) = focused.and_then(lookup) {
        if cat.id == REQUIRED {
            let head = if item.repo_packages().is_empty() {
                ""
            } else {
                "Always installed: "
            };
            details.push(Line::from(format!("{head}{}", item.description)));
        } else {
            details.push(Line::from(item.description.clone()));
            if item.locked {
                details.push(Line::styled(
                    "Always installed: the base system depends on it, so it can't be unpicked",
                    Tone::Dim.style(),
                ));
            } else if !item.why.is_empty() {
                let on = if item.selected { "On" } else { "Off" };
                details.push(Line::styled(
                    format!("{on} by default: {}", item.why),
                    Tone::Accent.style(),
                ));
            }
            if !item.superseded_by.is_empty() {
                let by: Vec<String> = item
                    .superseded_by
                    .iter()
                    .map(|s| match ItemRef::parse(s) {
                        Some(x) => {
                            let state = if w.selection.contains(&x) {
                                "picked"
                            } else {
                                "not picked"
                            };
                            format!("{s} ({state})")
                        }
                        None => format!("{s} (always installed)"),
                    })
                    .collect();
                details.push(Line::styled(
                    format!("superseded by: {}", by.join(", ")),
                    Tone::Dim.style(),
                ));
            }
            let conflicts = w
                .session
                .catalog
                .conflicts_of(&ItemRef::new(&cat.id, &item.id));
            if !conflicts.is_empty() {
                let list: Vec<String> = conflicts
                    .iter()
                    .map(|c| {
                        let name = w
                            .session
                            .catalog
                            .item(c)
                            .map_or(c.item.as_str(), |i| i.display_name());
                        if w.selection.contains(c) {
                            format!("{name} (picked; swaps on toggle)")
                        } else {
                            name.to_owned()
                        }
                    })
                    .collect();
                details.push(Line::styled(
                    format!("conflicts with: {}", list.join(", ")),
                    Tone::Dim.style(),
                ));
            }
            if !item.members.is_empty() {
                details.push(Line::styled(
                    format!(
                        "Installs {} packages, listed under it: picked, they come as its dependencies",
                        item.members.len()
                    ),
                    Tone::Dim.style(),
                ));
            }
            for m in cat.metas_of(&item.id) {
                let state = if w.selection.contains(&ItemRef::new(&cat.id, &m.id)) {
                    "picked: installed as its dependency"
                } else {
                    "not picked: installed on its own"
                };
                details.push(Line::styled(
                    format!("Part of {} ({state})", m.display_name()),
                    Tone::Dim.style(),
                ));
            }
            if w.config_edited(item) {
                details.push(Line::styled(
                    "Config edited: the edited copy is installed (C drops it)",
                    Tone::Accent.style(),
                ));
            } else if !item.dotfiles.is_empty() {
                details.push(Line::styled(
                    "c opens its files, fitted to this machine, in an editor",
                    Tone::Dim.style(),
                ));
            }
        }
        let mut pk: Vec<String> = item
            .repo_packages()
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        pk.extend(item.aur.iter().map(|a| format!("{a} (AUR)")));
        pk.extend(item.pkgbuilds.iter().map(|b| {
            format!(
                "{} (PKGBUILD)",
                b.path.rsplit('/').next().unwrap_or(&b.path)
            )
        }));
        if !pk.is_empty() {
            details.push(Line::styled(
                format!("packages: {}", pk.join(" ")),
                Tone::Dim.style(),
            ));
        }
        if !item.services.is_empty() || !item.user_services.is_empty() {
            let mut s = item.services.clone();
            s.extend(item.user_services.iter().map(|u| format!("{u} (user)")));
            details.push(Line::styled(
                format!("enables: {}", s.join(" ")),
                Tone::Dim.style(),
            ));
        }
    } else if let Some(cat) = shown.get(p.category) {
        details.push(Line::from(cat.description.clone()));
    }
    let extra = &w.session.answers.packages.extra;
    if !extra.is_empty() {
        details.push(Line::styled(
            format!("extra packages: {}", extra.join(" ")),
            Tone::Accent.style(),
        ));
    }
    let extra_aur = &w.session.answers.packages.extra_aur;
    if !extra_aur.is_empty() {
        details.push(Line::styled(
            format!("extra AUR packages: {}", extra_aur.join(" ")),
            Tone::Accent.style(),
        ));
    }
    Props {
        categories,
        category: p.category,
        title,
        items,
        item: p.item,
        details,
    }
}

/// Draws `p` in `area`: the categories and the items side by side, the details under them.
pub fn render(p: &Props, area: Rect, buf: &mut Buffer) {
    let [lists, detail] = Layout::vertical([Constraint::Min(5), Constraint::Length(8)]).areas(area);
    let [left, right] =
        Layout::horizontal([Constraint::Length(30), Constraint::Min(20)]).areas(lists);
    let cats: Vec<ListItem> = p
        .categories
        .iter()
        .map(|(text, style)| ListItem::new(text.clone()).style(*style))
        .collect();
    let mut cs = ListState::default().with_selected(Some(p.category));
    StatefulWidget::render(
        List::new(cats).block(titled("Categories")),
        left,
        buf,
        &mut cs,
    );
    let items: Vec<ListItem> = p
        .items
        .iter()
        .map(|r| {
            ListItem::new(Line::from(vec![
                Span::raw(r.text.clone()),
                Span::styled(r.tags.clone(), Tone::Warning.style()),
            ]))
            .style(r.style)
        })
        .collect();
    let mut is = ListState::default().with_selected(Some(p.item));
    StatefulWidget::render(
        List::new(items).block(titled(&p.title)),
        right,
        buf,
        &mut is,
    );
    Paragraph::new(p.details.clone())
        .wrap(Wrap { trim: true })
        .block(titled("Details"))
        .render(detail, buf);
}
