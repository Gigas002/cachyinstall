use super::{props, render};
use crate::screens::wizard::fields::Page;
use crate::testing::{blank, drawn, ready};

#[test]
fn facts_then_whether_it_is_ready() {
    let mut w = ready(true);
    w.go(Page::Summary);
    let p = props(&w);
    assert_eq!(p.facts[0].0, "Locale");
    assert!(
        p.facts
            .iter()
            .any(|(k, v)| *k == "Disks" && v.starts_with("erase "))
    );
    assert!(p.problems.is_empty());
    let rows = drawn(80, 200, |a, b| render(&p, a, b));
    assert!(rows.iter().any(|r| r.contains("Ready to install.")));
}

#[test]
fn problems_are_listed_and_wrapped() {
    let mut w = blank(true);
    w.go(Page::Summary);
    let p = props(&w);
    assert!(!p.problems.is_empty());
    // Even on a short terminal (24 rows) with many packages selected, problems stay
    // pinned at the top above the facts instead of being clipped off the bottom.
    let rows = drawn(60, 24, |a, b| render(&p, a, b));
    let head = format!("{} problem(s) to fix first:", p.problems.len());
    let head_row = rows
        .iter()
        .position(|r| r.contains(&head))
        .expect("problems header visible at top");
    let locale_row = rows
        .iter()
        .position(|r| r.contains("Locale"))
        .expect("facts drawn below problems");
    assert!(head_row < locale_row, "problems must be above facts");
    assert!(rows.iter().any(|r| r.contains("  - ")));
}
