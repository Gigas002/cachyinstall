//! The binary end to end, as a user runs it.

use std::path::Path;
use std::process::{Command, Output};

const ANSWERS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/answers.toml");

fn run(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cachyinstall"))
        .args(args)
        .env_clear()
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("PATH", "/usr/bin:/bin")
        .output()
        .expect("binary runs")
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

#[test]
fn plan_prints_a_script_without_secrets() {
    let home = tempfile::tempdir().unwrap();
    let o = run(home.path(), &["plan", "--demo", "--answers", ANSWERS]);
    assert!(o.status.success(), "{}", text(&o.stderr));
    let out = text(&o.stdout);
    assert!(out.starts_with("#!/usr/bin/env bash\n"));
    assert!(out.contains("# === Install the base system ==="));
    assert!(out.contains("bcachefs format --force"));
    assert!(out.contains("printf '%s\\n' '<hidden>' | arch-chroot /mnt chpasswd --encrypted"));
    assert!(
        !out.contains("$6$"),
        "the password hash stays out of the script"
    );
}

#[test]
fn demo_install_runs_nothing_and_finishes() {
    let home = tempfile::tempdir().unwrap();
    let o = run(
        home.path(),
        &[
            "--demo",
            "--answers",
            ANSWERS,
            "--yes",
            "--target",
            "/nonexistent-target",
        ],
    );
    assert!(o.status.success(), "{}", text(&o.stderr));
    let out = text(&o.stdout);
    assert!(out.contains("==> [1] Prepare the live system"));
    assert!(out.contains("(demo) installing base..."));
    assert!(
        out.ends_with("==> Done. Reboot into the new system.\n"),
        "{out}"
    );
    assert!(!Path::new("/nonexistent-target").exists());
}

#[test]
fn bad_answers_exit_2_and_say_why() {
    let home = tempfile::tempdir().unwrap();
    let a = home.path().join("a.toml");
    std::fs::write(&a, "hostname = \"Bad Host\"\n").unwrap();
    let o = run(
        home.path(),
        &["plan", "--demo", "--answers", a.to_str().unwrap()],
    );
    assert_eq!(o.status.code(), Some(2));
    let err = text(&o.stderr);
    assert!(err.starts_with("error: invalid answers:"), "{err}");
    assert!(err.contains("hostname `Bad Host`"), "{err}");
    assert!(err.contains("the user needs a password"), "{err}");
}

#[test]
fn unreadable_inputs_exit_2() {
    let home = tempfile::tempdir().unwrap();
    let o = run(
        home.path(),
        &["plan", "--demo", "--answers", "/nonexistent.toml"],
    );
    assert_eq!(o.status.code(), Some(2));
    assert!(text(&o.stderr).starts_with("error: cannot read answers /nonexistent.toml"));
    let o = run(
        home.path(),
        &["catalog", "show", "--catalog", "/nonexistent.toml"],
    );
    assert_eq!(o.status.code(), Some(2));
    let o = run(
        home.path(),
        &["--config", "/nonexistent.toml", "catalog", "show"],
    );
    assert_eq!(o.status.code(), Some(2));
    assert!(text(&o.stderr).starts_with("error: cannot read config"));
}

#[test]
fn catalog_show_round_trips() {
    let home = tempfile::tempdir().unwrap();
    let o = run(home.path(), &["catalog", "show"]);
    assert!(o.status.success());
    let shown = home.path().join("c.toml");
    std::fs::write(&shown, &o.stdout).unwrap();
    // The printed catalog is a valid catalog.
    let o2 = run(
        home.path(),
        &["catalog", "show", "--catalog", shown.to_str().unwrap()],
    );
    assert!(o2.status.success(), "{}", text(&o2.stderr));
    assert_eq!(o.stdout, o2.stdout);
}

#[test]
fn config_file_in_home_is_used() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join(".config/cachyinstall");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("config.toml"), "target = \"/target\"\n").unwrap();
    let o = run(home.path(), &["plan", "--demo", "--answers", ANSWERS]);
    assert!(text(&o.stdout).contains("mount --mkdir -t bcachefs -o noatime /dev/sda2 /target\n"));
    let o = run(
        home.path(),
        &["plan", "--demo", "--no-config", "--answers", ANSWERS],
    );
    assert!(text(&o.stdout).contains(" /mnt\n"));
    std::fs::write(dir.join("config.toml"), "nope = 1\n").unwrap();
    let o = run(home.path(), &["catalog", "show"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(text(&o.stderr).contains("nope"));
}

#[test]
fn closed_stdout_exits_cleanly() {
    let home = tempfile::tempdir().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_cachyinstall"))
        .args(["catalog", "show"])
        .env_clear()
        .env("HOME", home.path())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    assert!(child.wait().unwrap().success());
}

#[test]
fn installing_for_real_needs_root() {
    let home = tempfile::tempdir().unwrap();
    // Unless the tests run as root, a real unattended install is refused before anything
    // runs. (It is also refused for the example's /dev/sda not being a disk here, which
    // is checked first on most machines.)
    let o = run(
        home.path(),
        &[
            "--answers",
            ANSWERS,
            "--yes",
            "--no-config",
            "--log",
            home.path().join("l").to_str().unwrap(),
        ],
    );
    assert_ne!(o.status.code(), Some(0));
}

#[cfg(feature = "tui")]
#[test]
fn no_terminal_says_what_to_use_instead() {
    // Used to fail with "terminal: No such device or address (os error 6)" and exit 1.
    let home = tempfile::tempdir().unwrap();
    let o = run(home.path(), &["--demo", "--no-config"]);
    assert_eq!(o.status.code(), Some(2));
    let err = text(&o.stderr);
    assert!(err.contains("needs a terminal"), "{err}");
    assert!(err.contains("--answers FILE --yes"), "{err}");
}

#[cfg(not(feature = "tui"))]
#[test]
fn without_the_tui_says_what_to_use_instead() {
    let home = tempfile::tempdir().unwrap();
    let o = run(home.path(), &["--demo", "--no-config"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(text(&o.stderr).contains("built without the TUI"));
}
