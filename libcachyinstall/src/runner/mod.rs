//! Executes a [`Plan`]: for real ([`SystemRunner`]) or pretend ([`DemoRunner`]).

use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use crate::error::{Error, Result};
use crate::pacman;
use crate::plan::{Action, Content, Plan};
use crate::system;

/// Progress of [`execute`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Step `index` (0-based) starts.
    Step {
        /// Index into `plan.steps`.
        index: usize,
        /// Its title.
        title: String,
    },
    /// An action starts (its description).
    Action(String),
    /// A line of output.
    Output(String),
    /// An optional action failed, or an action is retried.
    Warning(String),
}

/// Something that performs actions.
pub trait Runner {
    /// Performs one action; output lines go to `out`.
    fn run(&mut self, action: &Action, out: &mut dyn FnMut(String)) -> Result<()>;
}

/// Runs every step of `plan`, reporting to `events`. Optional actions that fail are
/// warnings; actions with retries are attempted again. The first other failure stops
/// the install and is returned, naming the step.
pub fn execute(
    plan: &Plan,
    target: &str,
    runner: &mut dyn Runner,
    events: &mut dyn FnMut(Event),
) -> Result<()> {
    for (index, step) in plan.steps.iter().enumerate() {
        events(Event::Step {
            index,
            title: step.title.clone(),
        });
        for action in &step.actions {
            let desc = action.describe(target);
            events(Event::Action(desc.clone()));
            let (optional, retries) = match action {
                Action::Run {
                    optional, retries, ..
                }
                | Action::Chroot {
                    optional, retries, ..
                } => (*optional, *retries),
                _ => (false, 0),
            };
            let mut attempt = 0;
            loop {
                let r = runner.run(action, &mut |l| events(Event::Output(l)));
                match r {
                    Ok(()) => break,
                    Err(e) if attempt < retries => {
                        attempt += 1;
                        events(Event::Warning(format!(
                            "{e}; trying again ({attempt}/{retries})"
                        )));
                    }
                    Err(e) if optional => {
                        events(Event::Warning(format!("{e} (not needed, continuing)")));
                        break;
                    }
                    Err(e) => {
                        return Err(Error::Command {
                            command: format!("step \"{}\": {desc}", step.title),
                            detail: e.to_string(),
                        });
                    }
                }
            }
        }
    }
    Ok(())
}

/// Performs actions on this machine.
#[derive(Debug, Clone)]
pub struct SystemRunner {
    /// Mount point of the new system (for `arch-chroot`).
    pub target: String,
    /// The installer's log, copied by [`Action::SaveLog`].
    pub log: Option<PathBuf>,
}

impl Runner for SystemRunner {
    fn run(&mut self, action: &Action, out: &mut dyn FnMut(String)) -> Result<()> {
        match action {
            Action::Run { stdin, .. } | Action::Chroot { stdin, .. } => {
                let argv = action.command(&self.target).unwrap_or_default();
                run_command(&argv, stdin.as_ref().map(|s| s.expose()), out)
            }
            Action::Write {
                path,
                content,
                mode,
            } => {
                let bytes = match content {
                    Content::Text(t) => t.as_bytes(),
                    Content::Secret(s) => s.expose().as_bytes(),
                };
                write_file(Path::new(path), bytes, *mode)
            }
            Action::Append { path, text } => {
                let mut f = fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)
                    .map_err(|e| Error::io("cannot open", path, e))?;
                f.write_all(text.as_bytes())
                    .map_err(|e| Error::io("cannot write", path, e))
            }
            Action::Replace { path, pairs } => replace_in(Path::new(path), pairs),
            Action::SetVar { path, key, value } => {
                let old = read_lossy(Path::new(path)).or_else(|e| match e {
                    Error::Io { source, .. } if source.kind() == std::io::ErrorKind::NotFound => {
                        Ok(String::new())
                    }
                    e => Err(e),
                })?;
                write_file(
                    Path::new(path),
                    system::set_shell_var(&old, key, value).as_bytes(),
                    0o644,
                )
            }
            Action::PacmanConf {
                source,
                dest,
                isa,
                multilib,
            } => {
                let conf = pacman::insert_repos(&read_lossy(Path::new(source))?, *isa)?;
                let conf = pacman::set_multilib(&conf, *multilib);
                write_file(Path::new(dest), conf.as_bytes(), 0o644)
            }
            Action::Fstab {
                dest,
                root,
                esp,
                swap,
            } => {
                let uuid = blkid_uuid(esp)?;
                let mut entries = root.clone();
                entries.push(system::esp_entry(&uuid));
                match swap {
                    Some(d) if d.starts_with("/dev/") => {
                        entries.push(system::swap_entry(&format!("UUID={}", blkid_uuid(d)?)));
                    }
                    Some(f) => entries.push(system::swap_entry(f)),
                    None => {}
                }
                let text = system::fstab(&entries);
                out(format!(
                    "root: {} {}, ESP: UUID={uuid}",
                    root.first().map_or("", |r| r.source.as_str()),
                    root.first().map_or("", |r| r.fstype.as_str())
                ));
                write_file(Path::new(dest), text.as_bytes(), 0o644)
            }
            Action::Remove { path } => match fs::remove_file(path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    Err(Error::io("cannot remove", path, e))
                }
                _ => Ok(()),
            },
            Action::SaveLog { dest } => {
                let Some(log) = &self.log else { return Ok(()) };
                let data = fs::read(log).map_err(|e| Error::io("cannot read", log, e))?;
                write_file(Path::new(dest), &data, 0o600)
            }
        }
    }
}

