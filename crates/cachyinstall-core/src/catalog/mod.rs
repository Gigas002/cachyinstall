//! The package catalog: categories of optional software the user picks from.
//!
//! The built-in catalog (`default.toml`) holds CachyOS's netinstall groups plus
//! extra categories. Required packages are not part of it: the plan
//! always adds them (see [`crate::pacman`]).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::answers::{Bootloader, Filesystem};
use crate::error::{Error, Result};

/// The catalog compiled into the binary.
pub const BUILTIN: &str = include_str!("default.toml");

/// A list of categories.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    /// `https://` git repository the items' `dotfiles` come from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dotfiles_repo: Option<String>,
    /// Directory of the dotfiles inside that repository; `HOME/...` in it goes to the
    /// user's home, anything else to the same path under `/`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub dotfiles_root: String,
    /// The home directory the dotfiles were written in (`/home/<owner>`): paths under it
    /// become the user's home, and `others` rewrites apply when the user isn't `<owner>`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub dotfiles_home: String,
    /// Categories, in display order.
    #[serde(rename = "category", default)]
    pub categories: Vec<Category>,
}

/// A literal text change in a copied dotfile. `to` may hold placeholders:
/// [`PLACEHOLDERS`]. A rule whose placeholder has no value (no second monitor) is
/// skipped.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Rewrite {
    /// The file, relative to `dotfiles_root`, inside one of the item's `dotfiles`.
    pub file: String,
    /// Text to find (every occurrence).
    pub from: String,
    /// What replaces it.
    pub to: String,
    /// Only when the user isn't the dotfiles' owner (names, e-mail addresses).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub others: bool,
}

/// What a [`Rewrite`]'s `to` may use: login, home, full name (the login when empty),
/// repositories folder (relative to home), and the connected monitors' names and
/// preferred modes (`2560x1440`), laptop panel first.
pub const PLACEHOLDERS: &[&str] = &[
    "{user}",
    "{home}",
    "{full_name}",
    "{repos}",
    "{monitor}",
    "{mode}",
    "{monitor2}",
    "{mode2}",
];

/// A group of items.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Category {
    /// Stable id, used in answer files (`<category>/<item>`).
    pub id: String,
    /// Display name.
    pub name: String,
    /// One line shown above the items.
    #[serde(default)]
    pub description: String,
    /// Whether any number of items or exactly one can be picked.
    #[serde(default)]
    pub choice: Choice,
    /// Not listed on the Packages page: another page shows it (the source-built kernels
    /// are on the Boot page).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    /// Items, in display order.
    #[serde(rename = "item", default)]
    pub items: Vec<Item>,
}

impl Category {
    /// Whether `item` is an add-on: it requires another item of this category (a
    /// program's config). In a single-choice category add-ons are checkboxes next to the
    /// choices, not choices.
    pub fn is_addon(&self, item: &Item) -> bool {
        let prefix = format!("{}/", self.id);
        item.requires.iter().any(|r| r.starts_with(&prefix))
            || item
                .requires_any
                .iter()
                .any(|g| g.iter().any(|r| r.starts_with(&prefix)))
    }

    /// The meta items of this category that list `id` as a member.
    pub fn metas_of<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a Item> + 'a {
        self.items
            .iter()
            .filter(move |i| i.members.iter().any(|m| m == id))
    }

    /// Whether `item` is one of the choices of a single-choice category.
    pub fn is_choice(&self, item: &Item) -> bool {
        self.choice == Choice::One && !self.is_addon(item)
    }

    /// Whether item `i` is drawn under an item above it: it requires (or is superseded
    /// by) an earlier item of this category, and every item in between is drawn under
    /// that one too (a program's config and scripts both sit under the program).
    pub fn is_sub_item(&self, i: usize) -> bool {
        let Some(item) = self.items.get(i) else {
            return false;
        };
        let under = |it: &Item, j: usize| {
            let above = format!("{}/{}", self.id, self.items[j].id);
            it.requires.contains(&above)
                || it.requires_any.iter().any(|g| g.contains(&above))
                || it.superseded_by.contains(&above)
                || self.items[j].members.contains(&it.id)
        };
        (0..i)
            .rev()
            .any(|j| under(item, j) && self.items[j + 1..i].iter().all(|between| under(between, j)))
    }
}

