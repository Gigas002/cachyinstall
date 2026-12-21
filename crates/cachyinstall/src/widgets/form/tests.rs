use super::{RowKind, props, render, rows};
use crate::screens::wizard::fields::{Field, Kind, Page};
use crate::testing::{drawn, ready};

fn field(kind: Kind) -> Field {
    Field {
        id: crate::screens::wizard::fields::FieldId::Hostname,
        label: "L".into(),
        value: "v".into(),
        kind,
        help: "".into(),
    }
}

#[test]
fn only_choices_of_several_options_cycle() {
    let r = rows(&[
        field(Kind::Heading),
        field(Kind::Button),
        field(Kind::Choice {
            options: vec!["a".into(), "b".into()],
            current: 0,
        }),
        field(Kind::Choice {
            options: vec!["a".into()],
            current: 0,
        }),
        field(Kind::Text),
    ]);
    let kinds: Vec<RowKind> = r.iter().map(|x| x.kind).collect();
    assert_eq!(
        kinds,
        [
            RowKind::Heading,
            RowKind::Button,
            RowKind::Value { cycles: true },
            RowKind::Value { cycles: false },
            RowKind::Value { cycles: false },
        ]
    );
}

#[test]
fn the_welcome_page_says_what_it_installs_and_the_network() {
    let mut w = ready(true);
    w.network = "connected".into();
    let p = props(&w);
    assert_eq!(p.title, "Welcome");
    assert!(
        p.intro
            .last()
            .unwrap()
            .to_string()
            .contains("Network: connected")
    );
    w.session.hardware.uefi = false;
    assert!(
        props(&w)
            .intro
            .last()
            .unwrap()
            .to_string()
            .contains("did not boot in UEFI mode")
    );
    w.go(Page::User);
    assert!(props(&w).intro.is_empty());
}

#[test]
fn the_selected_row_shows_only_while_nothing_is_edited() {
    let mut w = ready(true);
    w.go(Page::Locale);
    let mut p = props(&w);
    let rows = drawn(60, 12, |a, b| render(&p, a, b));
    assert!(rows[0].starts_with("┌ Locale "));
    p.focused = false;
    let unfocused = drawn(60, 12, |a, b| render(&p, a, b));
    // Same text either way; only the highlight differs.
    assert_eq!(rows, unfocused);
}
