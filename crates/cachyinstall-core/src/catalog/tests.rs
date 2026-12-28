use super::*;

const SMALL: &str = r#"
[[category]]
id = "shell"
name = "Shell"
choice = "one"

[[category.item]]
id = "bash"
packages = []
login_shell = "/bin/bash"
selected = true

[[category.item]]
id = "fish"
packages = ["fish"]
login_shell = "/bin/fish"

[[category]]
id = "helper"
name = "Helper"
choice = "one"

[[category.item]]
id = "none"
packages = []
selected = true

[[category.item]]
id = "paru"
aur_helper = "paru"

[[category]]
id = "tools"
name = "Tools"

[[category.item]]
id = "git"
selected = true

[[category.item]]
id = "ufw"
services = ["ufw"]
commands = [["ufw", "default", "deny", "incoming"]]

[[category.item]]
id = "abar"
aur = ["abar-git"]

[[category.item]]
id = "tgrs"
pkgbuilds = [{ repo = "https://example.org/r.git", path = "PKGBUILDs/tgrs" }]
"#;

fn small() -> Catalog {
    Catalog::parse(SMALL, "test").unwrap()
}

fn sel(refs: &[&str]) -> BTreeSet<ItemRef> {
    refs.iter().map(|s| ItemRef::parse(s).unwrap()).collect()
}

#[test]
fn builtin_catalog_is_valid() {
    let c = Catalog::builtin();
    assert!(c.categories.len() > 10);
    // The defaults resolve without problems: the installer starts from them.
    let r = c.resolve(&c.defaults()).unwrap();
    assert!(r.packages.contains("networkmanager"));
    assert_eq!(r.login_shell.as_deref(), Some("/usr/bin/nu"));
    assert_eq!(r.aur_helper, Some(AurHelper::Paru));
}

#[test]
fn builtin_catalog_has_no_gui_by_default() {
    let c = Catalog::builtin();
    let r = c.resolve(&c.defaults()).unwrap();
    for gui in [
        "plasma-desktop",
        "hyprland",
        "firefox",
        "xorg-server",
        "mesa",
        "pavucontrol",
    ] {
        assert!(!r.packages.contains(gui), "{gui} is selected by default");
    }
}

#[test]
fn builtin_catalog_round_trips() {
    let c = Catalog::builtin();
    assert_eq!(Catalog::parse(&c.to_toml(), "again").unwrap(), c);
}

#[test]
fn package_list_defaults_to_the_id() {
    let c = small();
    let git = c.item(&ItemRef::new("tools", "git")).unwrap();
    assert_eq!(git.repo_packages(), ["git"]);
    let abar = c.item(&ItemRef::new("tools", "abar")).unwrap();
    assert!(abar.repo_packages().is_empty());
    let tgrs = c.item(&ItemRef::new("tools", "tgrs")).unwrap();
    assert!(tgrs.repo_packages().is_empty());
}

#[test]
fn resolve_adds_everything_up_in_catalog_order() {
    let c = small();
    let r = c
        .resolve(&sel(&[
            "shell/fish",
            "helper/paru",
            "tools/ufw",
            "tools/abar",
            "tools/tgrs",
        ]))
        .unwrap();
    assert_eq!(
        r.packages.iter().map(String::as_str).collect::<Vec<_>>(),
        ["fish", "paru", "ufw"]
    );
    assert_eq!(
        r.aur.iter().map(String::as_str).collect::<Vec<_>>(),
        ["abar-git"]
    );
    assert_eq!(r.pkgbuilds.len(), 1);
    assert_eq!(r.services, ["ufw"]);
    assert_eq!(r.commands, [["ufw", "default", "deny", "incoming"]]);
    assert_eq!(r.login_shell.as_deref(), Some("/bin/fish"));
    assert_eq!(r.aur_helper, Some(AurHelper::Paru));
}

#[test]
fn resolve_reports_every_problem() {
    let c = small();
    let err = c
        .resolve(&sel(&["shell/bash", "shell/fish", "tools/abar", "nope/x"]))
        .unwrap_err();
    assert_eq!(err.len(), 4, "{err:?}");
    assert!(
        err.iter()
            .any(|e| e.contains("unknown package selection `nope/x`"))
    );
    assert!(
        err.iter()
            .any(|e| e.contains("exactly one item of `shell` (2 picked)"))
    );
    assert!(
        err.iter()
            .any(|e| e.contains("exactly one item of `helper` (0 picked)"))
    );
    assert!(
        err.iter()
            .any(|e| e.contains("AUR packages need an AUR helper: abar-git"))
    );
}

#[test]
fn pkgbuilds_without_helper_are_allowed() {
    // They fall back to makepkg.
    let c = small();
    assert!(
        c.resolve(&sel(&["shell/bash", "helper/none", "tools/tgrs"]))
            .is_ok()
    );
}

#[test]
fn item_ref_parses_and_prints() {
    let r = ItemRef::parse("network/networkmanager").unwrap();
    assert_eq!(r.to_string(), "network/networkmanager");
    for bad in ["", "x", "/x", "x/", "a/b/c"] {
        assert!(ItemRef::parse(bad).is_none(), "{bad}");
    }
}

fn invalid(text: &str) -> String {
    Catalog::parse(text, "test").unwrap_err().to_string()
}

