use clap::CommandFactory;

use super::*;

#[test]
fn definition_is_consistent() {
    Cli::command().debug_assert();
}

#[test]
fn global_flags_work_after_subcommands() {
    let c = Cli::try_parse_from(["cachyinstall", "plan", "--demo", "--answers", "a.toml"]).unwrap();
    assert!(c.demo);
    assert_eq!(c.answers.as_deref(), Some(std::path::Path::new("a.toml")));
    assert!(matches!(c.command, Some(Command::Plan)));
}

#[test]
fn yes_needs_answers() {
    assert!(Cli::try_parse_from(["cachyinstall", "--yes"]).is_err());
    assert!(Cli::try_parse_from(["cachyinstall", "--yes", "--answers", "a"]).is_ok());
}

#[test]
fn config_and_no_config_conflict() {
    assert!(Cli::try_parse_from(["cachyinstall", "--config", "c", "--no-config"]).is_err());
}