/// How many items of a category can be picked.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Choice {
    /// Any number (checkboxes).
    #[default]
    Many,
    /// Exactly one (radio buttons).
    One,
}

/// The AUR helpers the installer knows how to drive, in the order it prefers them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AurHelper {
    /// paru (`-S`, `-Bi <dir>`).
    Paru,
    /// yay (`-S`, `-Bi <dir>`).
    Yay,
    /// aura (`-A`); PKGBUILDs are built with makepkg.
    Aura,
}

impl AurHelper {
    /// The helper's binary (and package) name.
    pub fn command(self) -> &'static str {
        match self {
            Self::Paru => "paru",
            Self::Yay => "yay",
            Self::Aura => "aura",
        }
    }

    /// Whether the helper can build a local PKGBUILD directory (`-Bi`).
    pub fn builds_pkgbuilds(self) -> bool {
        matches!(self, Self::Paru | Self::Yay)
    }
}

/// A PKGBUILD in a git repository, built on the new system.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Pkgbuild {
    /// `https://` URL of the git repository.
    pub repo: String,
    /// Directory of the PKGBUILD inside the repository.
    pub path: String,
}

/// A remote git repository of PKGBUILDs registered in paru.conf (`[name]` with `Url =`,
/// optional `Path =`, and optional `SkipReview`) and synced with `paru -Sy --pkgbuilds`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ParuRepo {
    /// Section name in paru.conf.
    pub name: String,
    /// `https://` URL of the git repository.
    pub url: String,
    /// Subdirectory of PKGBUILDs inside the repository; empty means the repository root.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub path: String,
    /// Write `SkipReview` so paru does not prompt to review PKGBUILDs from this repo.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub skip_review: bool,
}

/// One selectable entry.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    /// Stable id within the category.
    pub id: String,
    /// Display name; the id when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// One line: what it does.
    #[serde(default)]
    pub description: String,
    /// Why it is picked by default, or why not.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub why: String,
    /// What does its job instead when it's off: items (`<category>/<item>`) or packages
    /// that are always installed. It is drawn under them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub superseded_by: Vec<String>,
    /// Repository packages. Absent means `[id]` unless `aur` or `pkgbuilds` is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub packages: Option<Vec<String>>,
    /// AUR packages (need an AUR helper).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aur: Vec<String>,
    /// PKGBUILDs built from git.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pkgbuilds: Vec<Pkgbuild>,
    /// Remote PKGBUILD repositories registered in paru.conf and synced via `paru -Sy --pkgbuilds`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paru_repos: Vec<ParuRepo>,
    /// Config files and directories copied from the catalog's `dotfiles_repo`, relative
    /// to its `dotfiles_root`: `HOME/.config/helix` lands in `~/.config/helix`,
    /// `etc/greetd` in `/etc/greetd`. They replace what's there.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dotfiles: Vec<String>,
    /// Changes to the copied dotfiles that fit them to the new machine.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rewrite: Vec<Rewrite>,
    /// Base-system packages this item replaces (left out of pacstrap), e.g. `sudo` for
    /// `sudo-rs`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replaces: Vec<String>,
    /// System units to enable.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub services: Vec<String>,
    /// User units to enable globally (`systemctl --global`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub user_services: Vec<String>,
    /// Commands run as root in the new system, after all packages are installed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commands: Vec<Vec<String>>,
    /// Commands run as the new user in their home, after `commands`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub user_commands: Vec<Vec<String>>,
    /// Items this one needs (`<category>/<item>`), picked along with it: a config needs
    /// its program, a login shell its shell.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requires: Vec<String>,
    /// Alternative requirement groups: for each inner list, at least one item must be
    /// picked (e.g. a config satisfied by either `foo` or `foo-git`). Picking this item
    /// when none in a group is picked picks the first one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requires_any: Vec<Vec<String>>,
    /// Items that cannot be picked together with this one (`<category>/<item>`).
    /// Symmetric: listing B on A also conflicts A with B.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conflicts: Vec<String>,
    /// Needs the `[multilib]` repository (32-bit libraries), which is off by default.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub multilib: bool,
    /// Picked by default.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub selected: bool,
    /// Always installed (a dependency of the base system, like bash): shown picked, can't
    /// be unpicked. Implies `selected`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    /// A meta package or group: ids of the items of this category it installs. Picking
    /// it picks them, unpicking one unpicks it; while it is picked they come as its
    /// dependencies, not as packages of their own. They are drawn under it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<String>,
    /// Makes this the new user's login shell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub login_shell: Option<String>,
    /// Makes this the AUR helper for `aur` and `pkgbuilds` of other items.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aur_helper: Option<AurHelper>,
    /// Drivers are picked by hand: `chwd --autoconfigure` doesn't run.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_chwd: bool,
    /// Kernel module packages (`nvidia-open`, `zfs`...) installed for every picked
    /// kernel, like the Boot page's module checkboxes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kernel_modules: Vec<String>,
    /// Only for these root filesystems (grub-btrfs: btrfs); empty: any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub filesystems: Vec<Filesystem>,
    /// Only with these bootloaders (limine-snapper-sync: limine); empty: any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bootloaders: Vec<Bootloader>,
}

