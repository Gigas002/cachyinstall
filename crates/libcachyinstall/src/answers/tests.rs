use super::*;

fn valid() -> Answers {
    let mut a = Answers::default();
    a.user.name = "gigas".into();
    a.user.password = Secret::new("pw");
    a.disk = Layout::Wipe {
        disk: Member::new("/dev/sda"),
        esp_size_mib: 2048,
        extra: Vec::new(),
    };
    a
}

fn problems(a: &Answers) -> Vec<String> {
    a.problems(&Catalog::builtin(), &Hardware::demo())
}

fn has(p: &[String], s: &str) {
    assert!(p.iter().any(|x| x.contains(s)), "missing `{s}` in {p:#?}");
}

#[test]
fn valid_answers_have_no_problems() {
    assert_eq!(problems(&valid()), Vec::<String>::new());
}

#[test]
fn toml_round_trip_drops_passwords() {
    let mut a = valid();
    a.user.password_hash = Some("$6$salt$hash".into());
    a.bcachefs.passphrase = Secret::new("secret");
    let t = a.to_toml();
    assert!(!t.contains("pw\""), "{t}");
    assert!(!t.contains("secret"), "{t}");
    assert!(t.contains("$6$salt$hash"));
    let back = Answers::parse(&t, "test").unwrap();
    assert!(back.user.password.is_empty());
    assert_eq!(back.user.password_hash, a.user.password_hash);
    assert_eq!(back.disk, a.disk);
    assert_eq!(back.bcachefs.compression, a.bcachefs.compression);
}

#[test]
fn partial_files_take_defaults() {
    let a = Answers::parse("hostname = \"box\"\n[user]\nname = \"me\"\n", "test").unwrap();
    assert_eq!(a.hostname, "box");
    assert_eq!(a.user.name, "me");
    assert_eq!(a.locale.lang, "en_US.UTF-8");
    assert_eq!(a.boot.kernels, ["linux-cachyos"]);
}

#[test]
fn unknown_keys_are_rejected() {
    let e = Answers::parse("hostnam = \"x\"", "answers.toml")
        .unwrap_err()
        .to_string();
    assert!(e.starts_with("cannot parse answers.toml"), "{e}");
    assert!(e.contains("hostnam"), "{e}");
}

#[test]
fn selection_defaults_to_catalog() {
    let c = Catalog::builtin();
    let mut a = valid();
    assert_eq!(a.selection(&c), c.defaults());
    let mut s = BTreeSet::new();
    s.insert(ItemRef::new("shell", "fish"));
    a.set_selection(&s);
    assert_eq!(
        a.packages.selected.as_deref(),
        Some(&["shell/fish".to_owned()][..])
    );
    assert_eq!(a.selection(&c), s);
}

#[test]
fn user_problems() {
    let mut a = valid();
    a.user.name = "Root".into();
    a.user.password = Secret::default();
    a.user.root = RootLogin::Separate;
    a.user.full_name = "a:b".into();
    a.user.root_password_hash = Some("plain".into());
    let p = problems(&a);
    has(&p, "username `Root`");
    has(&p, "full name can't contain");
    has(&p, "the user needs a password");
    let mut b = valid();
    b.user.full_name = "Eve\u{1b}]0;x\u{7}".into();
    has(
        &problems(&b),
        "full name can't contain `:`, `,` or control characters",
    );
    has(&p, "root_password_hash must be a crypt(3) hash");
    a.user.name = "root".into();
    has(&problems(&a), "username `root` is reserved");
}

#[test]
fn locale_problems() {
    let mut a = valid();
    a.locale.lang = "xx_XX.UTF-8".into();
    a.locale.timezone = "../etc/passwd".into();
    a.locale.keymap = "nope".into();
    a.hostname = "My Box".into();
    let p = problems(&a);
    has(&p, "unknown language `xx_XX.UTF-8`");
    has(&p, "unknown timezone");
    has(&p, "unknown keymap `nope`");
    has(&p, "hostname `My Box`");
}

