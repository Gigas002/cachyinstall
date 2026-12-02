use super::*;
use crate::answers::Secret;
use crate::hardware::IsaLevel;
use crate::plan::Step;

fn argv(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| (*s).to_owned()).collect()
}

fn run_action(v: &[&str]) -> Action {
    Action::Run {
        argv: argv(v),
        stdin: None,
        optional: false,
        retries: 0,
    }
}

fn system() -> SystemRunner {
    SystemRunner {
        target: "/nonexistent".into(),
        log: None,
    }
}

fn collect(r: &mut dyn Runner, a: &Action) -> (Result<()>, Vec<String>) {
    let mut lines = Vec::new();
    let res = r.run(a, &mut |l| lines.push(l));
    (res, lines)
}

#[test]
fn commands_stream_stdout_and_stderr() {
    let (r, lines) = collect(
        &mut system(),
        &run_action(&["sh", "-c", "echo one; echo two >&2; printf 'a\\rb'"]),
    );
    r.unwrap();
    let mut sorted = lines.clone();
    sorted.sort();
    assert_eq!(sorted, ["a", "b", "one", "two"], "{lines:?}");
}

#[test]
fn stdin_is_fed_and_failures_name_the_command() {
    let a = Action::Run {
        argv: argv(&["sh", "-c", "read x; echo got:$x; exit 3"]),
        stdin: Some(Secret::new("hi\n")),
        optional: false,
        retries: 0,
    };
    let (r, lines) = collect(&mut system(), &a);
    assert_eq!(lines, ["got:hi"]);
    let e = r.unwrap_err().to_string();
    assert!(e.contains("sh -c"), "{e}");
    assert!(e.contains("exit status: 3"), "{e}");
    let (r, _) = collect(&mut system(), &run_action(&["/nonexistent/prog"]));
    assert!(r.unwrap_err().to_string().contains("cannot start"));
}

#[test]
fn files_are_written_with_their_mode() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("etc/sudoers.d/x");
    let p = path.to_string_lossy().into_owned();
    let a = Action::Write {
        path: p.clone(),
        content: Content::Secret(Secret::new("secret")),
        mode: 0o440,
    };
    collect(&mut system(), &a).0.unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "secret");
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o440
    );
    // No temporary file is left behind.
    assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);

    // (A 0440 file can't be appended to by a normal user, so append to another one.)
    let other = dir.path().join("locale.gen");
    fs::write(&other, "a\n").unwrap();
    let o = other.to_string_lossy().into_owned();
    collect(
        &mut system(),
        &Action::Append {
            path: o,
            text: "b\n".into(),
        },
    )
    .0
    .unwrap();
    assert_eq!(fs::read_to_string(&other).unwrap(), "a\nb\n");

    collect(&mut system(), &Action::Remove { path: p.clone() })
        .0
        .unwrap();
    assert!(!path.exists());
    // Removing what's gone is fine.
    collect(&mut system(), &Action::Remove { path: p })
        .0
        .unwrap();
}

#[test]
fn set_var_creates_or_edits() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sdboot-manage.conf");
    let p = path.to_string_lossy().into_owned();
    let a = Action::SetVar {
        path: p.clone(),
        key: "LINUX_OPTIONS".into(),
        value: "quiet".into(),
    };
    collect(&mut system(), &a).0.unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "LINUX_OPTIONS=\"quiet\"\n"
    );
    fs::write(&path, "A=1\nLINUX_OPTIONS=\"x\"\n").unwrap();
    collect(&mut system(), &a).0.unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "A=1\nLINUX_OPTIONS=\"quiet\"\n"
    );
}

#[test]
fn pacman_conf_gets_repositories() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("pacman-more.conf");
    fs::write(&src, "[cachyos]\nInclude = x\n\n[multilib]\nInclude = y\n").unwrap();
    let dest = dir.path().join("t/etc/pacman.conf");
    let a = Action::PacmanConf {
        source: src.to_string_lossy().into_owned(),
        dest: dest.to_string_lossy().into_owned(),
        isa: IsaLevel::V3,
        multilib: false,
    };
    collect(&mut system(), &a).0.unwrap();
    let conf = fs::read_to_string(&dest).unwrap();
    assert!(conf.starts_with("[cachyos-v3]\n"), "{conf}");
    assert!(conf.ends_with("#[multilib]\n#Include = y\n"), "{conf}");
}

