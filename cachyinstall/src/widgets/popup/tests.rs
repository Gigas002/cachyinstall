use super::{Props, props, render};
use crate::screens::wizard::Popup;
use crate::testing::{drawn, ready};

#[test]
fn no_popup_no_props() {
    assert_eq!(props(&ready(true)), None);
}

#[test]
fn quitting_says_where_to() {
    let mut w = ready(true);
    w.popup = Some(Popup::ConfirmQuit);
    assert_eq!(
        props(&w),
        Some(Props::Quit {
            text: "Quit without installing? (y/n)"
        })
    );
}

#[test]
fn a_grid_says_when_nothing_matches() {
    let options = vec!["Europe/Berlin".to_owned()];
    let p = Props::Grid {
        title: "Timezone".into(),
        options: &options,
        visible: Vec::new(),
        index: 0,
    };
    let rows = drawn(40, 8, |a, b| render(&p, a, b));
    assert!(rows[2].contains(" nothing matches"), "{rows:#?}");
}

#[test]
fn a_picker_marks_the_picked() {
    let p = Props::Picker {
        title: "Kernels".into(),
        rows: vec!["[x] linux-cachyos".into(), "[ ] linux-cachyos-lts".into()],
        index: 1,
    };
    let rows = drawn(80, 12, |a, b| render(&p, a, b));
    assert!(rows.iter().any(|r| r.contains("[ ] linux-cachyos-lts")));
}

/// A terminal under 10 rows made the picker's height `clamp(6, height - 4)` with a minimum
/// above its maximum, which panics. It draws at every height now.
#[test]
fn a_picker_draws_in_a_short_terminal() {
    let p = Props::Picker {
        title: "Kernels".into(),
        rows: vec!["[x] linux-cachyos".into(), "[ ] linux-cachyos-lts".into()],
        index: 0,
    };
    for height in 0..12 {
        drawn(80, height, |a, b| render(&p, a, b));
    }
}