#[test]
fn wipe_problems() {
    let mut a = valid();
    a.disk = Layout::Wipe {
        disk: Member::new("/dev/sdc"),
        esp_size_mib: 100,
        extra: vec![Member::new("/dev/sdc"), Member::new("/dev/zz")],
    };
    a.filesystem = Filesystem::Ext4;
    let p = problems(&a);
    has(&p, "`/dev/sdc` is in use");
    has(&p, "`/dev/sdc` is listed twice");
    has(&p, "`/dev/zz` is not a disk");
    has(&p, "at least 512 MiB");
    has(&p, "only bcachefs can span several devices, not ext4");
    a.disk = Layout::Wipe {
        disk: Member::default(),
        esp_size_mib: 2048,
        extra: vec![],
    };
    has(&problems(&a), "pick a disk to install to");
}

#[test]
fn manual_problems() {
    let mut a = valid();
    a.disk = Layout::Manual {
        esp: "/dev/nvme0n1p3".into(),
        format_esp: false,
        root: vec![Member::new("/dev/nvme0n1p3")],
    };
    let p = problems(&a);
    has(&p, "`/dev/nvme0n1p3` is not FAT");
    has(&p, "can't be both the EFI and a root partition");
    a.disk = Layout::Manual {
        esp: "/dev/nvme0n1p1".into(),
        format_esp: false,
        root: vec![],
    };
    has(&problems(&a), "pick a root partition");
}

#[test]
fn boot_and_package_problems() {
    let mut a = valid();
    a.boot.kernels = vec!["linux-zen".into()];
    a.boot.modules = vec!["nvidia".into()];
    a.boot.cmdline = "quiet\"".into();
    a.packages.selected = Some(vec![
        "bars/abar-git".into(),
        "shell/bash".into(),
        "display-manager/none".into(),
        "bogus".into(),
    ]);
    a.packages.extra = vec!["Bad Name".into()];
    let p = problems(&a);
    has(&p, "unknown kernel `linux-zen`");
    has(&p, "unknown kernel module package `nvidia`");
    has(&p, "can't contain quotes");
    has(&p, "AUR packages need an AUR helper: abar-git");
    has(&p, "`bogus` must look like `category/item`");
    has(&p, "`Bad Name` is not a valid package name");
    a.boot.kernels.clear();
    has(&problems(&a), "pick at least one kernel");
}

#[test]
fn bios_machines_are_refused() {
    let mut hw = Hardware::demo();
    hw.uefi = false;
    let p = valid().problems(&Catalog::builtin(), &hw);
    has(&p, "only UEFI installs");
}

#[test]
fn validate_wraps_problems() {
    let e = Answers::default()
        .validate(&Catalog::builtin(), &Hardware::demo())
        .unwrap_err();
    assert!(e.to_string().starts_with("invalid answers:"));
}

#[test]
fn secret_debug_is_hidden() {
    assert_eq!(format!("{:?}", Secret::new("x")), "Secret(<hidden>)");
}

#[test]
fn huge_esp_size_is_a_problem_not_an_overflow() {
    // Used to panic (overflow) in debug builds, and pass validation in release builds,
    // failing only after the disk was wiped.
    let mut a = valid();
    if let Layout::Wipe { esp_size_mib, .. } = &mut a.disk {
        *esp_size_mib = u64::MAX;
    }
    has(&problems(&a), "`/dev/sda` is too small");
}

#[test]
fn devices_too_small_to_install_on_are_problems() {
    // Used to pass: a 4 KiB floppy (QEMU's fd0 shows up as a disk) as an extra bcachefs
    // disk, a tiny root partition, or a 100 MB Windows ESP failed only mid-install.
    let mut hw = Hardware::demo();
    let gib = 1u64 << 30;
    let disk = |path: &str, size: u64, partitions| crate::hardware::Disk {
        path: path.into(),
        model: String::new(),
        size,
        rotational: false,
        removable: false,
        transport: String::new(),
        in_use: false,
        partitions,
    };
    let part = |path: &str, size: u64, fstype: &str| crate::hardware::Partition {
        path: path.into(),
        size,
        fstype: Some(fstype.into()),
        label: None,
        mounted: false,
    };
    hw.disks.push(disk("/dev/fd0", 4096, vec![]));
    hw.disks.push(disk(
        "/dev/vdz",
        20 * gib,
        vec![
            part("/dev/vdz1", 100 << 20, "vfat"),
            part("/dev/vdz2", 2 * gib, "ext4"),
        ],
    ));
    let check = |a: &Answers| a.problems(&Catalog::builtin(), &hw);

    let mut a = valid();
    if let Layout::Wipe { extra, .. } = &mut a.disk {
        extra.push(Member::new("/dev/fd0"));
    }
    has(
        &check(&a),
        "`/dev/fd0` is too small: it needs at least 1 GiB",
    );

    a.disk = Layout::Manual {
        esp: "/dev/vdz1".into(),
        format_esp: false,
        root: vec![Member::new("/dev/vdz2")],
    };
    let p = check(&a);
    has(
        &p,
        "`/dev/vdz1` is too small for the kernels: the EFI partition needs at least 256 MiB",
    );
    has(&p, "the root partitions need at least 8 GiB");
}