impl Item {
    /// What this item needs that the answers might not have: "btrfs only" and the like.
    pub fn only_with(&self) -> Option<String> {
        let mut v: Vec<&str> = self.filesystems.iter().map(|f| f.name()).collect();
        v.extend(self.bootloaders.iter().map(|b| b.name()));
        (!v.is_empty()).then(|| v.join("/"))
    }

    /// The name to display.
    pub fn display_name(&self) -> &str {
        self.name.as_deref().unwrap_or(&self.id)
    }

    /// Repository packages this item installs.
    pub fn repo_packages(&self) -> Vec<&str> {
        match &self.packages {
            Some(p) => p.iter().map(String::as_str).collect(),
            None if self.aur.is_empty()
                && self.pkgbuilds.is_empty()
                && self.dotfiles.is_empty()
                && self.paru_repos.is_empty() =>
            {
                vec![self.id.as_str()]
            }
            None => Vec::new(),
        }
    }

    /// Whether this item needs an AUR helper.
    pub fn needs_aur(&self) -> bool {
        !self.aur.is_empty()
    }
}

/// A reference to an item: `<category>/<item>`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ItemRef {
    /// Category id.
    pub category: String,
    /// Item id.
    pub item: String,
}

impl ItemRef {
    /// A reference from its parts.
    pub fn new(category: impl Into<String>, item: impl Into<String>) -> Self {
        Self {
            category: category.into(),
            item: item.into(),
        }
    }

    /// Parses `<category>/<item>`.
    pub fn parse(s: &str) -> Option<Self> {
        let (c, i) = s.split_once('/')?;
        (!c.is_empty() && !i.is_empty() && !i.contains('/')).then(|| Self::new(c, i))
    }
}

impl fmt::Display for ItemRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.category, self.item)
    }
}

/// Everything a set of selected items adds up to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Resolved {
    /// Repository packages.
    pub packages: BTreeSet<String>,
    /// AUR packages.
    pub aur: BTreeSet<String>,
    /// PKGBUILDs, in catalog order.
    pub pkgbuilds: Vec<Pkgbuild>,
    /// PKGBUILDs that build the AUR helper itself (built with makepkg before paru_repos
    /// and AUR packages).
    pub aur_helper_pkgbuilds: Vec<Pkgbuild>,
    /// Base packages to leave out.
    pub replaces: BTreeSet<String>,
    /// Packages of items that replace base packages: installed with the base system, so
    /// they satisfy its dependencies (base-devel needs a `sudo`) instead of conflicting.
    pub early: BTreeSet<String>,
    /// System units.
    pub services: Vec<String>,
    /// Global user units.
    pub user_services: Vec<String>,
    /// Root commands, in catalog order.
    pub commands: Vec<Vec<String>>,
    /// User commands, in catalog order.
    pub user_commands: Vec<Vec<String>>,
    /// The login shell, if an item sets one.
    pub login_shell: Option<String>,
    /// The AUR helper the installer uses: the first picked of paru, yay and aura.
    pub aur_helper: Option<AurHelper>,
    /// Dotfiles to copy (paths under the catalog's `dotfiles_root`), in catalog order.
    pub dotfiles: Vec<String>,
    /// Where they come from: the catalog's `dotfiles_repo` and `dotfiles_root`.
    pub dotfiles_source: Option<(String, String)>,
    /// The catalog's `dotfiles_home`.
    pub dotfiles_home: String,
    /// Rewrites of picked items, in catalog order.
    pub rewrites: Vec<Rewrite>,
    /// Items that need `[multilib]` (`<category>/<item>`).
    pub multilib: Vec<String>,
    /// Remote PKGBUILD repositories to register in paru.conf, in catalog order.
    pub paru_repos: Vec<ParuRepo>,
    /// An item picks drivers by hand: chwd doesn't run.
    pub no_chwd: bool,
    /// Kernel module packages for every kernel.
    pub kernel_modules: BTreeSet<String>,
    /// Packages to mark as installed as dependencies (filled in by the plan from the
    /// answers' `asdeps`).
    pub asdeps: BTreeSet<String>,
}

