#[test]
fn editor_prefers_helix_then_editor_and_visual() {
    use std::ffi::OsString;
    let env = |pairs: &[(&str, &str)]| {
        let pairs: Vec<(String, OsString)> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), OsString::from(*v)))
            .collect();
        move |k: &str| pairs.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone())
    };
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().to_str().unwrap();
    std::fs::write(dir.path().join("vim"), b"").unwrap();
    // Without helix on PATH, EDITOR wins over VISUAL and PATH fallbacks.
    let without_hx = env(&[("PATH", bin), ("EDITOR", "vim"), ("VISUAL", "zeditor")]);
    assert_eq!(super::pick_editor(without_hx).unwrap(), ["vim"]);
    // Once helix is on PATH, it wins even over EDITOR=vim.
    std::fs::write(dir.path().join("helix"), b"").unwrap();
    let with_helix = env(&[("PATH", bin), ("EDITOR", "vim"), ("VISUAL", "zeditor")]);
    assert_eq!(super::pick_editor(with_helix).unwrap(), ["helix"]);

    let visual = env(&[("EDITOR", " "), ("VISUAL", "zeditor")]);
    assert_eq!(super::pick_editor(visual).unwrap(), ["zeditor"]);
    assert_eq!(super::pick_editor(env(&[])), None);
}
