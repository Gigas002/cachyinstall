use super::{props, render};
use crate::screens::wizard::fields::Page;
use crate::testing::{drawn, ready};

#[test]
fn categories_items_and_details() {
    let mut w = ready(true);
    w.go(Page::Packages);
    let p = props(&w);
    assert!(
        p.categories[0].0.ends_with("   all"),
        "{:?}",
        p.categories[0]
    );
    assert!(!p.title.is_empty());
    assert!(!p.items.is_empty());
    let rows = drawn(100, 30, |a, b| render(&p, a, b));
    assert!(rows[0].starts_with("┌ Categories "));
    assert!(rows.iter().any(|r| r.contains("┌ Details ")));
}

#[test]
fn a_search_spans_categories() {
    let mut w = ready(true);
    w.go(Page::Packages);
    w.packages.filter = "vim".into();
    let p = props(&w);
    assert!(p.title.starts_with("Search \"vim\": "), "{}", p.title);
    assert!(p.items.iter().all(|i| i.text.contains('/')));
}
