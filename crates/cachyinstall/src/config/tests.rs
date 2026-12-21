use super::*;

#[test]
fn explicit_file_must_exist() {
    let dir = tempfile::tempdir().unwrap();
    let e = load(Some(&dir.path().join("nope.toml")), false)
        .unwrap_err()
        .to_string();
    assert!(e.starts_with("cannot read config "), "{e}");
}

#[test]
fn skip_reads_nothing() {
    assert_eq!(load(Some(Path::new("/nonexistent")), true).unwrap(), None);
}

#[test]
fn unknown_keys_name_the_file_and_key() {
    let e = parse("bogus_key = \"/x\"", Path::new("/c.toml"))
        .unwrap_err()
        .to_string();
    assert!(e.starts_with("invalid config /c.toml"), "{e}");
    assert!(e.contains("bogus_key"), "{e}");
}

#[test]
fn reads_every_key() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("c.toml");
    std::fs::write(
        &p,
        "catalog = \"/c\"\ntarget = \"/t\"\nlog = \"/l\"\nlog_level = \"debug\"\n",
    )
    .unwrap();
    let c = load(Some(&p), false).unwrap().unwrap();
    assert_eq!(c.target.as_deref(), Some("/t"));
    assert_eq!(c.log_level.as_deref(), Some("debug"));
}
