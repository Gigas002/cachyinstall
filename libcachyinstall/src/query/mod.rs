//! Package lookups for the TUI: what a package depends on, and a search of the sync
//! databases and the AUR. Parsers are pure; [`info`] and [`search`] run pacman and curl.

use std::process::Command;
use std::sync::Mutex;

use serde::Deserialize;

use crate::catalog::is_package_name;
use crate::error::{Error, Result};

/// The AUR's RPC interface.
const AUR_RPC: &str = "https://aur.archlinux.org/rpc/v5";

/// Most AUR results a search shows (the most popular first).
pub const AUR_LIMIT: usize = 100;

/// What a package needs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PackageInfo {
    /// Package name.
    pub name: String,
    /// Version.
    pub version: String,
    /// One line.
    pub description: String,
    /// Where it comes from: a repository name or `aur`.
    pub repo: String,
    /// Run-time dependencies.
    pub depends: Vec<String>,
    /// Build dependencies (AUR only).
    pub make_depends: Vec<String>,
    /// Optional dependencies, with what they add.
    pub optional: Vec<String>,
    /// Installed size, as pacman prints it (repositories only).
    pub size: String,
}

impl PackageInfo {
    /// Lines for a popup.
    pub fn lines(&self) -> Vec<String> {
        let mut v = vec![
            format!("{} {} ({})", self.name, self.version, self.repo),
            format!("  {}", self.description),
        ];
        if !self.size.is_empty() {
            v.push(format!("  installed size: {}", self.size));
        }
        let list = |v: &mut Vec<String>, title: &str, l: &[String]| {
            if l.is_empty() {
                v.push(format!("  {title}: none"));
            } else {
                v.push(format!("  {title}:"));
                v.extend(l.iter().map(|d| format!("    {d}")));
            }
        };
        list(&mut v, "depends on", &self.depends);
        if self.repo == "aur" {
            list(&mut v, "builds with", &self.make_depends);
        }
        list(&mut v, "optional", &self.optional);
        v
    }
}

/// One search result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Package name.
    pub name: String,
    /// Version.
    pub version: String,
    /// One line.
    pub description: String,
    /// From the AUR (needs an AUR helper), not a repository.
    pub aur: bool,
}

/// Parses `pacman -Si` output (several packages, blank-line separated).
pub fn parse_si(text: &str) -> Vec<PackageInfo> {
    let mut out = Vec::new();
    for block in text.split("\n\n") {
        let mut p = PackageInfo::default();
        let mut key = String::new();
        for line in block.lines() {
            let (k, v) = match line.split_once(" : ") {
                Some((k, v)) if !k.starts_with(' ') => (k.trim().to_owned(), v.trim()),
                // A continuation line (Optional Deps lists one per line).
                _ => (key.clone(), line.trim()),
            };
            key = k;
            let words = |v: &str| -> Vec<String> {
                if v == "None" {
                    Vec::new()
                } else {
                    v.split_whitespace().map(str::to_owned).collect()
                }
            };
            match key.as_str() {
                "Repository" => p.repo = v.to_owned(),
                "Name" => p.name = v.to_owned(),
                "Version" => p.version = v.to_owned(),
                "Description" => p.description = v.to_owned(),
                "Depends On" => p.depends.extend(words(v)),
                "Optional Deps" if v != "None" && !v.is_empty() => p.optional.push(v.to_owned()),
                "Installed Size" => p.size = v.to_owned(),
                _ => {}
            }
        }
        if !p.name.is_empty() {
            out.push(p);
        }
    }
    out
}

/// Parses `pacman -Ss` output: `repo/name version [installed]`, then an indented
/// description.
pub fn parse_ss(text: &str) -> Vec<Found> {
    let mut out: Vec<Found> = Vec::new();
    for line in text.lines() {
        if let Some(d) = line.strip_prefix("    ") {
            if let Some(f) = out.last_mut() {
                d.trim().clone_into(&mut f.description);
            }
            continue;
        }
        let mut parts = line.split_whitespace();
        let (Some(rn), Some(version)) = (parts.next(), parts.next()) else {
            continue;
        };
        let Some((_, name)) = rn.split_once('/') else {
            continue;
        };
        // The same package from cachyos-v3 and extra: keep the first (pacman's choice).
        if out.iter().any(|f| f.name == name) {
            continue;
        }
        out.push(Found {
            name: name.to_owned(),
            version: version.to_owned(),
            description: String::new(),
            aur: false,
        });
    }
    out
}