#[test]
fn mkfs_extra_args() {
    let mut a = valid();
    a.filesystem = Filesystem::Xfs;
    a.xfs.extra_args = vec!["-i".into(), "sparse=1".into()];
    assert_eq!(problems(&a), Vec::<String>::new());
    a.xfs.extra_args = vec![
        "/dev/sdb".into(),
        "-m".into(),
        "crc=1,uuid=x".into(),
        "a b".into(),
    ];
    let p = problems(&a);
    has(&p, "extra mkfs.xfs argument `/dev/sdb` looks like a device");
    has(
        &p,
        "`crc=1,uuid=x`: the installer sets the label and UUID itself",
    );
    has(&p, "`a b` can't be empty or contain spaces");
    // Only the chosen filesystem's arguments count.
    a.filesystem = Filesystem::Ext4;
    assert_eq!(problems(&a), Vec::<String>::new());
    a.ext4.extra_args = vec!["-Lroot".into()];
    has(&problems(&a), "extra mkfs.ext4 argument `-Lroot`");
}

#[test]
fn home_dirs() {
    let d = HomeDirs::default();
    assert_eq!(
        d.defaults_file().lines().skip(1).collect::<Vec<_>>(),
        [
            "DESKTOP=desktop",
            "DOWNLOAD=downloads",
            "DOCUMENTS=documents",
            "PICTURES=images",
            "VIDEOS=videos"
        ]
    );
    let mut a = valid();
    a.home_dirs.music = "dl/music".into();
    a.home_dirs.videos = "downloads".into();
    let p = problems(&a);
    has(
        &p,
        "home folder `dl/music` (Music) must be a plain folder name",
    );
    has(&p, "home folder `downloads` is used twice");
    // Only checked when xdg-user-dirs is selected.
    let mut sel = Catalog::builtin().defaults();
    sel.retain(|r| r.item != "xdg-user-dirs");
    a.set_selection(&sel);
    assert_eq!(problems(&a), Vec::<String>::new());
}

#[test]
fn swap_problems() {
    let mut a = valid();
    a.swap.mode = Some(SwapMode::ZswapFile);
    has(&problems(&a), "bcachefs can't hold a swap file");
    a.filesystem = Filesystem::Ext4;
    assert_eq!(problems(&a), Vec::<String>::new());
    a.swap.zswap_compressor = "gzip".into();
    a.swap.zswap_max_pool_percent = 0;
    a.swap.zswap_accept_threshold_percent = 101;
    let p = problems(&a);
    has(&p, "unknown zswap compressor `gzip`");
    has(&p, "zswap max pool must be 1 to 100 percent");
    has(&p, "zswap accept threshold must be 0 to 100 percent");
    a.swap = Swap {
        mode: Some(SwapMode::ZswapFile),
        ..Swap::default()
    };
    a.swap.size_mib = 10;
    has(&problems(&a), "swap size must be 256 MiB to 1 TiB");
    a.swap = Swap {
        mode: Some(SwapMode::Zram),
        ..Swap::default()
    };
    a.swap.zram_algorithm = "gzip".into();
    a.swap.zram_size = "ram; rm".into();
    let p = problems(&a);
    has(&p, "unknown zram algorithm `gzip`");
    has(&p, "zram size `ram; rm`");
    // The swap partition takes room from the root disk: /dev/sda is 500 GiB.
    a.swap = Swap {
        mode: Some(SwapMode::Partition),
        size_mib: 495 << 10,
        ..Swap::default()
    };
    has(&problems(&a), "`/dev/sda` is too small");
    // Existing partitions: one must be picked, and not twice.
    a.disk = Layout::Manual {
        esp: "/dev/nvme0n1p1".into(),
        format_esp: false,
        root: vec![Member::new("/dev/nvme0n1p4")],
    };
    has(&problems(&a), "pick the swap partition");
    a.swap.partition = "/dev/nvme0n1p4".into();
    has(&problems(&a), "can't be both swap and another partition");
    a.swap.partition = "/dev/nvme0n1p2".into();
    assert_eq!(problems(&a), Vec::<String>::new());
}

