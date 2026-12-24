//! Configs edited before the install: an item's dotfiles copied from a clone of the
//! catalog's dotfiles repository to the live system, fitted to the machine like the
//! install would, for the user to change. The install then copies them as they are
//! ([`Context::staged`]).

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::answers::Answers;
use crate::catalog::{Catalog, Item, Resolved};
use crate::error::{Error, Result};
use crate::hardware::Hardware;
use crate::plan::{Context, dotfile_rewrites, staged_dir};
use crate::runner::replace_in;

/// Where the dotfiles repository is cloned on the live system.
pub fn source_dir(run_dir: &str) -> String {
    format!("{run_dir}/source")
}

/// Copies `item`'s dotfiles to [`staged_dir`] (cloning the repository the first time),
/// fits them, and records them in `ctx.staged`. Dotfiles staged before keep their
/// edits. Returns the files to open: rewritten ones first, then the rest, by path.
pub fn stage(
    catalog: &Catalog,
    item: &Item,
    a: &Answers,
    hw: &Hardware,
    ctx: &mut Context,
) -> Result<Vec<PathBuf>> {
    let Some(repo) = &catalog.dotfiles_repo else {
        return Err(Error::Lookup("the catalog has no dotfiles_repo".into()));
    };
    if item.dotfiles.is_empty() {
        return Err(Error::Lookup("this item has no config files".into()));
    }
    let src = source_dir(&ctx.run_dir);
    if !Path::new(&src).join(".git").is_dir() {
        run(Command::new("git").args(["clone", "--quiet", "--depth", "1", "--", repo, &src]))?;
    }
    let base = if catalog.dotfiles_root.is_empty() {
        src
    } else {
        format!("{src}/{}", catalog.dotfiles_root)
    };
    // The item's own rules: enough to fit its files, whatever else is picked.
    let r = Resolved {
        rewrites: item.rewrite.clone(),
        dotfiles_home: catalog.dotfiles_home.clone(),
        ..Resolved::default()
    };
    let staged = staged_dir(&ctx.run_dir);
    let mut rewritten = Vec::new();
    let mut rest = Vec::new();
    for d in &item.dotfiles {
        let dest = format!("{staged}/{d}");
        if !ctx.staged.contains(d) {
            let from = format!("{base}/{d}");
            if std::fs::symlink_metadata(&from).is_err() {
                return Err(Error::Lookup(format!("{d} is not in the repository")));
            }
            if let Some(parent) = Path::new(&dest).parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| Error::io("cannot create", parent, e))?;
            }
            run(Command::new("cp").args(["-rPT", "--", &from, &dest]))?;
            for (file, pairs) in dotfile_rewrites(a, hw, &r, d) {
                replace_in(Path::new(&format!("{staged}/{file}")), &pairs)?;
            }
            ctx.staged.push(d.clone());
        }
        let ruled: Vec<PathBuf> = item
            .rewrite
            .iter()
            .map(|rw| PathBuf::from(format!("{staged}/{}", rw.file)))
            .collect();
        for f in files(Path::new(&dest)) {
            if ruled.contains(&f) {
                if !rewritten.contains(&f) {
                    rewritten.push(f);
                }
            } else {
                rest.push(f);
            }
        }
    }
    rest.sort();
    rewritten.extend(rest);
    Ok(rewritten)
}

/// Drops `item`'s edited copies: the install copies the repository's again.
pub fn unstage(item: &Item, ctx: &mut Context) -> bool {
    let staged = staged_dir(&ctx.run_dir);
    let before = ctx.staged.len();
    ctx.staged.retain(|d| {
        let mine = item.dotfiles.contains(d);
        if mine {
            let p = format!("{staged}/{d}");
            // A leftover copy is harmless: it is only used while listed.
            let _ = std::fs::remove_dir_all(&p).or_else(|_| std::fs::remove_file(&p));
        }
        !mine
    });
    ctx.staged.len() != before
}

/// Regular files under `path` (itself when it is one), without `.git`.
pub fn files(path: &Path) -> Vec<PathBuf> {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return Vec::new();
    };
    if meta.is_file() {
        return vec![path.to_owned()];
    }
    if !meta.is_dir() || path.file_name().is_some_and(|n| n == ".git") {
        return Vec::new();
    }
    let mut v: Vec<PathBuf> = std::fs::read_dir(path)
        .map(|d| {
            d.filter_map(std::result::Result::ok)
                .flat_map(|e| files(&e.path()))
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

fn run(cmd: &mut Command) -> Result<()> {
    let what = format!("{cmd:?}");
    let o = cmd
        .output()
        .map_err(|e| Error::Lookup(format!("cannot run {what}: {e}")))?;
    if o.status.success() {
        Ok(())
    } else {
        Err(Error::Lookup(format!(
            "{what} failed: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        )))
    }
}

#[cfg(test)]
mod tests;