impl Catalog {
    /// The built-in catalog.
    pub fn builtin() -> Self {
        // The built-in catalog is validated by a unit test, so this can't fail.
        Self::parse(BUILTIN, "built-in catalog").expect("built-in catalog is valid")
    }

    /// Parses and validates a catalog. `what` names the source in errors.
    pub fn parse(text: &str, what: &str) -> Result<Self> {
        let catalog: Self = toml::from_str(text).map_err(|source| Error::Toml {
            what: what.to_owned(),
            source,
        })?;
        catalog.validate()?;
        Ok(catalog)
    }

    /// The catalog as TOML.
    pub fn to_toml(&self) -> String {
        // Serializing plain data structs to TOML can't fail.
        toml::to_string_pretty(self).expect("catalog serializes")
    }

    /// Looks up a category by id.
    pub fn category(&self, id: &str) -> Option<&Category> {
        self.categories.iter().find(|c| c.id == id)
    }

    /// Looks up an item.
    pub fn item(&self, r: &ItemRef) -> Option<&Item> {
        self.category(&r.category)?
            .items
            .iter()
            .find(|i| i.id == r.item)
    }

    /// The items selected by default.
    pub fn defaults(&self) -> BTreeSet<ItemRef> {
        self.categories
            .iter()
            .flat_map(|c| {
                c.items
                    .iter()
                    .filter(|i| i.selected || i.locked)
                    .map(|i| ItemRef::new(&c.id, &i.id))
            })
            .collect()
    }

    /// Items that conflict with `r` (symmetric: listed on `r` or listing `r`).
    pub fn conflicts_of(&self, r: &ItemRef) -> BTreeSet<ItemRef> {
        let mut out = BTreeSet::new();
        let target = r.to_string();
        if let Some(item) = self.item(r) {
            for c in item.conflicts.iter().filter_map(|s| ItemRef::parse(s)) {
                if c != *r {
                    out.insert(c);
                }
            }
        }
        for cat in &self.categories {
            for item in &cat.items {
                if item.conflicts.iter().any(|c| c == &target) {
                    let other = ItemRef::new(&cat.id, &item.id);
                    if other != *r {
                        out.insert(other);
                    }
                }
            }
        }
        out
    }

    /// The selection with everything its items require, recursively, and the locked
    /// items.
    pub fn with_requirements(&self, selection: &BTreeSet<ItemRef>) -> BTreeSet<ItemRef> {
        let mut out = selection.clone();
        out.extend(self.categories.iter().flat_map(|c| {
            c.items
                .iter()
                .filter(|i| i.locked)
                .map(|i| ItemRef::new(&c.id, &i.id))
        }));
        let mut todo: Vec<ItemRef> = selection.iter().cloned().collect();
        while let Some(r) = todo.pop() {
            let Some(item) = self.item(&r) else { continue };
            let mut needed: Vec<ItemRef> = item
                .requires
                .iter()
                .filter_map(|s| ItemRef::parse(s))
                .collect();
            for group in &item.requires_any {
                let parsed: Vec<ItemRef> = group.iter().filter_map(|s| ItemRef::parse(s)).collect();
                if !parsed.iter().any(|x| out.contains(x))
                    && let Some(first) = parsed.into_iter().next()
                {
                    needed.push(first);
                }
            }
            for req in needed {
                if out.contains(&req) {
                    continue;
                }
                // In a single-choice category the requirement becomes the choice: the
                // old choice goes, with its add-ons.
                if let Some(c) = self.category(&req.category)
                    && self.item(&req).is_some_and(|i| c.is_choice(i))
                {
                    let old: Vec<ItemRef> = out
                        .iter()
                        .filter(|x| {
                            x.category == req.category
                                && self.item(x).is_some_and(|i| c.is_choice(i))
                        })
                        .cloned()
                        .collect();
                    for o in old {
                        for d in self.dependents(&out, &o) {
                            out.remove(&d);
                        }
                        out.remove(&o);
                    }
                }
                out.insert(req.clone());
                todo.push(req);
            }
        }
        out
    }

