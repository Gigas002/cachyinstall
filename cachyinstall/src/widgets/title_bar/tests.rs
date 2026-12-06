use super::{props, render};
use crate::testing::{drawn, ready};

#[test]
fn the_badge_says_when_nothing_will_be_installed() {
    let mut w = ready(true);
    assert_eq!(props(&w).badge, Some("DEMO: fake disks, nothing runs"));
    w.session.demo = false;
    w.session.dry_run = true;
    assert_eq!(
        props(&w).badge,
        Some("DRY RUN: the plan is printed, nothing runs")
    );
    w.session.dry_run = false;
    assert_eq!(props(&w).badge, None);
    let rows = drawn(40, 1, |a, b| render(&props(&w), a, b));
    assert_eq!(rows[0].trim_end(), " cachyinstall  minimal CachyOS");
}