#[test]
fn rejects_broken_catalogs() {
    assert!(invalid("").contains("no categories"));
    assert!(
        invalid("[[category]]\nid = \"A\"\nname = \"a\"\n[[category.item]]\nid = \"x\"")
            .contains("category id `A`")
    );
    assert!(invalid("[[category]]\nid = \"a\"\nname = \"a\"").contains("has no items"));
    let dup = "[[category]]\nid = \"a\"\nname = \"a\"\n[[category.item]]\nid = \"x\"\n[[category.item]]\nid = \"x\"";
    assert!(invalid(dup).contains("duplicate item `a/x`"));
    let one =
        "[[category]]\nid = \"a\"\nname = \"a\"\nchoice = \"one\"\n[[category.item]]\nid = \"x\"";
    assert!(invalid(one).contains("exactly one must be `selected` (0 are)"));
    let path = "[[category]]\nid = \"a\"\nname = \"a\"\n[[category.item]]\nid = \"x\"\npkgbuilds = [{ repo = \"https://h/r\", path = \"../etc\" }]";
    assert!(invalid(path).contains("must be relative"));
    let http = "[[category]]\nid = \"a\"\nname = \"a\"\n[[category.item]]\nid = \"x\"\npkgbuilds = [{ repo = \"http://h/r\", path = \"p\" }]";
    assert!(invalid(http).contains("https://"));
    let pkg = "[[category]]\nid = \"a\"\nname = \"a\"\n[[category.item]]\nid = \"x\"\npackages = [\"-rf\"]";
    assert!(invalid(pkg).contains("invalid package name `-rf`"));
    let unit = "[[category]]\nid = \"a\"\nname = \"a\"\n[[category.item]]\nid = \"x\"\nservices = [\"a b\"]";
    assert!(invalid(unit).contains("invalid unit name"));
    let cmd =
        "[[category]]\nid = \"a\"\nname = \"a\"\n[[category.item]]\nid = \"x\"\ncommands = [[]]";
    assert!(invalid(cmd).contains("empty command"));
    let shell = "[[category]]\nid = \"a\"\nname = \"a\"\n[[category.item]]\nid = \"x\"\nlogin_shell = \"fish\"";
    assert!(invalid(shell).contains("absolute path"));
}

#[test]
fn unknown_keys_are_errors_that_name_the_key() {
    let e =
        invalid("[[category]]\nid = \"a\"\nname = \"a\"\nfoo = 1\n[[category.item]]\nid = \"x\"");
    assert!(e.contains("foo"), "{e}");
    assert!(e.starts_with("cannot parse test:"), "{e}");
}

#[test]
fn package_names() {
    for ok in [
        "git",
        "linux-cachyos",
        "gst-plugins-base",
        "lib32-glibc",
        "python3.12",
        "c++utilities",
        "foo@bar",
    ] {
        assert!(is_package_name(ok), "{ok}");
    }
    for bad in ["", "-x", ".x", "Git", "a b", "a;b", "a/b"] {
        assert!(!is_package_name(bad), "{bad}");
    }
}

#[test]
fn control_characters_in_shown_text_are_refused() {
    // Used to be accepted, and the TUI drew them: an escape sequence in a description
    // reached the terminal (title, colours).
    let toml = "[[category]]\nid = \"x\"\nname = \"X\"\n[[category.item]]\nid = \"htop\"\ndescription = \"a\\u001b]0;pwned\\u0007\"\n";
    let e = Catalog::parse(toml, "catalog").unwrap_err().to_string();
    assert!(
        e.contains("item `x/htop`: name and description can't contain control characters"),
        "{e}"
    );
    let toml =
        "[[category]]\nid = \"x\"\nname = \"X\\u001b[31m\"\n[[category.item]]\nid = \"htop\"\n";
    let e = Catalog::parse(toml, "catalog").unwrap_err().to_string();
    assert!(e.contains("category `x`"), "{e}");
}

const REQUIRES: &str = r#"
[[category]]
id = "login"
name = "Login shell"
choice = "one"

[[category.item]]
id = "bash"
packages = []
selected = true

[[category.item]]
id = "fish"
packages = []
login_shell = "/bin/fish"
requires = ["shells/fish"]

[[category]]
id = "shells"
name = "Shells"

[[category.item]]
id = "fish"

[[category]]
id = "editors"
name = "Editors"

[[category.item]]
id = "helix"

[[category.item]]
id = "helix-config"
packages = []
requires = ["editors/helix", "login/fish"]
"#;