/// The filesystem UUID of `device`, from `blkid`.
fn blkid_uuid(device: &str) -> Result<String> {
    let mut uuid = String::new();
    run_command(
        &[
            "blkid".into(),
            "-s".into(),
            "UUID".into(),
            "-o".into(),
            "value".into(),
            device.to_owned(),
        ],
        None,
        &mut |l| {
            if uuid.is_empty() {
                uuid = l;
            }
        },
    )?;
    if uuid.is_empty() {
        return Err(Error::Probe {
            what: format!("blkid {device}"),
            detail: "no filesystem UUID".into(),
        });
    }
    Ok(uuid)
}

fn read_lossy(path: &Path) -> Result<String> {
    fs::read(path)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .map_err(|e| Error::io("cannot read", path, e))
}

/// Writes `bytes` atomically: a temporary file in the same directory, then a rename.
pub fn write_file(path: &Path, bytes: &[u8], mode: u32) -> Result<()> {
    let dir = path.parent().unwrap_or(Path::new("/"));
    fs::create_dir_all(dir).map_err(|e| Error::io("cannot create", dir, e))?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = dir.join(format!(".{name}.cachyinstall-tmp"));
    let res = (|| {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(mode)
            .open(&tmp)
            .map_err(|e| Error::io("cannot write", &tmp, e))?;
        f.write_all(bytes)
            .map_err(|e| Error::io("cannot write", &tmp, e))?;
        // The umask may have narrowed the mode given to open().
        f.set_permissions(fs::Permissions::from_mode(mode))
            .map_err(|e| Error::io("cannot chmod", &tmp, e))?;
        f.sync_all()
            .map_err(|e| Error::io("cannot write", &tmp, e))?;
        fs::rename(&tmp, path).map_err(|e| Error::io("cannot write", path, e))
    })();
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res
}

/// Splits on line feeds and carriage returns (pacman redraws progress bars with `\r`),
/// replacing control characters.
fn emit_lines(buf: &mut Vec<u8>, eof: bool, out: &mut dyn FnMut(String)) {
    while let Some(i) = buf.iter().position(|b| *b == b'\n' || *b == b'\r') {
        let line: Vec<u8> = buf.drain(..=i).collect();
        push_line(&line[..line.len() - 1], out);
    }
    if eof && !buf.is_empty() {
        let line = std::mem::take(buf);
        push_line(&line, out);
    }
}

fn push_line(bytes: &[u8], out: &mut dyn FnMut(String)) {
    let s = strip_ansi(&String::from_utf8_lossy(bytes));
    if !s.trim().is_empty() {
        out(s);
    }
}

/// Removes ANSI escape sequences and other control characters.
pub fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                // CSI: parameters until a final byte in @..~.
                for c in chars.by_ref() {
                    if ('@'..='~').contains(&c) {
                        break;
                    }
                }
            } else {
                chars.next();
            }
        } else if c == '\t' {
            out.push(' ');
        } else if !c.is_control() {
            out.push(c);
        }
    }
    out
}