#[test]
fn default_swap_is_zswap_with_a_file_where_the_filesystem_holds_one() {
    let s = Swap::default();
    assert_eq!(s.mode(Filesystem::Ext4), SwapMode::ZswapFile);
    assert_eq!(s.mode(Filesystem::Btrfs), SwapMode::ZswapFile);
    assert_eq!(s.mode(Filesystem::Bcachefs), SwapMode::ZswapPartition);
    assert_eq!(s.mode(Filesystem::Zfs), SwapMode::ZswapPartition);
    // The default is valid on every filesystem.
    for fs in Filesystem::ALL {
        let a = Answers {
            filesystem: fs,
            ..valid()
        };
        let p: Vec<String> = problems(&a)
            .into_iter()
            .filter(|p| p.contains("swap"))
            .collect();
        assert_eq!(p, Vec::<String>::new(), "{fs:?}");
    }
    // An unset mode isn't written to answers files, and reads back unset.
    let t = toml::to_string(&Answers::default()).unwrap();
    let swap = t
        .split("[swap]\n")
        .nth(1)
        .unwrap()
        .split("\n[")
        .next()
        .unwrap();
    assert!(!swap.contains("mode ="), "{swap}");
    assert!(swap.contains("zswap_compressor = \"zstd\""), "{swap}");
    assert_eq!(toml::from_str::<Answers>(&t).unwrap().swap.mode, None);
}

#[test]
fn zram_conf_and_zswap_params() {
    let fs = Filesystem::Ext4;
    let mut s = Swap {
        mode: Some(SwapMode::Zram),
        ..Swap::default()
    };
    // CachyOS's own file stays.
    assert_eq!(s.zram_conf(fs), None);
    assert_eq!(s.kernel_params(fs), "zswap.enabled=0");
    s.zram_size = "min(ram, 8192)".into();
    s.zram_algorithm = "lz4".into();
    let c = s.zram_conf(fs).unwrap();
    assert!(
        c.contains("[zram0]\ncompression-algorithm = lz4\nzram-size = min(ram, 8192)\n"),
        "{c}"
    );
    s.mode = Some(SwapMode::ZswapPartition);
    assert!(!s.zram_conf(fs).unwrap().contains("[zram0]"));
    assert_eq!(
        s.kernel_params(fs),
        "zswap.enabled=1 zswap.compressor=zstd zswap.max_pool_percent=20 zswap.shrinker_enabled=Y zswap.accept_threshold_percent=90"
    );
    s.mode = Some(SwapMode::Partition);
    assert_eq!(s.kernel_params(fs), "zswap.enabled=0");
    let t = toml::to_string(&Answers { swap: s, ..valid() }).unwrap();
    assert!(t.contains("mode = \"partition\""), "{t}");
}

#[test]
fn environment_lines() {
    let mut a = valid();
    // ~/.local/bin on PATH by default.
    assert_eq!(
        a.environment_file().unwrap(),
        "# Written by cachyinstall: every user's session environment.\nPATH=$HOME/.local/bin:$PATH\nGDK_DEBUG=portals\nGTK_USE_PORTAL=1\n"
    );
    assert_eq!(
        a.pam_env_text().unwrap(),
        "\n# Added by cachyinstall: every login's environment (also in /etc/environment.d).\nPATH DEFAULT=\"@{HOME}/.local/bin:/usr/local/sbin:/usr/local/bin:/usr/bin\"\nGDK_DEBUG DEFAULT=\"portals\"\nGTK_USE_PORTAL DEFAULT=\"1\"\n"
    );
    a.environment = vec![
        "EDITOR=helix".into(),
        "1X=y".into(),
        "A B=c".into(),
        "NOEQ".into(),
        "X=a\nb".into(),
    ];
    let p = problems(&a);
    assert_eq!(p.len(), 4, "{p:#?}");
    has(&p, "`1X=y` must look like KEY=value");
    a.environment.clear();
    assert_eq!(a.environment_file(), None);
    assert_eq!(a.pam_env_text(), None);
}