#[test]
fn requirements_are_added_and_dependents_found() {
    let c = Catalog::parse(REQUIRES, "test").unwrap();
    // A requirement in a single-choice category becomes its choice.
    let all = c.with_requirements(&sel(&["login/bash", "editors/helix-config"]));
    assert!(all.contains(&ItemRef::new("login", "fish")));
    assert!(!all.contains(&ItemRef::new("login", "bash")));
    let text = REQUIRES.replace(r#", "login/fish"]"#, "]");
    let c = Catalog::parse(&text, "test").unwrap();
    let picked = sel(&["login/fish", "editors/helix-config"]);
    let all = c.with_requirements(&picked);
    assert!(all.contains(&ItemRef::new("shells", "fish")));
    assert!(all.contains(&ItemRef::new("editors", "helix")));
    let r = c.resolve(&picked).unwrap();
    assert!(r.packages.contains("fish") && r.packages.contains("helix"));
    assert_eq!(r.login_shell.as_deref(), Some("/bin/fish"));
    let deps = c.dependents(&all, &ItemRef::new("shells", "fish"));
    assert_eq!(deps, sel(&["login/fish"]));
    let deps = c.dependents(&all, &ItemRef::new("editors", "helix"));
    assert_eq!(deps, sel(&["editors/helix-config"]));
}

#[test]
fn broken_requirements_are_refused() {
    for (req, msg) in [
        ("nope/x", "not in the catalog"),
        ("editors/helix-config", "requires itself"),
        ("bad", "not in the catalog"),
    ] {
        let text = REQUIRES.replace(
            r#"["editors/helix", "login/fish"]"#,
            &format!("[\"{req}\"]"),
        );
        let e = Catalog::parse(&text, "test").unwrap_err().to_string();
        assert!(e.contains(msg), "{req}: {e}");
    }
}

#[test]
fn dotfiles_need_a_repo_and_safe_paths() {
    let base = r#"
dotfiles_repo = "https://example.org/dots.git"
dotfiles_root = "dotfiles"

[[category]]
id = "editors"
name = "Editors"

[[category.item]]
id = "helix"

[[category.item]]
id = "helix-config"
requires = ["editors/helix"]
dotfiles = ["HOME/.config/helix", "etc/helix"]
"#;
    let c = Catalog::parse(base, "test").unwrap();
    let item = c.item(&ItemRef::new("editors", "helix-config")).unwrap();
    // Dotfiles alone install no package named after the item.
    assert!(item.repo_packages().is_empty());
    let r = c.resolve(&sel(&["editors/helix-config"])).unwrap();
    assert_eq!(r.dotfiles, ["HOME/.config/helix", "etc/helix"]);
    assert_eq!(
        r.dotfiles_source,
        Some(("https://example.org/dots.git".into(), "dotfiles".into()))
    );
    assert!(r.packages.contains("helix"));
    // Nothing picked with dotfiles: no source.
    assert_eq!(
        c.resolve(&sel(&["editors/helix"])).unwrap().dotfiles_source,
        None
    );
    for (from, to, msg) in [
        ("HOME/.config/helix\"", "../x\"", "relative path inside"),
        ("HOME/.config/helix\"", "/etc/x\"", "relative path inside"),
        ("HOME/.config/helix\"", "HOME\"", "relative path inside"),
        ("https://example.org", "http://example.org", "https://"),
        (
            "dotfiles_root = \"dotfiles\"",
            "dotfiles_root = \"../x\"",
            "dotfiles_root",
        ),
        (
            "dotfiles_repo = \"https://example.org/dots.git\"",
            "",
            "no dotfiles_repo",
        ),
    ] {
        let e = Catalog::parse(&base.replace(from, to), "test")
            .unwrap_err()
            .to_string();
        assert!(e.contains(msg), "{to}: {e}");
    }
}

#[test]
fn paru_repos_resolve_and_validate() {
    let text = r#"
[[category]]
id = "x"
name = "X"

[[category.item]]
id = "repos"
paru_repos = [
    { name = "my-aur", url = "https://example.org/r.git", path = "aur", skip_review = true },
    { name = "my-root", url = "https://example.org/root.git" },
]

[[category.item]]
id = "plain"
"#;
    let c = Catalog::parse(text, "test").unwrap();
    let r = c.resolve(&sel(&["x/repos"])).unwrap();
    assert!(
        r.packages.is_empty(),
        "paru_repos-only item must not add itself as repo pkg"
    );
    assert_eq!(r.paru_repos.len(), 2);
    assert_eq!(r.paru_repos[0].name, "my-aur");
    assert_eq!(r.paru_repos[0].path, "aur");
    assert!(r.paru_repos[0].skip_review);
    assert_eq!(r.paru_repos[1].path, "");
    assert!(!r.paru_repos[1].skip_review);
    assert!(c.resolve(&sel(&["x/plain"])).unwrap().paru_repos.is_empty());

    let e = Catalog::parse(&text.replace("name = \"my-aur\"", "name = \"My Aur\""), "t")
        .unwrap_err()
        .to_string();
    assert!(e.contains("paru_repo name"), "{e}");
    let e = Catalog::parse(
        &text.replace(
            "url = \"https://example.org/r.git\"",
            "url = \"http://example.org/r.git\"",
        ),
        "t",
    )
    .unwrap_err()
    .to_string();
    assert!(e.contains("paru_repo url"), "{e}");
    let e = Catalog::parse(&text.replace("path = \"aur\"", "path = \"../x\""), "t")
        .unwrap_err()
        .to_string();
    assert!(e.contains("paru_repo path"), "{e}");

    // Built-in catalog has gigas-aur on by default under aur-helper.
    let builtin = Catalog::builtin();
    let def = builtin.resolve(&builtin.defaults()).unwrap();
    let names: Vec<&str> = def.paru_repos.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["gigas-aur", "gigas-private"]);
}

#[test]
fn sub_items_nest_under_the_item_they_require() {
    let c = Catalog::parse(
        r#"
[[category]]
id = "s"
name = "S"
[[category.item]]
id = "nu"
[[category.item]]
id = "nu-config"
requires = ["s/nu"]
[[category.item]]
id = "nu-scripts"
requires = ["s/nu"]
[[category.item]]
id = "other"
[[category.item]]
id = "late"
requires = ["s/nu"]
"#,
        "t",
    )
    .unwrap();
    let cat = &c.categories[0];
    let subs: Vec<bool> = (0..cat.items.len()).map(|i| cat.is_sub_item(i)).collect();
    assert_eq!(subs, [false, true, true, false, false]);
    let nu = Catalog::builtin();
    let shells = nu.category("shells").unwrap();
    let i = shells
        .items
        .iter()
        .position(|i| i.id == "nushell-scripts")
        .unwrap();
    assert!(shells.is_sub_item(i));
}