    /// Packages of the picked items in `asdeps` (repository and AUR packages, and the
    /// PKGBUILDs' directory names), to mark as installed as dependencies. Members of a
    /// picked meta package are dependencies already.
    pub fn dependency_packages(
        &self,
        selection: &BTreeSet<ItemRef>,
        asdeps: &BTreeSet<ItemRef>,
    ) -> BTreeSet<String> {
        let selection = self.with_requirements(selection);
        let mut out = BTreeSet::new();
        for r in asdeps.iter().filter(|r| selection.contains(r)) {
            let (Some(c), Some(i)) = (self.category(&r.category), self.item(r)) else {
                continue;
            };
            if i.locked
                || c.metas_of(&i.id)
                    .any(|m| selection.contains(&ItemRef::new(&c.id, &m.id)))
            {
                continue;
            }
            out.extend(i.repo_packages().into_iter().map(str::to_owned));
            out.extend(i.aur.iter().cloned());
            out.extend(
                i.pkgbuilds
                    .iter()
                    .map(|p| p.path.rsplit('/').next().unwrap_or(&p.path).to_owned()),
            );
        }
        out
    }

    /// Picked items that would lose a requirement if `r` were removed from `selection`.
    /// Items with `requires_any` stay if another alternative in their group is still picked.
    pub fn dependents(&self, selection: &BTreeSet<ItemRef>, r: &ItemRef) -> BTreeSet<ItemRef> {
        let mut gone = BTreeSet::from([r.clone()]);
        loop {
            let mut added = false;
            for s in selection {
                if gone.contains(s) {
                    continue;
                }
                let Some(item) = self.item(s) else { continue };
                let missing_req = item
                    .requires
                    .iter()
                    .filter_map(|x| ItemRef::parse(x))
                    .any(|req| gone.contains(&req));
                let missing_any = item.requires_any.iter().any(|group| {
                    let parsed: Vec<ItemRef> =
                        group.iter().filter_map(|x| ItemRef::parse(x)).collect();
                    !parsed.is_empty()
                        && !parsed
                            .iter()
                            .any(|alt| selection.contains(alt) && !gone.contains(alt))
                });
                if missing_req || missing_any {
                    gone.insert(s.clone());
                    added = true;
                }
            }
            if !added {
                break;
            }
        }
        gone.remove(r);
        gone
    }

