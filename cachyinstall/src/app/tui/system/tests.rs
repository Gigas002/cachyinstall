#[test]
fn editor_prefers_editor_over_visual() {
    use std::ffi::OsString;
    let env = |pairs: &'static [(&'static str, &'static str)]| {
        move |k: &str| {
            pairs
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| OsString::from(*v))
        }
    };
    let both = env(&[("EDITOR", "hx -c x"), ("VISUAL", "zeditor")]);
    assert_eq!(super::pick_editor(both).unwrap(), ["hx", "-c", "x"]);
    let visual = env(&[("EDITOR", " "), ("VISUAL", "zeditor")]);
    assert_eq!(super::pick_editor(visual).unwrap(), ["zeditor"]);
    assert_eq!(super::pick_editor(env(&[])), None);
}