#[test]
fn every_builtin_item_says_why_it_is_on_or_off() {
    let c = Catalog::builtin();
    let missing: Vec<String> = c
        .categories
        .iter()
        .flat_map(|cat| cat.items.iter().map(move |i| (cat, i)))
        .filter(|(_, i)| i.why.is_empty() || i.description.is_empty())
        .map(|(cat, i)| format!("{}/{}", cat.id, i.id))
        .collect();
    assert!(missing.is_empty(), "{missing:?}");
    // What supersedes an item in its own category sits right above it (or its add-ons).
    for cat in &c.categories {
        for (i, item) in cat.items.iter().enumerate() {
            if item
                .superseded_by
                .iter()
                .any(|s| s.starts_with(&format!("{}/", cat.id)))
            {
                assert!(
                    cat.is_sub_item(i),
                    "{}/{} isn't under what supersedes it",
                    cat.id,
                    item.id
                );
            }
        }
    }
}

#[test]
fn rewrites_stay_inside_their_dotfiles_and_use_known_placeholders() {
    let base = r#"
dotfiles_repo = "https://example.org/dots.git"
dotfiles_home = "/home/me"

[[category]]
id = "wm"
name = "WM"

[[category.item]]
id = "sway-config"
dotfiles = ["HOME/.config/sway"]
rewrite = [{ file = "HOME/.config/sway/outputs", from = "eDP-1", to = "{monitor}" }]
"#;
    let c = Catalog::parse(base, "test").unwrap();
    let r = c.resolve(&sel(&["wm/sway-config"])).unwrap();
    assert_eq!(r.rewrites.len(), 1);
    assert_eq!(r.dotfiles_home, "/home/me");
    for (from, to, msg) in [
        (
            "{monitor}",
            "{monitor3}",
            "unknown placeholder `{monitor3}`",
        ),
        ("{monitor}", "{monitor", "unknown placeholder `{monitor`"),
        (
            "HOME/.config/sway/outputs",
            "HOME/.config/swayfx",
            "isn't inside",
        ),
        ("from = \"eDP-1\"", "from = \"\"", "empty `from`"),
    ] {
        let e = invalid(&base.replace(from, to));
        assert!(e.contains(msg), "{to}: {e}");
    }
}

#[test]
fn no_builtin_item_installs_an_always_installed_package() {
    let c = Catalog::builtin();
    let base: Vec<&str> = crate::pacman::BASE.iter().map(|(p, _)| *p).collect();
    let dupes: Vec<String> = c
        .categories
        .iter()
        .flat_map(|cat| cat.items.iter().map(move |i| (cat, i)))
        .filter(|(_, i)| {
            i.repo_packages().iter().any(|p| base.contains(p)) || i.superseded_by.contains(&i.id)
        })
        .map(|(cat, i)| format!("{}/{}", cat.id, i.id))
        .collect();
    assert!(dupes.is_empty(), "{dupes:?}");
}

#[test]
fn a_picked_meta_package_installs_its_members_as_dependencies() {
    let c = Catalog::parse(
        r#"
[[category]]
id = "de"
name = "DE"

[[category.item]]
id = "de-meta"
members = ["shell", "files"]

[[category.item]]
id = "shell"
services = ["shell.service"]

[[category.item]]
id = "files"
"#,
        "test",
    )
    .unwrap();
    let de = c.category("de").unwrap();
    assert!(de.is_sub_item(1) && de.is_sub_item(2));
    let r = c
        .resolve(&sel(&["de/de-meta", "de/shell", "de/files"]))
        .unwrap();
    assert_eq!(r.packages, BTreeSet::from(["de-meta".to_owned()]));
    assert_eq!(r.services, ["shell.service"]);
    // Without the meta, members are packages of their own.
    let r = c.resolve(&sel(&["de/shell"])).unwrap();
    assert_eq!(r.packages, BTreeSet::from(["shell".to_owned()]));
    // Members must be other items of the category.
    let bad = r#"
[[category]]
id = "de"
name = "DE"

[[category.item]]
id = "de-meta"
members = ["nope"]
"#;
    let e = Catalog::parse(bad, "test").unwrap_err().to_string();
    assert!(
        e.contains("member `nope` isn't another item of `de`"),
        "{e}"
    );
}

#[test]
fn builtin_items_are_sorted_by_name() {
    // In pick-any categories: meta packages first, then by name; sub-items stay under
    // their item. Pick-one categories keep their order (the default first).
    let c = Catalog::builtin();
    for cat in c.categories.iter().filter(|c| c.choice == Choice::Many) {
        let top: Vec<(bool, String)> = cat
            .items
            .iter()
            .enumerate()
            .filter(|(i, _)| !cat.is_sub_item(*i))
            .map(|(_, it)| (it.members.is_empty(), it.display_name().to_lowercase()))
            .collect();
        let mut sorted = top.clone();
        sorted.sort();
        assert_eq!(top, sorted, "{}", cat.id);
    }
}