    /// Checks a selection and adds it up, with the items it requires. Every problem is
    /// reported, not just the first.
    pub fn resolve(
        &self,
        selection: &BTreeSet<ItemRef>,
    ) -> std::result::Result<Resolved, Vec<String>> {
        let mut problems = Vec::new();
        for r in selection {
            if self.item(r).is_none() {
                problems.push(format!("unknown package selection `{r}`"));
            }
        }
        let selection = &self.with_requirements(selection);
        let mut out = Resolved::default();
        // Walk in catalog order so commands and PKGBUILDs keep the catalog's order.
        for c in &self.categories {
            let picked: Vec<&Item> = c
                .items
                .iter()
                .filter(|i| selection.contains(&ItemRef::new(&c.id, &i.id)))
                .collect();
            let choices = picked.iter().filter(|i| c.is_choice(i)).count();
            if c.choice == Choice::One && choices != 1 {
                problems.push(format!(
                    "pick exactly one item of `{}` ({choices} picked)",
                    c.id
                ));
            }
            for i in &picked {
                // A picked meta package installs its members as dependencies.
                let in_meta = c
                    .metas_of(&i.id)
                    .any(|m| selection.contains(&ItemRef::new(&c.id, &m.id)));
                if !in_meta {
                    out.packages
                        .extend(i.repo_packages().into_iter().map(str::to_owned));
                    out.aur.extend(i.aur.iter().cloned());
                }
                out.replaces.extend(i.replaces.iter().cloned());
                if !i.replaces.is_empty() {
                    out.early
                        .extend(i.repo_packages().into_iter().map(str::to_owned));
                }
                for p in &i.pkgbuilds {
                    if i.aur_helper.is_some() {
                        if !out.aur_helper_pkgbuilds.contains(p) {
                            out.aur_helper_pkgbuilds.push(p.clone());
                        }
                    } else if !out.pkgbuilds.contains(p) {
                        out.pkgbuilds.push(p.clone());
                    }
                }
                for pr in &i.paru_repos {
                    if !out.paru_repos.iter().any(|x| x.name == pr.name) {
                        out.paru_repos.push(pr.clone());
                    }
                }
                push_unique(&mut out.services, &i.services);
                push_unique(&mut out.dotfiles, &i.dotfiles);
                out.rewrites.extend(i.rewrite.iter().cloned());
                if i.multilib {
                    out.multilib.push(format!("{}/{}", c.id, i.id));
                }
                push_unique(&mut out.user_services, &i.user_services);
                out.commands.extend(i.commands.iter().cloned());
                out.user_commands.extend(i.user_commands.iter().cloned());
                if let Some(s) = &i.login_shell {
                    out.login_shell = Some(s.clone());
                }
                out.no_chwd |= i.no_chwd;
                out.kernel_modules.extend(i.kernel_modules.iter().cloned());
                if let Some(h) = i.aur_helper {
                    // Several can be installed; the installer drives the first of
                    // paru, yay, aura. Items built from a PKGBUILD (like the paru fork)
                    // provide the helper without installing the repository package.
                    out.aur_helper = Some(out.aur_helper.map_or(h, |o| o.min(h)));
                    if i.pkgbuilds.is_empty() && i.aur.is_empty() {
                        out.packages.insert(h.command().to_owned());
                    }
                }
            }
        }
        for r in selection {
            for other in self.conflicts_of(r) {
                if r < &other && selection.contains(&other) {
                    problems.push(format!("`{r}` conflicts with `{other}`: pick at most one"));
                }
            }
        }
        if !out.dotfiles.is_empty() {
            out.dotfiles_source = self
                .dotfiles_repo
                .clone()
                .map(|r| (r, self.dotfiles_root.clone()));
            out.dotfiles_home.clone_from(&self.dotfiles_home);
        }
        if !out.aur.is_empty() && out.aur_helper.is_none() {
            problems.push(format!(
                "AUR packages need an AUR helper: {}",
                out.aur.iter().cloned().collect::<Vec<_>>().join(", ")
            ));
        }
        if problems.is_empty() {
            Ok(out)
        } else {
            Err(problems)
        }
    }

