use super::*;

#[test]
fn answers_error_lists_every_problem() {
    let e = Error::Answers(vec!["no user".into(), "no disk".into()]);
    assert_eq!(e.to_string(), "invalid answers:\n  - no user\n  - no disk");
}

#[test]
fn io_error_names_the_path() {
    let e = Error::io(
        "cannot read",
        "/x/y.toml",
        std::io::Error::from(std::io::ErrorKind::NotFound),
    );
    assert!(e.to_string().starts_with("cannot read /x/y.toml: "));
}