#[test]
fn tuigreet_starts_the_login_shell_without_a_desktop() {
    // Without --cmd, and no session files (no desktop), tuigreet says "No command
    // configured" and nobody can log in. '$SHELL' stays literal for the greeter's own sh,
    // so greetd expands it to the user's shell.
    let c = Catalog::builtin();
    let item = c
        .item(&ItemRef::new("display-manager", "tuigreet"))
        .unwrap();
    let cmd = item.commands[0].last().unwrap();
    assert!(cmd.starts_with("tuigreet "), "{cmd}");
    assert!(cmd.contains("--cmd '$SHELL'"), "{cmd}");
}

#[test]
fn networkmanager_uses_iwd_for_wifi_by_default() {
    // iwd replaces wpa_supplicant by default; NetworkManager only uses it with
    // wifi.backend=iwd, so the backend item is picked along with both.
    let c = Catalog::builtin();
    let defaults = c.defaults();
    assert!(defaults.contains(&ItemRef::new("network", "iwd")));
    assert!(!defaults.contains(&ItemRef::new("network", "wpa_supplicant")));
    let r = c.resolve(&defaults).unwrap();
    assert!(r.packages.contains("iwd"));
    let backend = c
        .item(&ItemRef::new("network", "networkmanager-iwd"))
        .unwrap();
    assert!(backend.repo_packages().is_empty());
    let cmd = backend.commands[0].join(" ");
    assert!(cmd.contains("wifi.backend=iwd"), "{cmd}");
    assert!(cmd.contains("/etc/NetworkManager/conf.d/"), "{cmd}");
    assert!(r.commands.iter().any(|c| c.join(" ") == cmd));
}

/// The item `cat/id` of the built-in catalog.
fn builtin_item(c: &Catalog, cat: &str, id: &str) -> Option<Item> {
    c.categories
        .iter()
        .find(|c| c.id == cat)?
        .items
        .iter()
        .find(|i| i.id == id)
        .cloned()
}

#[test]
fn way_family_replaces_wayshot_and_waysip() {
    let c = Catalog::builtin();
    for gone in [
        "wayshot",
        "waysip",
        "wayshot-experimental",
        "wayshot-experimental-git",
        "waysip-experimental",
        "waysip-experimental-git",
    ] {
        assert!(builtin_item(&c, "desktop-utils", gone).is_none(), "{gone}");
    }
    let mut ids = vec!["waysip-ng".to_owned(), "waysip-ng-git".to_owned()];
    for base in ["wayshot-ng", "waypicker", "wayfreeze", "waycast"] {
        for suffix in ["", "-git", "-kwin", "-kwin-git"] {
            ids.push(format!("{base}{suffix}"));
        }
    }
    for id in &ids {
        let item = builtin_item(&c, "desktop-utils", id).unwrap_or_else(|| panic!("{id}"));
        assert_eq!(item.aur, std::slice::from_ref(id), "{id}");
        // AUR's own waycast and wayfreeze are other programs: only gigas-aur has these.
        assert!(
            item.requires.contains(&"aur-helper/gigas-aur".to_owned()),
            "{id} doesn't require gigas-aur"
        );
    }
    let config = builtin_item(&c, "desktop-utils", "wayshot-config").expect("wayshot config");
    assert_eq!(
        config.requires_any,
        vec![vec![
            "desktop-utils/wayshot-ng",
            "desktop-utils/wayshot-ng-git",
            "desktop-utils/wayshot-ng-kwin",
            "desktop-utils/wayshot-ng-kwin-git",
        ]]
    );
}

#[test]
fn gigas_portal_config_replaces_termfilechooser() {
    let c = Catalog::builtin();
    for gone in [
        "xdg-desktop-portal-termfilechooser",
        "termfilechooser-config",
    ] {
        assert!(builtin_item(&c, "portals", gone).is_none(), "{gone}");
    }
    let config =
        builtin_item(&c, "portals", "xdg-desktop-portal-gigas-config").expect("gigas config");
    assert_eq!(
        config.requires_any,
        vec![vec![
            "portals/xdg-desktop-portal-gigas",
            "portals/xdg-desktop-portal-gigas-git",
        ]]
    );
    assert_eq!(config.dotfiles, ["HOME/.config/xdg-desktop-portal-gigas"]);
    assert!(!config.selected);
}

#[test]
fn ai_category_has_agents_and_local_models() {
    let c = Catalog::builtin();
    assert!(builtin_item(&c, "devtools", "claude-code").is_none());
    let ai = c.categories.iter().find(|c| c.id == "ai").expect("ai");
    let picked: Vec<&str> = ai
        .items
        .iter()
        .filter(|i| i.selected)
        .map(|i| i.id.as_str())
        .collect();
    assert_eq!(picked, ["claude-code"]);
    assert!(builtin_item(&c, "ai", "gemini-cli").is_none());
    assert!(builtin_item(&c, "ai", "comfyui").is_none());
    let codex = builtin_item(&c, "ai", "openai-codex").expect("openai-codex");
    assert_eq!(codex.display_name(), "codex (openai-codex)");
    for id in [
        "airi-bin",
        "antigravity-cli",
        "espeak-ng",
        "openai-codex",
        "opencode",
        "piper-tts",
        "llama-cpp",
        "python-huggingface-hub",
        "whisper-cpp",
    ] {
        assert!(builtin_item(&c, "ai", id).is_some(), "{id}");
    }
    for backend in ["ollama-cuda", "ollama-rocm", "ollama-vulkan"] {
        let i = ai
            .items
            .iter()
            .position(|i| i.id == backend)
            .expect(backend);
        assert_eq!(ai.items[i].requires, ["ai/ollama"]);
        assert!(ai.is_sub_item(i), "{backend} isn't drawn under ollama");
    }
}