#[test]
fn save_log_copies_the_log() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("log");
    fs::write(&log, "lines").unwrap();
    let dest = dir.path().join("mnt/var/log/cachyinstall.log");
    let mut r = SystemRunner {
        target: "/x".into(),
        log: Some(log),
    };
    collect(
        &mut r,
        &Action::SaveLog {
            dest: dest.to_string_lossy().into_owned(),
        },
    )
    .0
    .unwrap();
    assert_eq!(fs::read_to_string(&dest).unwrap(), "lines");
    assert_eq!(
        fs::metadata(&dest).unwrap().permissions().mode() & 0o777,
        0o600
    );
}

#[test]
fn ansi_is_stripped() {
    assert_eq!(
        strip_ansi("\u{1b}[1;32m==>\u{1b}[0m ok\tdone\u{7}"),
        "==> ok done"
    );
}

/// Fails each command a given number of times, then succeeds.
struct Flaky {
    fails: usize,
    calls: usize,
}

impl Runner for Flaky {
    fn run(&mut self, _: &Action, _: &mut dyn FnMut(String)) -> Result<()> {
        self.calls += 1;
        if self.calls <= self.fails {
            Err(Error::Command {
                command: "x".into(),
                detail: "boom".into(),
            })
        } else {
            Ok(())
        }
    }
}

fn one(a: Action) -> Plan {
    Plan {
        steps: vec![Step {
            title: "S".into(),
            actions: vec![a],
        }],
    }
}

#[test]
fn execute_retries_then_succeeds() {
    let a = Action::Run {
        argv: argv(&["x"]),
        stdin: None,
        optional: false,
        retries: 2,
    };
    let mut r = Flaky { fails: 2, calls: 0 };
    let mut events = Vec::new();
    execute(&one(a), "/mnt", &mut r, &mut |e| events.push(e)).unwrap();
    assert_eq!(r.calls, 3);
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, Event::Warning(_)))
            .count(),
        2
    );
    assert_eq!(
        events[0],
        Event::Step {
            index: 0,
            title: "S".into()
        }
    );
}

#[test]
fn execute_stops_on_failure_and_names_the_step() {
    let mut r = Flaky { fails: 9, calls: 0 };
    let e = execute(&one(run_action(&["x"])), "/mnt", &mut r, &mut |_| {})
        .unwrap_err()
        .to_string();
    assert!(e.contains("step \"S\": x"), "{e}");
    assert!(e.contains("boom"), "{e}");
}

#[test]
fn execute_skips_failed_optional_actions() {
    let a = Action::Run {
        argv: argv(&["x"]),
        stdin: None,
        optional: true,
        retries: 0,
    };
    let mut r = Flaky { fails: 9, calls: 0 };
    let mut warned = false;
    execute(&one(a), "/mnt", &mut r, &mut |e| {
        warned |= matches!(e, Event::Warning(_))
    })
    .unwrap();
    assert!(warned);
}

#[test]
fn demo_runner_touches_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("x");
    let mut r = DemoRunner {
        delay: Duration::ZERO,
    };
    let (res, lines) = collect(
        &mut r,
        &Action::Write {
            path: path.to_string_lossy().into_owned(),
            content: Content::Text("t".into()),
            mode: 0o644,
        },
    );
    res.unwrap();
    assert!(!path.exists());
    assert_eq!(lines, ["(demo) nothing was written"]);
    let (_, lines) = collect(
        &mut r,
        &run_action(&[
            "pacstrap",
            "-C",
            "/mnt/etc/pacman.conf",
            "/mnt",
            "base",
            "git",
        ]),
    );
    assert_eq!(
        lines,
        ["(demo) installing base...", "(demo) installing git..."]
    );
    let (_, lines) = collect(&mut r, &run_action(&["rm", "-rf", "/"]));
    assert_eq!(lines, ["(demo) nothing was run"]);
}

#[test]
fn replace_rewrites_text_files_only() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    std::fs::create_dir_all(d.join("a/b")).unwrap();
    std::fs::write(d.join("a/b/conf"), "path=/home/me/x\n").unwrap();
    std::fs::write(d.join("a/bin"), b"\xff/home/me/\x00").unwrap();
    std::os::unix::fs::symlink(d.join("a/b/conf"), d.join("a/link")).unwrap();
    let pairs = vec![("/home/me/".to_owned(), "/home/you/".to_owned())];
    replace_in(&d.join("a"), &pairs).unwrap();
    assert_eq!(
        std::fs::read_to_string(d.join("a/b/conf")).unwrap(),
        "path=/home/you/x\n"
    );
    assert_eq!(
        std::fs::read(d.join("a/bin")).unwrap(),
        b"\xff/home/me/\x00"
    );
    assert!(
        std::fs::symlink_metadata(d.join("a/link"))
            .unwrap()
            .is_symlink()
    );
    // A copy that failed earlier leaves nothing to rewrite.
    replace_in(&d.join("missing"), &pairs).unwrap();
}
