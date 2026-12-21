use ratatui::Terminal;
use ratatui::backend::TestBackend;

use super::draw;
use crate::screens::wizard::Popup;
use crate::screens::wizard::view_model::WizardVm;
use crate::testing::ready;

fn screen(w: &crate::screens::wizard::Wizard) -> Vec<String> {
    let mut t = Terminal::new(TestBackend::new(80, 24)).unwrap();
    t.draw(|f| draw(f, &WizardVm::new(w))).unwrap();
    let b = t.backend().buffer();
    (0..24)
        .map(|y| (0..80).map(|x| b[(x, y)].symbol()).collect())
        .collect()
}

#[test]
fn title_sidebar_page_and_keys() {
    let rows = screen(&ready(true));
    assert!(rows[0].starts_with(" cachyinstall "));
    assert!(rows[1].starts_with("┌ Steps "));
    assert!(rows[1].contains("┌ Welcome "));
    assert!(rows[23].starts_with(" Up/Down move"));
}

#[test]
fn the_popup_is_on_top() {
    let mut w = ready(true);
    w.popup = Some(Popup::ConfirmQuit);
    assert!(
        screen(&w)
            .iter()
            .any(|r| r.contains("Quit without installing? (y/n)"))
    );
}