    fn validate(&self) -> Result<()> {
        let bad = |m: String| Err(Error::Catalog(m));
        if self.categories.is_empty() {
            return bad("no categories".into());
        }
        if let Some(r) = &self.dotfiles_repo
            && !r.starts_with("https://")
        {
            return bad("dotfiles_repo must be an https:// URL".into());
        }
        if !self.dotfiles_root.is_empty() && !is_relative_inside(&self.dotfiles_root) {
            return bad("dotfiles_root must be a relative path inside the repo".into());
        }
        let mut seen = BTreeSet::new();
        for c in &self.categories {
            if !is_id(&c.id) {
                return bad(format!(
                    "category id `{}` must be lowercase letters, digits and dashes",
                    c.id
                ));
            }
            if !seen.insert(c.id.as_str()) {
                return bad(format!("duplicate category `{}`", c.id));
            }
            if c.items.is_empty() {
                return bad(format!("category `{}` has no items", c.id));
            }
            // Shown in the TUI as is: control characters would reach the terminal.
            if has_control(&c.name) || has_control(&c.description) {
                return bad(format!(
                    "category `{}`: name and description can't contain control characters",
                    c.id
                ));
            }
            let mut items = BTreeSet::new();
            for i in &c.items {
                let at = format!("{}/{}", c.id, i.id);
                if let Some(m) = i
                    .members
                    .iter()
                    .find(|m| **m == i.id || !c.items.iter().any(|x| x.id == **m))
                {
                    return bad(format!(
                        "`{at}`: member `{m}` isn't another item of `{}`",
                        c.id
                    ));
                }
                if !is_id(&i.id) {
                    return bad(format!(
                        "item id `{at}` must be lowercase letters, digits, dashes, dots and underscores"
                    ));
                }
                if !items.insert(i.id.as_str()) {
                    return bad(format!("duplicate item `{at}`"));
                }
                if i.name.as_deref().is_some_and(has_control) || has_control(&i.description) {
                    return bad(format!(
                        "item `{at}`: name and description can't contain control characters"
                    ));
                }
                for p in i
                    .repo_packages()
                    .into_iter()
                    .chain(i.aur.iter().map(String::as_str))
                    .chain(i.replaces.iter().map(String::as_str))
                {
                    if !is_package_name(p) {
                        return bad(format!("`{at}`: invalid package name `{p}`"));
                    }
                }
                for p in &i.pkgbuilds {
                    if !p.repo.starts_with("https://") {
                        return bad(format!("`{at}`: PKGBUILD repo must be an https:// URL"));
                    }
                    if !is_relative_inside(&p.path) {
                        return bad(format!(
                            "`{at}`: PKGBUILD path `{}` must be relative and inside the repo",
                            p.path
                        ));
                    }
                }
                for pr in &i.paru_repos {
                    if !is_id(&pr.name) {
                        return bad(format!(
                            "`{at}`: paru_repo name `{}` must be lowercase letters, digits and dashes",
                            pr.name
                        ));
                    }
                    if !pr.url.starts_with("https://") {
                        return bad(format!("`{at}`: paru_repo url must be an https:// URL"));
                    }
                    if !pr.path.is_empty() && !is_relative_inside(&pr.path) {
                        return bad(format!(
                            "`{at}`: paru_repo path `{}` must be relative and inside the repo",
                            pr.path
                        ));
                    }
                }
                if !i.dotfiles.is_empty() && self.dotfiles_repo.is_none() {
                    return bad(format!(
                        "`{at}` has dotfiles but the catalog has no dotfiles_repo"
                    ));
                }
                for d in &i.dotfiles {
                    if !is_relative_inside(d) || d == "HOME" || d.chars().any(char::is_control) {
                        return bad(format!(
                            "`{at}`: dotfile `{}` must be a relative path inside dotfiles_root",
                            d.escape_debug()
                        ));
                    }
                }
                for r in &i.rewrite {
                    if !i
                        .dotfiles
                        .iter()
                        .any(|d| r.file == *d || r.file.starts_with(&format!("{d}/")))
                    {
                        return bad(format!(
                            "`{at}`: rewrite of `{}` isn't inside one of its dotfiles",
                            r.file
                        ));
                    }
                    if r.from.is_empty() {
                        return bad(format!(
                            "`{at}`: rewrite of `{}` has an empty `from`",
                            r.file
                        ));
                    }
                    let mut rest = r.to.as_str();
                    while let Some(start) = rest.find('{') {
                        let end = rest[start..]
                            .find('}')
                            .map_or(rest.len(), |e| start + e + 1);
                        let ph = &rest[start..end];
                        if !PLACEHOLDERS.contains(&ph) {
                            return bad(format!(
                                "`{at}`: unknown placeholder `{ph}` in a rewrite of `{}`",
                                r.file
                            ));
                        }
                        rest = &rest[end..];
                    }
                }
                for cmd in i.commands.iter().chain(&i.user_commands) {
                    if cmd.is_empty() || cmd[0].is_empty() {
                        return bad(format!("`{at}`: empty command"));
                    }
                }
                for u in i.services.iter().chain(&i.user_services) {
                    if !is_unit_name(u) {
                        return bad(format!("`{at}`: invalid unit name `{u}`"));
                    }
                }
                if let Some(m) = i
                    .kernel_modules
                    .iter()
                    .find(|m| !crate::answers::KERNEL_MODULES.iter().any(|(k, _)| k == *m))
                {
                    return bad(format!("`{at}`: unknown kernel module `{m}`"));
                }
                if let Some(s) = &i.login_shell
                    && !s.starts_with('/')
                {
                    return bad(format!("`{at}`: login_shell must be an absolute path"));
                }
                for s in &i.superseded_by {
                    let ok = match ItemRef::parse(s) {
                        Some(r) => self.item(&r).is_some(),
                        None => is_package_name(s),
                    };
                    if !ok {
                        return bad(format!(
                            "`{at}` is superseded by `{s}`, which is neither a catalog item nor a package name"
                        ));
                    }
                }
                if has_control(&i.why) {
                    return bad(format!("item `{at}`: why can't contain control characters"));
                }
                for req in &i.requires {
                    let target = ItemRef::parse(req)
                        .and_then(|r| Some((self.category(&r.category)?, self.item(&r)?)));
                    match target {
                        None => {
                            return bad(format!(
                                "`{at}` requires `{req}`, which is not in the catalog"
                            ));
                        }
                        Some(_) if *req == at => {
                            return bad(format!("`{at}` requires itself"));
                        }
                        Some(_) => {}
                    }
                }
                for group in &i.requires_any {
                    if group.is_empty() {
                        return bad(format!("`{at}` has an empty `requires_any` group"));
                    }
                    for req in group {
                        let target = ItemRef::parse(req)
                            .and_then(|r| Some((self.category(&r.category)?, self.item(&r)?)));
                        match target {
                            None => {
                                return bad(format!(
                                    "`{at}` requires_any `{req}`, which is not in the catalog"
                                ));
                            }
                            Some(_) if *req == at => {
                                return bad(format!("`{at}` requires itself"));
                            }
                            Some(_) => {}
                        }
                    }
                }
                for conf in &i.conflicts {
                    let target = ItemRef::parse(conf)
                        .and_then(|r| Some((self.category(&r.category)?, self.item(&r)?)));
                    match target {
                        None => {
                            return bad(format!(
                                "`{at}` conflicts with `{conf}`, which is not in the catalog"
                            ));
                        }
                        Some(_) if *conf == at => {
                            return bad(format!("`{at}` conflicts with itself"));
                        }
                        Some(_) => {}
                    }
                }
            }
            if c.choice == Choice::One {
                if !c.items.iter().any(|i| c.is_choice(i)) {
                    return bad(format!("category `{}` has only add-ons, no choices", c.id));
                }
                let n = c
                    .items
                    .iter()
                    .filter(|i| i.selected && c.is_choice(i))
                    .count();
                if n != 1 {
                    return bad(format!(
                        "category `{}` picks one item, so exactly one must be `selected` ({n} are)",
                        c.id
                    ));
                }
            }
        }
        Ok(())
    }
}

