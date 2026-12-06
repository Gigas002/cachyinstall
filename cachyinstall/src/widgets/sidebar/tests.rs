use cachyinstall_tui_ui::molecules::menu::Entry;

use super::{props, render};
use crate::screens::wizard::fields::Page;
use crate::testing::{drawn, ready};

#[test]
fn the_current_page_is_marked_and_install_closed_until_it_starts() {
    let mut w = ready(true);
    w.go(Page::Disk);
    let p = props(&w);
    assert_eq!(p.entries.len(), Page::ALL.len());
    assert_eq!(p.entries[2], ("Disks", Entry::Current));
    assert_eq!(p.entries[0], ("Welcome", Entry::Plain));
    assert_eq!(p.entries[8], ("Install", Entry::Closed));
    let rows = drawn(16, 11, |a, b| render(&p, a, b));
    assert_eq!(rows[3], "│> Disks       │");
}