#[test]
fn oo7_and_gnome_keyring_conflict() {
    // Both serve org.freedesktop.secrets.
    let c = Catalog::builtin();
    assert!(
        c.conflicts_of(&ItemRef::new("keyring", "gnome-keyring"))
            .contains(&ItemRef::new("keyring", "oo7"))
    );
}

#[test]
fn the_paru_fork_is_a_conflicting_peer_of_paru() {
    let c = Catalog::builtin();
    let cat = c.categories.iter().find(|c| c.id == "aur-helper").unwrap();
    assert!(
        builtin_item(&c, "aur-helper", "paru-fork-git").is_none(),
        "paru-fork-git was removed"
    );
    let i = cat
        .items
        .iter()
        .position(|i| i.id == "paru-fork")
        .expect("paru-fork");
    let item = &cat.items[i];
    assert!(item.requires.is_empty());
    assert!(!cat.is_sub_item(i), "paru-fork is a peer, not a sub-item");
    assert!(!item.selected);
    assert_eq!(item.pkgbuilds.len(), 1);
    assert_eq!(item.pkgbuilds[0].path, "private/paru");
    assert_eq!(item.aur_helper, Some(AurHelper::Paru));
    assert!(
        c.conflicts_of(&ItemRef::new("aur-helper", "paru"))
            .contains(&ItemRef::new("aur-helper", "paru-fork"))
    );
}

#[test]
fn git_variants_conflict_and_alacritty_kitty_is_a_peer() {
    let c = Catalog::builtin();
    // Every <base> / <base>-git pair in pick-any categories conflicts.
    for cat in c.categories.iter().filter(|cat| cat.choice == Choice::Many) {
        for item in &cat.items {
            if let Some(base) = item.id.strip_suffix("-git")
                && cat.items.iter().any(|x| x.id == base)
            {
                let a = ItemRef::new(&cat.id, base);
                let b = ItemRef::new(&cat.id, &item.id);
                assert!(
                    c.conflicts_of(&a).contains(&b),
                    "{a} must conflict with {b}"
                );
            }
        }
    }
    // alacritty-kitty is a peer of alacritty, not a sub-item.
    let terms = c.category("terminals").expect("terminals");
    let kitty_idx = terms
        .items
        .iter()
        .position(|i| i.id == "alacritty-kitty")
        .expect("alacritty-kitty");
    assert!(!terms.is_sub_item(kitty_idx));
    assert!(terms.items[kitty_idx].superseded_by.is_empty());
    assert!(
        c.conflicts_of(&ItemRef::new("terminals", "alacritty"))
            .contains(&ItemRef::new("terminals", "alacritty-kitty"))
    );
    // makepkg-config lives in Package management, not Devtools.
    assert!(builtin_item(&c, "packaging", "makepkg-config").is_some());
    assert!(builtin_item(&c, "devtools", "makepkg-config").is_none());
}

/// Packages only gigas-aur has: missing from the AUR, or the AUR's package of that name
/// is another program (mitos, concord-git, thorium-browser-bin, waycast, wayfreeze).
const GIGAS_AUR_ONLY: &[&str] = &[
    "abar",
    "askr",
    "askr-git",
    "calendar-tui",
    "carboxyl",
    "cheevo",
    "cheevo-git",
    "concord-git",
    "concord-streaming",
    "concord-streaming-git",
    "diskonaut-ng",
    "gaki",
    "gameconqueror-rs",
    "gameconqueror-rs-git",
    "imgvwr",
    "isocast",
    "isocast-bin",
    "lootrs",
    "mitos",
    "mitos-git",
    "netman",
    "notred",
    "pavuc",
    "poshanka",
    "ratgreet",
    "rrmj",
    "rrmj-bevy",
    "rrmj-git",
    "scanmem-rs",
    "sruman",
    "tgrs",
    "tgrs-egui",
    "tgrs-git",
    "tgrs-gpui",
    "tgrs-rune",
    "tgrs-xilem",
    "thorium-browser-bin",
    "tofi-rs",
    "trayd",
    "wau",
    "waycast",
    "wayfreeze",
    "xdg-desktop-portal-gigas",
    "xdg-desktop-portal-gigas-git",
];

#[test]
fn gigas_aur_only_packages_require_the_gigas_aur_repos() {
    let c = Catalog::builtin();
    let mut seen = Vec::new();
    for cat in &c.categories {
        for item in &cat.items {
            for pkg in item
                .aur
                .iter()
                .filter(|p| GIGAS_AUR_ONLY.contains(&p.as_str()))
            {
                seen.push(pkg.clone());
                assert!(
                    item.requires.contains(&"aur-helper/gigas-aur".to_owned()),
                    "{}/{} installs {pkg} without the gigas-aur repos",
                    cat.id,
                    item.id
                );
            }
        }
    }
    for pkg in GIGAS_AUR_ONLY {
        assert!(seen.iter().any(|s| s == pkg), "no item installs {pkg}");
    }
}

