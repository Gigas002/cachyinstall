//! What the wizard shows, built from its state without drawing: the title bar, the
//! sidebar, the page, the bottom lines, and the popup on top.

use super::Wizard;
use super::fields::Page;
use crate::widgets::{bottom, form, packages, popup, progress, sidebar, summary, title_bar};

#[cfg(test)]
mod tests;

/// The page's content.
#[derive(Debug, Clone, PartialEq)]
pub enum Main<'a> {
    /// A form page.
    Form(form::Props),
    /// The summary.
    Summary(summary::Props),
    /// The packages page.
    Packages(packages::Props),
    /// The progress page; empty before the install starts.
    Progress(Option<progress::Props<'a>>),
}

/// The whole screen.
#[derive(Debug, Clone, PartialEq)]
pub struct WizardVm<'a> {
    /// The top line.
    pub title: title_bar::Props,
    /// The pages on the left.
    pub sidebar: sidebar::Props,
    /// The page.
    pub main: Main<'a>,
    /// The bottom lines.
    pub bottom: bottom::Props,
    /// The popup on top.
    pub popup: Option<popup::Props<'a>>,
}

impl<'a> WizardVm<'a> {
    /// What `w` shows.
    pub fn new(w: &'a Wizard) -> Self {
        let main = match w.page {
            Page::Packages => Main::Packages(packages::props(w)),
            Page::Install => Main::Progress(w.install.as_ref().map(progress::props)),
            Page::Summary => Main::Summary(summary::props(w)),
            _ => Main::Form(form::props(w)),
        };
        Self {
            title: title_bar::props(w),
            sidebar: sidebar::props(w),
            main,
            bottom: bottom::props(w),
            popup: popup::props(w),
        }
    }
}
