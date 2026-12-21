use super::*;

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap()
        .status
        .success();
    assert!(ok, "git {args:?}");
}

const CATALOG: &str = r#"
dotfiles_repo = "https://example.org/dots.git"
dotfiles_root = "dotfiles"
dotfiles_home = "/home/me"

[[category]]
id = "wm"
name = "WM"

[[category.item]]
id = "sway-config"
dotfiles = ["HOME/.config/sway"]
rewrite = [{ file = "HOME/.config/sway/outputs", from = "eDP-1", to = "{monitor}" }]
"#;

#[test]
fn staged_configs_are_fitted_and_keep_their_edits() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("repo");
    let sway = repo.join("dotfiles/HOME/.config/sway");
    std::fs::create_dir_all(&sway).unwrap();
    std::fs::write(sway.join("outputs"), "output eDP-1 scale 1\n").unwrap();
    std::fs::write(
        sway.join("config"),
        "include /home/me/.config/sway/outputs\n",
    )
    .unwrap();
    git(&repo, &["init", "-q"]);
    git(&repo, &["add", "."]);
    git(
        &repo,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-qm",
            "x",
        ],
    );

    let mut catalog = Catalog::parse(CATALOG, "test").unwrap();
    catalog.dotfiles_repo = Some(repo.display().to_string());
    let item = catalog.categories[0].items[0].clone();
    let mut a = Answers::default();
    a.user.name = "you".into();
    let mut hw = Hardware::demo();
    hw.monitors[0].name = "HDMI-A-1".into();
    let mut ctx = Context {
        target: "/mnt".into(),
        machine_id: String::new(),
        root_uuid: String::new(),
        run_dir: tmp.path().join("run").display().to_string(),
        staged: Vec::new(),
    };
    let files = stage(&catalog, &item, &a, &hw, &mut ctx).unwrap();
    let staged = Path::new(&staged_dir(&ctx.run_dir)).join("HOME/.config/sway");
    assert_eq!(files, [staged.join("outputs"), staged.join("config")]);
    assert_eq!(ctx.staged, ["HOME/.config/sway"]);
    assert_eq!(
        std::fs::read_to_string(staged.join("outputs")).unwrap(),
        "output HDMI-A-1 scale 1\n"
    );
    assert_eq!(
        std::fs::read_to_string(staged.join("config")).unwrap(),
        "include /home/you/.config/sway/outputs\n"
    );
    // Opening it again keeps the edits; dropping them forgets the copy.
    std::fs::write(staged.join("outputs"), "edited\n").unwrap();
    stage(&catalog, &item, &a, &hw, &mut ctx).unwrap();
    assert_eq!(
        std::fs::read_to_string(staged.join("outputs")).unwrap(),
        "edited\n"
    );
    assert!(unstage(&item, &mut ctx));
    assert!(ctx.staged.is_empty() && !staged.exists());
    assert!(!unstage(&item, &mut ctx));
}

#[test]
fn items_without_configs_cannot_be_staged() {
    let catalog = Catalog::parse(CATALOG, "test").unwrap();
    let mut item = catalog.categories[0].items[0].clone();
    item.dotfiles.clear();
    let mut ctx = Context {
        target: "/mnt".into(),
        machine_id: String::new(),
        root_uuid: String::new(),
        run_dir: "/nonexistent".into(),
        staged: Vec::new(),
    };
    let e = stage(
        &catalog,
        &item,
        &Answers::default(),
        &Hardware::demo(),
        &mut ctx,
    )
    .unwrap_err()
    .to_string();
    assert!(e.contains("no config files"), "{e}");
}
