use clap::Parser;

use super::*;

fn cli(args: &[&str]) -> Cli {
    Cli::try_parse_from(std::iter::once("cachyinstall").chain(args.iter().copied())).unwrap()
}

#[test]
fn defaults() {
    let s = resolve(&cli(&[]), None).unwrap();
    assert_eq!(s, Settings::default());
}

#[test]
fn example_config_is_the_defaults() {
    let text = include_str!("../../../../examples/config.toml");
    let file = crate::config::parse(text, std::path::Path::new("examples/config.toml")).unwrap();
    assert_eq!(resolve(&cli(&[]), Some(file)).unwrap(), Settings::default());
}

#[test]
fn cli_beats_file_beats_defaults() {
    let file = FileConfig {
        target: Some("/file".into()),
        log: Some("/file.log".into()),
        catalog: Some("/file-catalog".into()),
        log_level: Some("warn".into()),
    };
    let s = resolve(&cli(&["--target", "/cli/", "-v"]), Some(file)).unwrap();
    assert_eq!(s.target, "/cli");
    assert_eq!(s.log.as_deref(), Some(std::path::Path::new("/file.log")));
    assert_eq!(
        s.catalog.as_deref(),
        Some(std::path::Path::new("/file-catalog"))
    );
    assert_eq!(s.log_level, Level::DEBUG);
}

#[test]
fn only_real_installs_log_by_default() {
    assert_eq!(resolve(&cli(&["--demo"]), None).unwrap().log, None);
    assert_eq!(resolve(&cli(&["--dry-run"]), None).unwrap().log, None);
    assert_eq!(resolve(&cli(&["plan"]), None).unwrap().log, None);
    assert_eq!(resolve(&cli(&["catalog", "show"]), None).unwrap().log, None);
    let s = resolve(&cli(&["--demo", "--log", "/x"]), None).unwrap();
    assert_eq!(s.log.as_deref(), Some(std::path::Path::new("/x")));
}

#[test]
fn bad_values_are_errors() {
    let e = resolve(&cli(&["--target", "/"]), None)
        .unwrap_err()
        .to_string();
    assert!(e.contains("target `/`"), "{e}");
    let file = FileConfig {
        log_level: Some("loud".into()),
        ..FileConfig::default()
    };
    assert!(
        resolve(&cli(&[]), Some(file))
            .unwrap_err()
            .to_string()
            .contains("log_level `loud`")
    );
}

#[test]
fn tasks() {
    assert_eq!(resolve(&cli(&["plan"]), None).unwrap().task, Task::Plan);
    assert_eq!(
        resolve(&cli(&["catalog", "show"]), None).unwrap().task,
        Task::CatalogShow
    );
    assert_eq!(
        resolve(&cli(&["catalog", "check"]), None).unwrap().task,
        Task::CatalogCheck
    );
}
