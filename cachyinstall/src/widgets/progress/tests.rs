use cachyinstall_tui_ui::atoms::marker::Progress;

use super::{Props, render};
use crate::testing::drawn;

fn log(n: usize) -> Vec<String> {
    (0..n).map(|i| format!("line {i}")).collect()
}

#[test]
fn the_log_shows_its_tail_unless_scrolled() {
    let lines = log(50);
    let p = Props {
        steps: vec![("Partition", Progress::Done), ("Base", Progress::Running)],
        log: &lines,
        scroll: 0,
    };
    let rows = drawn(80, 6, |a, b| render(&p, a, b));
    assert!(rows[1].contains("[x] Partition"));
    assert!(rows[2].contains("[>] Base"));
    assert!(rows[0].contains("┌ Log "));
    assert!(rows[4].contains("line 49"));

    let p = Props { scroll: 10, ..p };
    let rows = drawn(80, 6, |a, b| render(&p, a, b));
    assert!(rows[0].contains("Log (scrolled; Down to follow)"));
    assert!(rows[4].contains("line 39"));
}
