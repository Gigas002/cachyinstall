use super::*;

#[test]
fn missing_packages_are_parsed() {
    let err =
        "error: package 'foo' was not found\nwarning: x\nerror: package 'bar-git' was not found\n";
    assert_eq!(missing_packages(err), ["foo", "bar-git"]);
}

#[test]
fn library_errors_map_to_exit_codes() {
    assert_eq!(
        AppError::from(cachyinstall_core::Error::Answers(vec![])).code(),
        2
    );
    assert_eq!(
        AppError::from(cachyinstall_core::Error::Catalog("x".into())).code(),
        2
    );
    let io = cachyinstall_core::Error::io("cannot read", "/x", std::io::Error::other("e"));
    assert_eq!(AppError::from(io).code(), 1);
}

#[test]
fn event_lines() {
    assert_eq!(
        event_line(&Event::Step {
            index: 0,
            title: "T".into()
        }),
        "==> [1] T"
    );
    assert_eq!(event_line(&Event::Action("a".into())), "  -> a");
    assert_eq!(event_line(&Event::Warning("w".into())), "warning: w");
}

#[test]
fn context_ids_look_right() {
    let c = context("/mnt").unwrap();
    assert_eq!(c.machine_id.len(), 32);
    assert!(c.machine_id.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_eq!(c.root_uuid.len(), 36);
}

#[test]
fn closed_stdout_is_not_an_error() {
    struct Closed;
    impl Write for Closed {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    assert!(write_out(&mut Closed, "x").is_ok());
}

#[test]
fn multilib_items_are_checked_only_with_a_multilib_database() {
    let c = Catalog::parse(
        r#"
[[category]]
id = "g"
name = "G"

[[category.item]]
id = "steam"
multilib = true

[[category.item]]
id = "gamemode"
"#,
        "test",
    )
    .unwrap();
    assert_eq!(
        packages_to_check(&c, true),
        (vec!["gamemode", "steam"], 0, 0)
    );
    assert_eq!(packages_to_check(&c, false), (vec!["gamemode"], 0, 1));
}

#[test]
fn the_demo_works_in_a_directory_the_user_can_write() {
    let tmp = std::path::Path::new("/tmp");
    assert_eq!(
        demo_run_dir(Some("/run/user/1000".into()), tmp),
        "/run/user/1000/cachyinstall-demo"
    );
    assert_eq!(demo_run_dir(None, tmp), "/tmp/cachyinstall-demo");
    assert_eq!(
        demo_run_dir(Some("rel".into()), tmp),
        "/tmp/cachyinstall-demo"
    );
}