#[test]
fn moved_gigas_aur_packages_go_by_their_names() {
    let c = Catalog::builtin();
    // No PKGBUILD left in a gigas-aur folder it moved out of.
    for (cat, id) in [
        ("social", "concord-client"),
        ("gaming", "dwproton-slim-bin"),
    ] {
        assert!(builtin_item(&c, cat, id).is_none(), "{cat}/{id}");
    }
    for (cat, id) in [
        ("editors", "mitos"),
        ("editors", "mitos-git"),
        ("social", "concord"),
        ("social", "concord-git"),
        ("social", "concord-streaming"),
        ("social", "concord-streaming-git"),
        ("social", "tgrs"),
        ("social", "tgrs-git"),
        ("gaming", "dwproton-bin"),
        ("browsers", "carboxyl"),
        ("browsers", "ladybird"),
        ("browsers", "ladybird-git"),
        ("browsers", "ladybird-bin"),
        ("browsers", "thorium-browser-bin"),
    ] {
        let item = builtin_item(&c, cat, id).unwrap_or_else(|| panic!("{cat}/{id}"));
        assert_eq!(item.aur, std::slice::from_ref(&item.id), "{cat}/{id}");
        assert!(item.pkgbuilds.is_empty(), "{cat}/{id}");
    }
    for kernel in ["linux-cachyos-bcachefs", "linux-cachyos-bcachefs-nvidia"] {
        let item = builtin_item(&c, "kernel-source", kernel).expect(kernel);
        assert_eq!(item.pkgbuilds[0].path, format!("aur/{kernel}"));
    }
    let frozen = builtin_item(&c, "gaming", "steam-frozen").expect("steam-frozen");
    assert_eq!(frozen.pkgbuilds[0].path, "private/steam-frozen");
    let concord = builtin_item(&c, "social", "concord-config").expect("concord config");
    assert_eq!(
        concord.requires_any,
        vec![vec![
            "social/concord",
            "social/concord-git",
            "social/concord-streaming",
            "social/concord-streaming-git",
        ]]
    );
}

#[test]
fn conflicts_and_requires_any_validate_and_resolve() {
    let raw = r#"
[[category]]
id = "tools"
name = "Tools"

[[category.item]]
id = "foo"

[[category.item]]
id = "foo-git"
conflicts = ["tools/foo"]

[[category.item]]
id = "foo-config"
requires_any = [["tools/foo", "tools/foo-git"]]
"#;
    let c = Catalog::parse(raw, "test").expect("valid catalog");
    let foo = ItemRef::new("tools", "foo");
    let foo_git = ItemRef::new("tools", "foo-git");
    let cfg = ItemRef::new("tools", "foo-config");

    // Symmetry: foo conflicts with foo-git even though only foo-git declared it.
    assert!(c.conflicts_of(&foo).contains(&foo_git));
    assert!(c.conflicts_of(&foo_git).contains(&foo));

    // Picking foo-config picks the first alternative (foo).
    let with_req = c.with_requirements(&BTreeSet::from([cfg.clone()]));
    assert!(with_req.contains(&foo));
    assert!(!with_req.contains(&foo_git));

    // Picking foo-config when foo-git is already picked keeps foo-git (doesn't pull foo).
    let with_git = c.with_requirements(&BTreeSet::from([foo_git.clone(), cfg.clone()]));
    assert!(with_git.contains(&foo_git));
    assert!(!with_git.contains(&foo));
    assert!(c.resolve(&with_git).is_ok());

    // Dependents: removing foo while foo-git is also present keeps foo-config.
    let both = BTreeSet::from([foo.clone(), foo_git.clone(), cfg.clone()]);
    assert!(!c.dependents(&both, &foo).contains(&cfg));
    // Removing foo when it's the only alternative drops foo-config.
    let only_foo = BTreeSet::from([foo.clone(), cfg.clone()]);
    assert!(c.dependents(&only_foo, &foo).contains(&cfg));

    // Resolving both conflicting items reports a problem.
    let err = c
        .resolve(&BTreeSet::from([foo.clone(), foo_git.clone()]))
        .unwrap_err();
    assert!(
        err.iter().any(|p| p.contains("tools/foo")
            && p.contains("conflicts with")
            && p.contains("tools/foo-git")),
        "{err:?}"
    );
}

#[test]
fn mitos_waysip_yazi_and_per_hypr_component_configs() {
    let c = Catalog::builtin();
    let mitos = builtin_item(&c, "editors", "mitos-config").expect("mitos-config");
    assert_eq!(mitos.dotfiles, ["HOME/.config/mitos"]);
    assert_eq!(
        mitos.requires_any,
        vec![vec!["editors/mitos", "editors/mitos-git"]]
    );

    let waysip = builtin_item(&c, "desktop-utils", "waysip-config").expect("waysip-config");
    assert_eq!(waysip.dotfiles, ["HOME/.config/waysip"]);
    assert_eq!(
        waysip.requires_any,
        vec![vec![
            "desktop-utils/waysip-ng",
            "desktop-utils/waysip-ng-git"
        ]]
    );

    let yazi_cfg = builtin_item(&c, "file-managers", "yazi-config").expect("yazi-config");
    let yazi_plg = builtin_item(&c, "file-managers", "yazi-plugins").expect("yazi-plugins");
    assert!(
        !yazi_cfg
            .dotfiles
            .iter()
            .any(|d| d.ends_with("package.toml"))
    );
    assert_eq!(yazi_plg.dotfiles, ["HOME/.config/yazi/package.toml"]);
    assert_eq!(yazi_plg.user_commands, vec![vec!["ya", "pkg", "install"]]);

    // Per-component Hyprland configs sit under their own programs.
    for (cat, id, req) in [
        ("hyprland", "hyprland-config", "hyprland/hyprland"),
        ("hyprland", "hyprpaper-config", "hyprland/hyprpaper"),
        (
            "hyprland",
            "hyprland-qt-support-config",
            "hyprland/hyprland-qt-support",
        ),
        ("lockers", "hyprlock-config", "lockers/hyprlock"),
        ("idle", "hypridle-config", "idle/hypridle"),
        (
            "portals",
            "xdg-desktop-portal-hyprland-config",
            "portals/xdg-desktop-portal-hyprland",
        ),
    ] {
        let item = builtin_item(&c, cat, id).unwrap_or_else(|| panic!("{cat}/{id}"));
        assert_eq!(item.requires, [req], "{cat}/{id}");
    }
}

