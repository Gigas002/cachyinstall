//! Draws the wizard's view model: the title bar, the sidebar and the page, the bottom
//! lines, then the popup over everything.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout};

use super::view_model::{Main, WizardVm};
use crate::widgets::{bottom, form, packages, popup, progress, sidebar, summary, title_bar};

#[cfg(test)]
mod tests;

/// Draws `vm` over the whole frame.
pub fn draw(frame: &mut Frame, vm: &WizardVm<'_>) {
    let screen = frame.area();
    let [top, body, bottom_area] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(5),
        Constraint::Length(2),
    ])
    .areas(screen);
    let [side, main] =
        Layout::horizontal([Constraint::Length(16), Constraint::Min(30)]).areas(body);
    let buf = frame.buffer_mut();
    title_bar::render(&vm.title, top, buf);
    sidebar::render(&vm.sidebar, side, buf);
    match &vm.main {
        Main::Form(p) => form::render(p, main, buf),
        Main::Summary(p) => summary::render(p, main, buf),
        Main::Packages(p) => packages::render(p, main, buf),
        Main::Progress(Some(p)) => progress::render(p, main, buf),
        Main::Progress(None) => {}
    }
    bottom::render(&vm.bottom, bottom_area, buf);
    if let Some(p) = &vm.popup {
        popup::render(p, screen, buf);
    }
}