#[derive(Deserialize)]
struct RpcReply {
    #[serde(default)]
    results: Vec<RpcPackage>,
    #[serde(default)]
    error: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RpcPackage {
    name: String,
    version: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    popularity: f64,
    #[serde(default)]
    depends: Vec<String>,
    #[serde(default)]
    make_depends: Vec<String>,
    #[serde(default)]
    opt_depends: Vec<String>,
}

fn rpc(json: &str) -> Result<Vec<RpcPackage>> {
    let r: RpcReply = serde_json::from_str(json)
        .map_err(|e| Error::Lookup(format!("cannot read the AUR's reply: {e}")))?;
    match r.error {
        Some(e) => Err(Error::Lookup(format!("the AUR says: {e}"))),
        None => Ok(r.results),
    }
}

/// Parses an AUR RPC `search` reply: the most popular [`AUR_LIMIT`] results.
pub fn parse_aur_search(json: &str) -> Result<Vec<Found>> {
    let mut r = rpc(json)?;
    r.sort_by(|a, b| b.popularity.total_cmp(&a.popularity));
    Ok(r.into_iter()
        .take(AUR_LIMIT)
        .map(|p| Found {
            name: p.name,
            version: p.version,
            description: p.description.unwrap_or_default(),
            aur: true,
        })
        .collect())
}

/// Parses an AUR RPC `info` reply.
pub fn parse_aur_info(json: &str) -> Result<Vec<PackageInfo>> {
    Ok(rpc(json)?
        .into_iter()
        .map(|p| PackageInfo {
            name: p.name,
            version: p.version,
            description: p.description.unwrap_or_default(),
            repo: "aur".into(),
            depends: p.depends,
            make_depends: p.make_depends,
            optional: p.opt_depends,
            size: String::new(),
        })
        .collect())
}

/// `s` with everything but unreserved URL characters percent-encoded.
pub fn url_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                char::from(b).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn output(cmd: &mut Command, what: &str) -> Result<(bool, String)> {
    // pacman's field names are translated otherwise.
    let o = cmd
        .env("LC_ALL", "C")
        .output()
        .map_err(|e| Error::Lookup(format!("cannot run {what}: {e}")))?;
    Ok((
        o.status.success(),
        String::from_utf8_lossy(&o.stdout).into_owned(),
    ))
}

/// Serializes the one-time sync database refresh so concurrent lookups never race on `db.lck`.
static SYNC_LOCK: Mutex<()> = Mutex::new(());

/// The live system has no sync databases until something syncs them: do it once.
fn ensure_sync_dbs() -> Result<()> {
    let _guard = SYNC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let has_db = std::fs::read_dir("/var/lib/pacman/sync").is_ok_and(|d| {
        d.filter_map(std::result::Result::ok)
            .any(|e| e.path().extension().is_some_and(|x| x == "db"))
    });
    if !has_db {
        output(
            Command::new("pacman").args(["-Sy", "--noconfirm"]),
            "pacman -Sy",
        )?;
    }
    Ok(())
}

fn aur(path: &str) -> Result<String> {
    let (ok, body) = output(
        Command::new("curl")
            .args([
                "--silent",
                "--show-error",
                "--fail",
                "--connect-timeout",
                "5",
                "--max-time",
                "15",
            ])
            .arg(format!("{AUR_RPC}/{path}")),
        "curl",
    )?;
    if ok {
        Ok(body)
    } else {
        Err(Error::Lookup("cannot reach the AUR (no network?)".into()))
    }
}

/// What `packages` depend on: from the sync databases, and from the AUR for those
/// pacman doesn't know.
pub fn info(packages: &[String]) -> Result<Vec<PackageInfo>> {
    let names: Vec<&String> = packages.iter().filter(|p| is_package_name(p)).collect();
    if names.is_empty() {
        return Ok(Vec::new());
    }
    ensure_sync_dbs()?;
    let (_, text) = output(
        Command::new("pacman").arg("-Si").arg("--").args(&names),
        "pacman -Si",
    )?;
    let mut found = parse_si(&text);
    // A package in two repositories (cachyos-extra-v3 and extra): pacman's first.
    let mut seen = Vec::new();
    found.retain(|f| {
        let new = !seen.contains(&f.name);
        seen.push(f.name.clone());
        new
    });
    let missing: Vec<&&String> = names
        .iter()
        .filter(|n| !found.iter().any(|f| f.name == ***n))
        .collect();
    if !missing.is_empty() {
        let args: Vec<String> = missing
            .iter()
            .map(|n| format!("arg[]={}", url_encode(n)))
            .collect();
        found.extend(parse_aur_info(&aur(&format!("info?{}", args.join("&")))?)?);
    }
    Ok(found)
}

/// Repository packages matching `query` (pacman's regex search of names and
/// descriptions), then AUR packages (by name and description).
pub fn search(query: &str) -> Result<Vec<Found>> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    ensure_sync_dbs()?;
    let (_, text) = output(Command::new("pacman").args(["-Ss", "--", q]), "pacman -Ss")?;
    let mut v = parse_ss(&text);
    // The AUR wants at least two characters; a failure there leaves the repo results.
    if q.chars().count() >= 2
        && let Ok(body) = aur(&format!("search/{}?by=name-desc", url_encode(q)))
        && let Ok(a) = parse_aur_search(&body)
    {
        v.extend(
            a.into_iter()
                .filter(|f| !v.iter().any(|x| x.name == f.name))
                .collect::<Vec<_>>(),
        );
    }
    Ok(v)
}

#[cfg(test)]
mod tests;