#[test]
fn gaming_catalog_has_no_fuzzylite_git() {
    let c = Catalog::builtin();
    assert!(builtin_item(&c, "gaming", "vcmi").is_some());
    assert!(builtin_item(&c, "gaming", "fuzzylite-git").is_none());
}

#[test]
fn gameconqueror_rs_and_scanmem_rs_are_separate_and_conflict_with_scanmem() {
    let c = Catalog::builtin();
    let scanmem = ItemRef::new("gaming", "scanmem");
    let scanmem_rs = ItemRef::new("gaming", "scanmem-rs");
    let scanmem_rs_git = ItemRef::new("gaming", "scanmem-rs-git");
    let gc = ItemRef::new("gaming", "gameconqueror-rs");
    let gc_git = ItemRef::new("gaming", "gameconqueror-rs-git");

    for id in ["gameconqueror-rs", "gameconqueror-rs-git"] {
        let item = builtin_item(&c, "gaming", id).unwrap_or_else(|| panic!("gaming/{id}"));
        assert_eq!(item.aur, [id]);
        assert_eq!(item.requires, ["aur-helper/gigas-aur"]);
        assert!(!item.selected);
    }

    // Release and -git variants conflict with each other and with official scanmem.
    assert!(c.conflicts_of(&gc).contains(&gc_git));
    for rust_pkg in [&gc, &gc_git, &scanmem_rs, &scanmem_rs_git] {
        assert!(
            c.conflicts_of(&scanmem).contains(rust_pkg),
            "gaming/scanmem must conflict with {rust_pkg}"
        );
    }

    // CLI (scanmem-rs) and TUI (gameconqueror-rs) are separate packages and can coexist.
    assert!(!c.conflicts_of(&scanmem_rs).contains(&gc));
    assert!(!c.conflicts_of(&scanmem_rs_git).contains(&gc_git));
    let mut picks = c.defaults();
    picks.insert(scanmem_rs);
    picks.insert(gc);
    assert!(c.resolve(&picks).is_ok());
}

#[test]
fn askr_rrmj_tgrs_frontends_and_isocast_catalog_items_and_conflicts() {
    let c = Catalog::builtin();

    // Polkit agents: askr and askr-git conflict with each other.
    let askr = ItemRef::new("polkit-agents", "askr");
    let askr_git = ItemRef::new("polkit-agents", "askr-git");
    assert!(c.conflicts_of(&askr).contains(&askr_git));

    // Boot splash: bootvine and plymouth both draw on the boot console.
    let bootvine = ItemRef::new("plymouth", "bootvine");
    let plymouth = ItemRef::new("plymouth", "plymouth");
    assert!(c.conflicts_of(&bootvine).contains(&plymouth));

    // Gaming: cheevo and cheevo-git conflict with each other.
    let cheevo = ItemRef::new("gaming", "cheevo");
    let cheevo_git = ItemRef::new("gaming", "cheevo-git");
    assert!(c.conflicts_of(&cheevo).contains(&cheevo_git));

    // Gaming: rrmj + rrmj-bevy coexist, both conflict with rrmj-git.
    let rrmj = ItemRef::new("gaming", "rrmj");
    let rrmj_bevy = ItemRef::new("gaming", "rrmj-bevy");
    let rrmj_git = ItemRef::new("gaming", "rrmj-git");
    assert!(!c.conflicts_of(&rrmj).contains(&rrmj_bevy));
    assert!(c.conflicts_of(&rrmj_git).contains(&rrmj));
    assert!(c.conflicts_of(&rrmj_git).contains(&rrmj_bevy));

    // Social: tgrs GUI frontends coexist with tgrs, all conflict with tgrs-git, and tgrs-config accepts all.
    let tgrs_git = ItemRef::new("social", "tgrs-git");
    let tgrs_frontends = [
        ItemRef::new("social", "tgrs"),
        ItemRef::new("social", "tgrs-egui"),
        ItemRef::new("social", "tgrs-gpui"),
        ItemRef::new("social", "tgrs-rune"),
        ItemRef::new("social", "tgrs-xilem"),
    ];
    for frontend in &tgrs_frontends {
        assert!(c.conflicts_of(&tgrs_git).contains(frontend));
    }
    assert!(
        !c.conflicts_of(&tgrs_frontends[0])
            .contains(&tgrs_frontends[3])
    );
    let tgrs_cfg = builtin_item(&c, "social", "tgrs-config").expect("tgrs-config");
    assert_eq!(tgrs_cfg.requires_any[0].len(), 6);

    // Media: isocast and isocast-bin live alongside obs-studio and conflict with each other.
    let isocast = ItemRef::new("media", "isocast");
    let isocast_bin = ItemRef::new("media", "isocast-bin");
    assert!(builtin_item(&c, "media", "obs-studio").is_some());
    assert!(c.conflicts_of(&isocast).contains(&isocast_bin));
}