/// Runs `argv`, streaming stdout and stderr lines to `out`, with `stdin` fed in.
pub fn run_command(
    argv: &[String],
    stdin: Option<&str>,
    out: &mut dyn FnMut(String),
) -> Result<()> {
    let shown = crate::plan::shell_quote_all(argv);
    let Some((prog, args)) = argv.split_first() else {
        return Err(Error::Command {
            command: shown,
            detail: "empty command".into(),
        });
    };
    let mut child = Command::new(prog)
        .args(args)
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Error::Command {
            command: shown.clone(),
            detail: format!("cannot start: {e}"),
        })?;
    if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
        // A program that exits without reading is reported by its exit status.
        let _ = pipe.write_all(text.as_bytes());
    }
    let (tx, rx) = mpsc::channel::<(usize, Option<Vec<u8>>)>();
    let mut readers = Vec::new();
    for (idx, pipe) in [
        child
            .stdout
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
        child
            .stderr
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    ]
    .into_iter()
    .enumerate()
    {
        let Some(mut pipe) = pipe else { continue };
        let tx = tx.clone();
        readers.push(thread::spawn(move || {
            let mut buf = [0u8; 8192];
            loop {
                match pipe.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if tx.send((idx, Some(buf[..n].to_vec()))).is_err() {
                            break;
                        }
                    }
                }
            }
            let _ = tx.send((idx, None));
        }));
    }
    drop(tx);
    // Each stream keeps its own partial line, so lines never mix.
    let mut pending: [Vec<u8>; 2] = [Vec::new(), Vec::new()];
    let mut open = readers.len();
    while open > 0 {
        match rx.recv() {
            Ok((i, Some(chunk))) => {
                pending[i].extend_from_slice(&chunk);
                emit_lines(&mut pending[i], false, out);
            }
            Ok((i, None)) => {
                emit_lines(&mut pending[i], true, out);
                open -= 1;
            }
            Err(_) => break,
        }
    }
    for r in readers {
        let _ = r.join();
    }
    let status = child.wait().map_err(|e| Error::Command {
        command: shown.clone(),
        detail: e.to_string(),
    })?;
    if status.success() {
        Ok(())
    } else {
        Err(Error::Command {
            command: shown,
            detail: status.to_string(),
        })
    }
}

/// Pretends: reports what would run, with a little made-up output, and waits `delay`
/// per action so the progress screen can be watched. Never touches the system.
#[derive(Debug, Clone)]
pub struct DemoRunner {
    /// Pause per action.
    pub delay: Duration,
}

impl Runner for DemoRunner {
    fn run(&mut self, action: &Action, out: &mut dyn FnMut(String)) -> Result<()> {
        match action {
            Action::Run { argv, .. } | Action::Chroot { argv, .. } => {
                let prog = argv
                    .iter()
                    .find(|w| !w.contains('=') && *w != "env" && *w != "-C")
                    .map_or("", String::as_str);
                match prog {
                    "pacstrap" | "pacman" | "paru" | "yay" | "aura" => {
                        for p in argv
                            .iter()
                            .filter(|w| !w.starts_with('-') && !w.starts_with('/'))
                            .skip(1)
                            .take(8)
                        {
                            out(format!("(demo) installing {p}..."));
                        }
                        if argv.len() > 10 {
                            out(format!("(demo) ... and {} more", argv.len() - 10));
                        }
                    }
                    _ => out("(demo) nothing was run".into()),
                }
            }
            _ => out("(demo) nothing was written".into()),
        }
        if !self.delay.is_zero() {
            thread::sleep(self.delay);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;

/// Largest file [`Action::Replace`] looks at; configs are far smaller.
const REPLACE_MAX: u64 = 4 << 20;

/// [`Action::Replace`]: text files under `path` (symlinks are left alone), rewritten in
/// place so owner and mode stay.
pub fn replace_in(path: &Path, pairs: &[(String, String)]) -> Result<()> {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(Error::io("cannot read", path, e)),
    };
    if meta.is_dir() {
        let entries = std::fs::read_dir(path).map_err(|e| Error::io("cannot read", path, e))?;
        for e in entries {
            let e = e.map_err(|e| Error::io("cannot read", path, e))?;
            replace_in(&e.path(), pairs)?;
        }
        return Ok(());
    }
    if !meta.is_file() || meta.len() > REPLACE_MAX {
        return Ok(());
    }
    let bytes = std::fs::read(path).map_err(|e| Error::io("cannot read", path, e))?;
    // Not text: nothing to rewrite.
    let Ok(text) = String::from_utf8(bytes) else {
        return Ok(());
    };
    let new = system::replace_all(&text, pairs);
    if new != text {
        std::fs::write(path, new).map_err(|e| Error::io("cannot write", path, e))?;
    }
    Ok(())
}