#[test]
fn pam_env_lines_expand_like_environment_d() {
    let l = |s: &str| pam_env_line(s).unwrap();
    assert_eq!(l("A=${HOME}/x"), r#"A DEFAULT="@{HOME}/x""#);
    assert_eq!(l("A=$XDG_DATA_HOME:b"), r#"A DEFAULT="${XDG_DATA_HOME}:b""#);
    assert_eq!(
        l(r#"A=say "hi" \ me@x $"#),
        r#"A DEFAULT="say \"hi\" \\ me\@x \$""#
    );
    assert_eq!(l("A=${unclosed"), r#"A DEFAULT="\${unclosed""#);
    assert_eq!(pam_env_line("nokey"), None);
}

#[test]
fn multilib_items_need_multilib() {
    let mut a = valid();
    assert!(!a.multilib);
    let c = Catalog::builtin();
    let mut sel = c.defaults();
    sel.insert(ItemRef::new("gaming", "steam"));
    a.set_selection(&sel);
    has(&problems(&a), "gaming/steam need the multilib repository");
    a.multilib = true;
    assert_eq!(problems(&a), Vec::<String>::new());
}

#[test]
fn repos_dir_defaults_to_documents_and_stays_in_the_home() {
    let mut a = valid();
    assert_eq!(a.repos_dir(), "documents/repos");
    a.home_dirs.documents = String::new();
    assert_eq!(a.repos_dir(), "documents/repos");
    for bad in ["/opt/x", "../x", "a b"] {
        a.repos_dir = bad.into();
        has(&problems(&a), "repositories folder");
    }
    a.repos_dir = "src/".into();
    assert_eq!(a.repos_dir(), "src");
    assert_eq!(problems(&a), Vec::<String>::new());
}

#[test]
fn journal_size_and_split_lock_files() {
    let mut a = Answers::default();
    assert!(
        a.journald_file()
            .unwrap()
            .ends_with("[Journal]\nSystemMaxUse=500M\n")
    );
    assert!(
        a.sysctl_file()
            .unwrap()
            .contains("kernel.split_lock_mitigate = 0")
    );
    a.journal_max_use.clear();
    a.boot.split_lock_mitigate = true;
    assert_eq!((a.journald_file(), a.sysctl_file()), (None, None));
    for ok in ["", "500M", "2G", "10%", "1024"] {
        assert!(journal_size_ok(ok), "{ok}");
    }
    for bad in ["M", "5 M", "500MB", "-1", "1\n[x]"] {
        assert!(!journal_size_ok(bad), "{bad}");
    }
    a.journal_max_use = "lots".into();
    a.boot.amd_pstate = "fast".into();
    let p = a.problems(&Catalog::builtin(), &Hardware::demo());
    assert!(p.iter().any(|m| m.contains("journal size `lots`")), "{p:?}");
    assert!(p.iter().any(|m| m.contains("amd_pstate `fast`")), "{p:?}");
}

/// Extra package names went to `pacman -Syu` and the AUR helper unchecked, so one starting
/// with `-` was read as an option (`--overwrite=*`, `--root`). They must be package names.
#[test]
fn extra_packages_must_be_package_names() {
    let mut a = valid();
    a.packages.extra = vec!["lib32-mesa".into(), "gtk+3".into(), "python3.12".into()];
    a.packages.extra_aur = vec!["paru-bin".into(), "font@x_y".into()];
    assert_eq!(problems(&a), Vec::<String>::new());
    for bad in ["--overwrite=*", "-x", ".hidden", "a b", "", "x;y"] {
        let mut a = valid();
        a.packages.extra = vec![bad.into()];
        has(&problems(&a), "is not a package name");
        let mut a = valid();
        a.packages.extra_aur = vec![bad.into()];
        has(&problems(&a), "is not a package name");
    }
}

/// chpasswd reads `user:password` lines, so a newline in a password ended the user's line
/// and the rest set another account's password ("x\nroot:y" gave root the password y).
#[test]
fn a_password_cant_hold_a_newline() {
    for field in ["password", "root_password"] {
        let mut a = valid();
        a.user.root = RootLogin::Separate;
        a.user.root_password = Secret::new("fine");
        match field {
            "password" => a.user.password = Secret::new("x\nroot:y"),
            _ => a.user.root_password = Secret::new("x\r\nroot:y"),
        }
        has(&problems(&a), "can't contain a line break");
    }
}
