use super::{Main, WizardVm};
use crate::screens::wizard::fields::Page;
use crate::testing::ready;

#[test]
fn the_page_decides_the_main_area() {
    let mut w = ready(true);
    assert!(matches!(WizardVm::new(&w).main, Main::Form(_)));
    w.go(Page::Packages);
    assert!(matches!(WizardVm::new(&w).main, Main::Packages(_)));
    w.go(Page::Summary);
    assert!(matches!(WizardVm::new(&w).main, Main::Summary(_)));
    w.page = Page::Install;
    assert!(matches!(WizardVm::new(&w).main, Main::Progress(None)));
    assert!(WizardVm::new(&w).popup.is_none());
}