/// A relative path that stays inside its base: no leading `/`, no `..`, no empty parts.
fn is_relative_inside(p: &str) -> bool {
    !p.starts_with('/') && !p.split('/').any(|s| s == ".." || s.is_empty())
}

fn push_unique(into: &mut Vec<String>, from: &[String]) {
    for s in from {
        if !into.contains(s) {
            into.push(s.clone());
        }
    }
}

fn is_id(s: &str) -> bool {
    !s.is_empty()
        && s.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'.' | b'_')
        })
}

/// Control characters, which the TUI would pass to the terminal.
fn has_control(s: &str) -> bool {
    s.chars().any(char::is_control)
}

/// Arch package names: lowercase alphanumerics and `@._+-`, not starting with `-` or `.`.
pub fn is_package_name(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with(['-', '.'])
        && s.bytes().all(|b| {
            b.is_ascii_lowercase()
                || b.is_ascii_digit()
                || matches!(b, b'@' | b'.' | b'_' | b'+' | b'-')
        })
}

fn is_unit_name(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('-')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'@' | b'.' | b'_' | b'-' | b':'))
}

/// Selected items grouped by category, for display.
pub fn group(selection: &BTreeSet<ItemRef>) -> BTreeMap<&str, Vec<&str>> {
    let mut m: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for r in selection {
        m.entry(r.category.as_str())
            .or_default()
            .push(r.item.as_str());
    }
    m
}

#[cfg(test)]
mod tests;
