use std::collections::BTreeSet;

use super::*;
use crate::answers::{Layout, Member};
use crate::catalog::ItemRef;

fn ctx() -> Context {
    Context {
        target: "/mnt".into(),
        machine_id: "0123456789abcdef0123456789abcdef".into(),
        root_uuid: "11111111-2222-3333-4444-555555555555".into(),
        run_dir: "/run/cachyinstall".into(),
        staged: Vec::new(),
    }
}

fn answers() -> Answers {
    let mut a = Answers::default();
    a.user.name = "gigas".into();
    a.user.password = Secret::new("hunter2");
    a.disk = Layout::Wipe {
        disk: Member::new("/dev/sda"),
        esp_size_mib: 2048,
        extra: vec![],
    };
    a
}

fn select(a: &mut Answers, refs: &[&str]) {
    let c = Catalog::builtin();
    let mut s = c.defaults();
    for r in refs {
        // `-<category>/<item>`: unpick a default (and anything that requires it).
        if let Some(off) = r.strip_prefix('-') {
            let off = ItemRef::parse(off).unwrap();
            s.remove(&off);
            for d in c.dependents(&s, &off) {
                s.remove(&d);
            }
            continue;
        }
        let r = ItemRef::parse(r).unwrap();
        // Single-choice categories: replace the default choice.
        let cat = c.category(&r.category).unwrap();
        if cat.is_choice(c.item(&r).unwrap()) {
            s.retain(|x| x.category != r.category || !cat.is_choice(c.item(x).unwrap()));
        }
        s.insert(r);
    }
    a.set_selection(&s);
}

fn plan(a: &Answers) -> Plan {
    build(a, &Catalog::builtin(), &Hardware::demo(), &ctx()).unwrap()
}

fn lines(p: &Plan) -> Vec<String> {
    p.steps
        .iter()
        .flat_map(|s| s.actions.iter().map(|a| a.describe("/mnt")))
        .collect()
}

fn has_line(p: &Plan, needle: &str) -> String {
    lines(p)
        .into_iter()
        .find(|l| l.contains(needle))
        .unwrap_or_else(|| panic!("no action contains `{needle}`:\n{}", lines(p).join("\n")))
}

fn no_line(p: &Plan, needle: &str) {
    if let Some(l) = lines(p).into_iter().find(|l| l.contains(needle)) {
        panic!("unexpected `{needle}` in `{l}`");
    }
}

#[test]
fn default_plan_follows_the_calamares_sequence() {
    let p = plan(&answers());
    let titles: Vec<&str> = p.steps.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(
        titles,
        [
            "Prepare the live system",
            "Partition disks",
            "Format partitions",
            "Mount filesystems",
            "Initialize pacman and rank mirrors",
            "Configure repositories (znver4)",
            "Install the base system",
            "Check the bcachefs module",
            "Configure the system",
            "Set up swap (zswap + swap partition)",
            "Install drivers (chwd)",
            "Install selected packages",
            "Create user gigas",
            "Write the filesystem table",
            "Build the initramfs",
            "Install systemd-boot",
            "Enable services",
            "Initialize paru PKGBUILD repositories",
            "Run package setup commands",
            "Finish",
        ]
    );
    let pacstrap = has_line(
        &p,
        "pacstrap -C /mnt/etc/pacman.conf -G -M /mnt base base-devel",
    );
    for pkg in [
        "bcachefs-dkms",
        "linux-cachyos-headers",
        "amd-ucode",
        "systemd-boot-manager",
    ] {
        assert!(
            pacstrap.split(' ').any(|w| w == pkg),
            "{pkg} not in {pacstrap}"
        );
    }
    has_line(
        &p,
        "bcachefs format --force --uuid=11111111-2222-3333-4444-555555555555 --fs_label=cachyos",
    );
    has_line(&p, "mount --mkdir -t bcachefs -o noatime /dev/sda2 /mnt");
    has_line(&p, "mount --mkdir -o umask=0077 /dev/sda1 /mnt/boot");
    has_line(&p, "arch-chroot /mnt pacman -Syu --noconfirm --needed");
    has_line(&p, "arch-chroot /mnt chwd --autoconfigure");
    has_line(
        &p,
        "useradd --create-home --groups wheel --shell /usr/bin/nu",
    );
    has_line(&p, "arch-chroot /mnt passwd --lock root");
    has_line(
        &p,
        "arch-chroot /mnt systemctl enable systemd-timesyncd.service fstrim.timer scx_loader.service NetworkManager ufw bluetooth greetd",
    );
    has_line(
        &p,
        "set LINUX_OPTIONS=\"nowatchdog quiet pcie_aspm=off zswap.enabled=1 zswap.compressor=zstd zswap.max_pool_percent=20 zswap.shrinker_enabled=Y zswap.accept_threshold_percent=90 amd_pstate=guided\" in /mnt/etc/sdboot-manage.conf",
    );
    has_line(
        &p,
        "write /mnt/etc/systemd/journald.conf.d/50-cachyinstall.conf",
    );
    has_line(&p, "write /mnt/etc/sysctl.d/99-cachyinstall.conf");
    has_line(&p, "arch-chroot /mnt sdboot-manage gen");
    // ufw's setup commands from the catalog.
    has_line(&p, "arch-chroot /mnt ufw default deny incoming");
    // paru comes from the repositories: no AUR packages built, and sync sudoers is removed.
    no_line(&p, "paru -S ");
    has_line(&p, "rm -f /mnt/etc/sudoers.d/99-cachyinstall-build");
    // openssh is installed, its server isn't enabled.
    no_line(&p, "sshd");
}

#[test]
fn passwords_stay_out_of_commands_and_scripts() {
    let mut a = answers();
    a.user.root = RootLogin::Same;
    a.bcachefs.encrypted = true;
    a.bcachefs.passphrase = Secret::new("s3cret-phrase");
    let p = plan(&a);
    let script = p.to_script("/mnt");
    for secret in ["hunter2", "s3cret-phrase"] {
        assert!(!script.contains(secret), "{secret} in script");
        assert!(
            !lines(&p).iter().any(|l| l.contains(secret)),
            "{secret} in a description"
        );
        assert!(!format!("{p:?}").contains(secret), "{secret} in Debug");
    }
    assert!(script.contains("printf '%s\\n' '<hidden>' | arch-chroot /mnt chpasswd"));
    // The user's and root's chpasswd both get the secret through stdin.
    let stdin: Vec<&Secret> = p
        .steps
        .iter()
        .flat_map(|s| &s.actions)
        .filter_map(|a| match a {
            Action::Chroot { stdin: Some(s), .. } => Some(s),
            _ => None,
        })
        .collect();
    assert_eq!(stdin.len(), 2);
    assert_eq!(stdin[0].expose(), "gigas:hunter2\n");
    assert_eq!(stdin[1].expose(), "root:hunter2\n");
}

#[test]
fn encrypted_bcachefs_uses_a_tmpfs_passphrase_file() {
    let mut a = answers();
    a.bcachefs.encrypted = true;
    a.bcachefs.passphrase = Secret::new("pp");
    let p = plan(&a);
    let actions: Vec<&Action> = p.steps.iter().flat_map(|s| &s.actions).collect();
    let w = actions
        .iter()
        .position(|a| matches!(a, Action::Write { path, mode: 0o600, content: Content::Secret(_) } if path == "/run/cachyinstall/passphrase"))
        .expect("passphrase file");
    let fmt = actions
        .iter()
        .position(|a| {
            a.describe("/mnt")
                .contains("--encrypted --passphrase_file=/run/cachyinstall/passphrase")
        })
        .expect("format");
    let mount = actions
        .iter()
        .position(|a| {
            a.describe("/mnt")
                .starts_with("bcachefs mount --passphrase-file /run/cachyinstall/passphrase")
        })
        .expect("mount");
    let rm = actions
        .iter()
        .position(
            |a| matches!(a, Action::Remove { path } if path == "/run/cachyinstall/passphrase"),
        )
        .expect("remove");
    assert!(w < fmt && fmt < mount && mount < rm);
}

#[test]
fn multi_device_bcachefs() {
    let mut a = answers();
    a.disk = Layout::Wipe {
        disk: Member {
            label: Some("ssd".into()),
            ..Member::new("/dev/nvme0n1")
        },
        esp_size_mib: 1024,
        extra: vec![Member {
            label: Some("hdd".into()),
            ..Member::new("/dev/sdb")
        }],
    };
    a.bcachefs.foreground_target = Some("ssd".into());
    a.bcachefs.background_target = Some("hdd".into());
    let p = plan(&a);
    has_line(&p, "sgdisk --zap-all /dev/sdb");
    has_line(
        &p,
        "--label=ssd --discard /dev/nvme0n1p2 --label=hdd --discard /dev/sdb1",
    );
    has_line(&p, "--foreground_target=ssd --background_target=hdd");
    has_line(
        &p,
        "mount --mkdir -t bcachefs -o noatime /dev/nvme0n1p2:/dev/sdb1 /mnt",
    );
    let fstab = p
        .steps
        .iter()
        .flat_map(|s| &s.actions)
        .find_map(|a| match a {
            Action::Fstab { root, esp, .. } => Some((root.clone(), esp.clone())),
            _ => None,
        })
        .unwrap();
    assert!(fstab.0[0].source.starts_with("OLD_BLKID_UUID="));
    assert_eq!(fstab.1, "/dev/nvme0n1p1");
}

#[test]
fn ext4_with_grub() {
    let mut a = answers();
    a.filesystem = Filesystem::Ext4;
    a.boot.loader = Bootloader::Grub;
    let p = plan(&a);
    has_line(
        &p,
        "mkfs.ext4 -F -L cachyos -U 11111111-2222-3333-4444-555555555555 /dev/sda2",
    );
    has_line(
        &p,
        "grub-install --target=x86_64-efi --efi-directory=/boot --bootloader-id=cachyos",
    );
    has_line(
        &p,
        "grub-install --target=x86_64-efi --efi-directory=/boot --removable",
    );
    has_line(&p, "grub-mkconfig -o /boot/grub/grub.cfg");
    has_line(&p, "GRUB_CMDLINE_LINUX_DEFAULT");
    no_line(&p, "bcachefs");
    let initramfs = p
        .steps
        .iter()
        .find(|s| s.title == "Build the initramfs")
        .unwrap();
    match &initramfs.actions[0] {
        Action::Write {
            content: Content::Text(t),
            ..
        } => assert!(t.contains("HOOKS=(base systemd ")),
        other => panic!("{other:?}"),
    }
}

#[test]
fn bootvine_enables_its_units_and_adds_its_hook() {
    let hook = |p: &Plan| {
        p.steps
            .iter()
            .flat_map(|s| &s.actions)
            .any(|a| matches!(a, Action::Write { path, content: Content::Text(t), .. }
                if path == "/mnt/etc/mkinitcpio.conf.d/20-cachyinstall.conf" && t.contains("systemd sd-bootvine ")))
    };
    let mut a = answers();
    a.filesystem = Filesystem::Ext4;
    assert!(!hook(&plan(&a)));
    select(&mut a, &["plymouth/bootvine"]);
    let p = plan(&a);
    assert!(hook(&p));
    let enable = has_line(&p, "systemctl enable");
    assert!(enable.contains(" bootvine.service bootvine-shutdown.service"));
}

#[test]
fn limine_gets_machine_id_and_root_uuid() {
    let mut a = answers();
    a.boot.loader = Bootloader::Limine;
    select(&mut a, &["plymouth/plymouth"]);
    let p = plan(&a);
    let writes: Vec<(String, String)> = p
        .steps
        .iter()
        .flat_map(|s| &s.actions)
        .filter_map(|a| match a {
            Action::Write {
                path,
                content: Content::Text(t),
                ..
            } => Some((path.clone(), t.clone())),
            _ => None,
        })
        .collect();
    let get = |p: &str| {
        writes
            .iter()
            .find(|(x, _)| x == p)
            .map(|(_, t)| t.as_str())
            .unwrap()
    };
    assert!(get("/mnt/boot/limine.conf").contains("machine-id=0123456789abcdef0123456789abcdef"));
    assert!(
        get("/mnt/etc/default/limine")
            .contains("root=UUID=11111111-2222-3333-4444-555555555555 rw nowatchdog quiet pcie_aspm=off splash zswap.enabled=1 zswap.compressor=zstd zswap.max_pool_percent=20 zswap.shrinker_enabled=Y zswap.accept_threshold_percent=90 amd_pstate=guided")
    );
    assert!(get("/mnt/etc/mkinitcpio.conf.d/20-cachyinstall.conf").contains(" plymouth bcachefs "));
    assert_eq!(
        get("/mnt/etc/machine-id"),
        "0123456789abcdef0123456789abcdef\n"
    );
    has_line(&p, "arch-chroot /mnt limine-install");
    has_line(&p, "arch-chroot /mnt limine-update");
}

#[test]
fn aur_and_pkgbuilds_with_paru() {
    let mut a = answers();
    select(
        &mut a,
        &[
            "aur-helper/paru",
            "bars/abar-git",
            "terminals/alacritty-kitty-git",
            "shell/fish",
        ],
    );
    let p = plan(&a);
    has_line(
        &p,
        "useradd --create-home --groups wheel --shell /usr/bin/fish",
    );
    has_line(&p, "/etc/shells' sh /usr/bin/fish");
    let pkgs = has_line(&p, "pacman -Syu");
    for pkg in ["paru", "fish", "cachyos-fish-config", "git"] {
        assert!(pkgs.split(' ').any(|w| w == pkg), "{pkg} not in {pkgs}");
    }
    has_line(&p, "write /mnt/etc/sudoers.d/99-cachyinstall-build (440)");
    has_line(
        &p,
        "arch-chroot -u gigas /mnt env -C /home/gigas HOME=/home/gigas USER=gigas LOGNAME=gigas paru -S --noconfirm --needed --skipreview abar-git",
    );
    let clones: Vec<String> = lines(&p)
        .into_iter()
        .filter(|l| l.contains("git clone"))
        .collect();
    assert_eq!(clones.len(), 1, "one clone per repository: {clones:?}");
    assert!(clones[0].ends_with(
        "https://github.com/Gigas002/gigas-aur.git /home/gigas/documents/repos/gigas-aur"
    ));
    has_line(
        &p,
        "paru -Bi --noconfirm --skipreview --useask /home/gigas/documents/repos/gigas-aur/private/alacritty-kitty-git",
    );
    has_line(&p, "rm -f /mnt/etc/sudoers.d/99-cachyinstall-build");
}

#[test]
fn pkgbuilds_without_a_capable_helper_use_makepkg() {
    let mut a = answers();
    select(
        &mut a,
        &[
            "-aur-helper/paru",
            "aur-helper/aura",
            "terminals/alacritty-kitty-git",
        ],
    );
    let p = plan(&a);
    has_line(
        &p,
        "env -C /home/gigas/documents/repos/gigas-aur/private/alacritty-kitty-git makepkg --syncdeps --install --noconfirm",
    );
}

#[test]
fn user_commands_run_in_the_home() {
    let c = Catalog::parse(
        r#"
[[category]]
id = "x"
name = "X"

[[category.item]]
id = "y"
packages = []
user_commands = [["touch", "here"]]
"#,
        "test",
    )
    .unwrap();
    let mut a = answers();
    a.packages.selected = Some(vec!["x/y".into()]);
    let p = build(&a, &c, &Hardware::demo(), &ctx()).unwrap();
    has_line(
        &p,
        "arch-chroot -u gigas /mnt env -C /home/gigas HOME=/home/gigas USER=gigas LOGNAME=gigas touch here",
    );
}

#[test]
fn configs_are_copied_from_one_clone() {
    let mut a = answers();
    select(
        &mut a,
        &[
            "aur-helper/paru",
            "editors/helix-config",
            "notifications/notred-config",
        ],
    );
    let p = plan(&a);
    let step = p.steps.iter().find(|s| s.title == "Copy configs").unwrap();
    let l: Vec<String> = step.actions.iter().map(|x| x.describe("/mnt")).collect();
    assert!(l[0].ends_with(
        "git clone --depth 1 https://github.com/Gigas002/software-and-services.git /home/gigas/documents/repos/software-and-services"
    ), "{l:?}");
    let src = "/home/gigas/documents/repos/software-and-services/dotfiles";
    let helix = l
        .iter()
        .find(|x| {
            x.ends_with(&format!(
                "sh {src}/HOME/.config/helix /home/gigas/.config/helix"
            ))
        })
        .unwrap_or_else(|| panic!("{l:?}"));
    assert!(helix.starts_with("arch-chroot -u gigas"), "{helix}");
    assert!(l.iter().any(|x| x.contains(&format!("{src}/HOME/.config/systemd/user/notred.service /home/gigas/.config/systemd/user/notred.service"))));
    // The program comes with its config, and git for the clone.
    let pkgs = has_line(&p, "pacman -Syu");
    for pkg in ["helix", "git"] {
        assert!(pkgs.split(' ').any(|w| w == pkg), "{pkg} not in {pkgs}");
    }
    // A config failing to copy doesn't stop the install.
    assert!(
        step.actions
            .iter()
            .all(|x| matches!(x, Action::Chroot { optional: true, .. }))
    );
}

#[test]
fn configs_reuse_the_pkgbuild_clone_and_go_to_etc_as_root() {
    let c = Catalog::parse(
        r#"
dotfiles_repo = "https://example.org/dots.git"

[[category]]
id = "x"
name = "X"

[[category.item]]
id = "pkg"
pkgbuilds = [{ repo = "https://example.org/dots.git", path = "PKGBUILDs/pkg" }]

[[category.item]]
id = "greetd"
dotfiles = ["etc/greetd"]
"#,
        "test",
    )
    .unwrap();
    let mut a = answers();
    a.packages.selected = Some(vec!["x/pkg".into(), "x/greetd".into()]);
    let p = build(&a, &c, &Hardware::demo(), &ctx()).unwrap();
    let step = p.steps.iter().find(|s| s.title == "Copy configs").unwrap();
    assert_eq!(step.actions.len(), 1, "cloned once, by the AUR step");
    let l = step.actions[0].describe("/mnt");
    assert!(l.starts_with("arch-chroot /mnt sh -c"), "{l}");
    assert!(
        l.ends_with("sh /home/gigas/documents/repos/dots/etc/greetd /etc/greetd"),
        "{l}"
    );
}

#[test]
fn sudo_rs_replaces_sudo_in_the_base() {
    // The default.
    let p = plan(&answers());
    let pacstrap = has_line(&p, "pacstrap ");
    let words: BTreeSet<&str> = pacstrap.split(' ').collect();
    assert!(words.contains("sudo-rs"));
    assert!(!words.contains("sudo"));
    // Classic sudo: in the base, no sudo-rs.
    let mut a = answers();
    select(&mut a, &["sudo/sudo"]);
    let p = plan(&a);
    let pacstrap = has_line(&p, "pacstrap ");
    let words: BTreeSet<&str> = pacstrap.split(' ').collect();
    assert!(words.contains("sudo"));
    assert!(!words.contains("sudo-rs"));
}

#[test]
fn manual_layout_keeps_disks() {
    let mut a = answers();
    a.disk = Layout::Manual {
        esp: "/dev/nvme0n1p1".into(),
        format_esp: false,
        root: vec![Member::new("/dev/nvme0n1p4")],
    };
    a.swap.partition = "/dev/nvme0n1p2".into();
    let p = plan(&a);
    assert!(!p.steps.iter().any(|s| s.title == "Partition disks"));
    no_line(&p, "mkfs.fat");
    no_line(&p, "wipefs");
    has_line(
        &p,
        "mount --mkdir -t bcachefs -o noatime /dev/nvme0n1p4 /mnt",
    );
}

#[test]
fn options_turn_steps_off() {
    let mut a = answers();
    select(&mut a, &["graphics/manual"]);
    a.rank_mirrors = false;
    let p = plan(&a);
    no_line(&p, "chwd --autoconfigure");
    assert!(!lines(&p).iter().any(|l| l == "cachyos-rate-mirrors"));
}

#[test]
fn invalid_answers_build_no_plan() {
    let e = build(
        &Answers::default(),
        &Catalog::builtin(),
        &Hardware::demo(),
        &ctx(),
    )
    .unwrap_err();
    assert!(e.to_string().contains("pick a disk"), "{e}");
}

#[test]
fn script_renders_every_action_kind() {
    let mut a = answers();
    a.bcachefs.encrypted = true;
    a.bcachefs.passphrase = Secret::new("x");
    let script = plan(&a).to_script("/mnt");
    assert!(script.starts_with("#!/usr/bin/env bash\n"));
    assert!(script.contains("# === Format partitions ===\n"));
    assert!(
        script.contains("install -Dm600 /dev/stdin /run/cachyinstall/passphrase <<< '<hidden>'")
    );
    assert!(script.contains("install -Dm644 /dev/stdin /mnt/etc/hostname <<'EOF'\ncachyos\nEOF"));
    assert!(script.contains("cat >> /mnt/etc/locale.gen <<'EOF'\nen_US.UTF-8 UTF-8\nEOF"));
    assert!(script.contains("UUID=$(blkid -s UUID -o value /dev/sda1) /boot vfat"));
    assert!(script.contains("timedatectl set-ntp true || true"));
    assert!(script.contains("# retried"));
    assert!(
        script.contains(
            "cp /etc/pacman-more.conf /mnt/etc/pacman.conf  # plus [znver4] repositories"
        )
    );
}

#[test]
fn quoting() {
    assert_eq!(shell_quote("plain-word_1.2/x:y=z"), "plain-word_1.2/x:y=z");
    assert_eq!(shell_quote(""), "''");
    assert_eq!(shell_quote("a b"), "'a b'");
    assert_eq!(shell_quote("it's"), "'it'\\''s'");
    assert_eq!(shell_quote("$(rm -rf /)"), "'$(rm -rf /)'");
}

#[test]
fn repo_dirs() {
    assert_eq!(
        repo_dir("https://github.com/a/software-and-services.git"),
        "software-and-services"
    );
    assert_eq!(repo_dir("https://h/x/repo/"), "repo");
    assert_eq!(repo_dir("https://h/.."), "repo");
    assert_eq!(repo_dir("https://h/a b$c"), "abc");
}

#[test]
fn bcachefs_installs_the_module_check_and_its_hook() {
    let p = plan(&answers());
    let l = has_line(&p, "71-bcachefs-dkms-check.hook");
    assert!(l.contains("/mnt/etc/pacman.d/hooks/"), "{l}");
    let run = has_line(
        &p,
        "arch-chroot /mnt /usr/local/lib/cachyinstall/bcachefs-dkms-check",
    );
    assert!(
        !run.contains("|| true"),
        "a missing module stops the install: {run}"
    );
    // The hook runs the installed script, between DKMS (70-) and mkinitcpio (90-).
    assert!(
        system::BCACHEFS_HOOK.contains("Exec = /usr/local/lib/cachyinstall/bcachefs-dkms-check\n")
    );
    assert!(system::BCACHEFS_CHECK.starts_with("#!/bin/sh\n"));

    let mut a = answers();
    a.filesystem = Filesystem::Ext4;
    no_line(&plan(&a), "bcachefs-dkms-check");
}

#[test]
fn failed_aur_builds_still_remove_the_build_sudoers() {
    // Used to stop the install at the first failed build, after the bootloader was in
    // place, leaving `NOPASSWD: ALL` for the user in the bootable new system.
    use crate::runner::{Event, Runner, execute};
    struct FailBuilds(Vec<String>);
    impl Runner for FailBuilds {
        fn run(&mut self, action: &Action, _: &mut dyn FnMut(String)) -> Result<()> {
            let line = action.describe("/mnt");
            self.0.push(line.clone());
            if ["paru -S", "paru -Bi", "git clone", "makepkg"]
                .iter()
                .any(|w| line.contains(w))
            {
                return Err(Error::Command {
                    command: line,
                    detail: "exit status: 1".into(),
                });
            }
            Ok(())
        }
    }
    let mut a = answers();
    select(
        &mut a,
        &["aur-helper/paru", "bars/abar-git", "social/tgrs-git"],
    );
    let p = plan(&a);
    let mut r = FailBuilds(Vec::new());
    let mut warnings = 0;
    let res = execute(&p, "/mnt", &mut r, &mut |e| {
        if matches!(e, Event::Warning(_)) {
            warnings += 1;
        }
    });
    assert!(res.is_ok(), "{res:?}");
    assert!(warnings > 0);
    assert!(
        r.0.iter()
            .any(|l| l == "rm -f /mnt/etc/sudoers.d/99-cachyinstall-build"),
        "{:#?}",
        r.0
    );
}

#[test]
fn ext4_extra_mkfs_arguments_reach_the_command() {
    let mut a = answers();
    a.filesystem = crate::answers::Filesystem::Ext4;
    a.ext4.extra_args = vec!["-O".into(), "fast_commit".into()];
    a.xfs.extra_args = vec!["-i".into(), "sparse=1".into()];
    let p = plan(&a);
    has_line(&p, "mkfs.ext4 -F -L cachyos -U");
    let line = has_line(&p, "-O fast_commit");
    assert!(line.starts_with("mkfs.ext4"), "{line}");
    no_line(&p, "sparse=1");
}

#[test]
fn uutils_replaces_gnu_coreutils_by_default() {
    // coreutils-uutils provides `coreutils`: it must be in pacstrap to satisfy `base`.
    let pacstrap = has_line(&plan(&answers()), "pacstrap ");
    assert!(
        pacstrap.split(' ').any(|w| w == "coreutils-uutils"),
        "{pacstrap}"
    );
    let mut a = answers();
    select(&mut a, &["coreutils/gnu"]);
    let p = plan(&a);
    no_line(&p, "uutils");
}

#[test]
fn home_dirs_follow_the_answers_when_xdg_user_dirs_is_selected() {
    let mut a = answers();
    a.home_dirs.download = "dl".into();
    a.home_dirs.desktop = String::new();
    let p = plan(&a);
    let l = lines(&p);
    let w = l
        .iter()
        .position(|x| x == "write /mnt/etc/xdg/user-dirs.defaults (644)")
        .unwrap();
    let u = l.iter().position(|x| x.contains("useradd")).unwrap();
    let up = l
        .iter()
        .position(|x| x.ends_with("xdg-user-dirs-update"))
        .unwrap();
    assert!(w < u && u < up, "{l:#?}");
    let Action::Write {
        content: Content::Text(t),
        ..
    } = p
        .steps
        .iter()
        .flat_map(|s| &s.actions)
        .find(|x| x.describe("/mnt").contains("user-dirs.defaults"))
        .unwrap()
    else {
        panic!("not a text write")
    };
    assert!(t.contains("DOWNLOAD=dl\n") && !t.contains("DESKTOP"), "{t}");
    // Not selected: nothing written or run.
    let mut sel = Catalog::builtin().defaults();
    sel.retain(|r| r.item != "xdg-user-dirs");
    a.set_selection(&sel);
    let p = plan(&a);
    no_line(&p, "user-dirs");
}

#[test]
fn swap_partition_at_the_end_with_zswap() {
    let mut a = answers();
    a.swap.mode = Some(crate::answers::SwapMode::ZswapPartition);
    a.swap.size_mib = 4096;
    let p = plan(&a);
    has_line(&p, "--new=2:0:-4096M --typecode=2:8304");
    has_line(
        &p,
        "--new=3:0:0 --typecode=3:8200 --change-name=3:swap /dev/sda",
    );
    has_line(&p, "mkswap --label swap /dev/sda3");
    has_line(&p, "write /mnt/etc/systemd/zram-generator.conf");
    let sd = has_line(&p, "set LINUX_OPTIONS=");
    assert!(sd.contains("zswap.enabled=1 zswap.compressor=zstd"), "{sd}");
    let script = p.to_script("/mnt");
    assert!(
        script.contains("UUID=$(blkid -s UUID -o value /dev/sda3) none swap defaults 0 0"),
        "{script}"
    );
}

#[test]
fn swap_file_and_default_zram() {
    let mut a = answers();
    // CachyOS's zram: nothing to do.
    a.swap.mode = Some(crate::answers::SwapMode::Zram);
    let p = plan(&a);
    no_line(&p, "zram-generator.conf");
    no_line(&p, "mkswap");
    assert!(!p.steps.iter().any(|s| s.title.starts_with("Set up swap")));
    // The default on ext4: zswap + swap file.
    a.filesystem = Filesystem::Ext4;
    a.swap.mode = None;
    let p = plan(&a);
    has_line(&p, "write /mnt/etc/systemd/zram-generator.conf");
    has_line(&p, "arch-chroot /mnt mkswap --file /swapfile --size 8192M");
    // No swap partition: the root takes the whole disk.
    has_line(&p, "--new=2:0:0 --typecode=2:8304");
    assert!(
        p.to_script("/mnt")
            .contains("/swapfile none swap defaults 0 0")
    );
}

#[test]
fn ntfs_driver_choice_sets_udisks() {
    let mut a = answers();
    select(&mut a, &["ntfs/ntfs3"]);
    let p = plan(&a);
    let pkgs = has_line(&p, "pacman -Syu");
    assert!(pkgs.split(' ').any(|w| w == "ntfsprogs-plus"), "{pkgs}");
    assert!(!pkgs.split(' ').any(|w| w == "ntfs-3g"), "{pkgs}");
    has_line(&p, "ntfs_drivers=ntfs3");
    // The new driver by default; none: nothing.
    has_line(&plan(&answers()), "ntfs_drivers=ntfs\\n");
    let mut a = answers();
    select(&mut a, &["ntfs/none"]);
    no_line(&plan(&a), "ntfs_drivers");
}

#[test]
fn environment_goes_to_environment_d() {
    let p = plan(&answers());
    has_line(
        &p,
        "write /mnt/etc/environment.d/50-cachyinstall.conf (644)",
    );
    let mut a = answers();
    a.environment.clear();
    no_line(&plan(&a), "environment.d");
}

#[test]
fn multilib_off_by_default_and_no_x11_drivers() {
    let p = plan(&answers());
    has_line(&p, "with znver4 repositories, multilib off");
    let x = has_line(&p, "xf86-(video|input)-");
    assert!(x.starts_with("arch-chroot /mnt sh -c"), "{x}");
    assert!(x.contains("virtualbox-guest-utils-nox"), "{x}");
    let mut a = answers();
    a.multilib = true;
    has_line(&plan(&a), "multilib on");
}

#[test]
fn gigas_aur_paru_repos_initialize_by_default() {
    let a = answers();
    let p = plan(&a);
    let pkgs = has_line(&p, "pacman -Syu");
    assert!(pkgs.split(' ').any(|w| w == "git"), "git not in {pkgs}");
    let ls = lines(&p);
    let aur_repo = ls
        .iter()
        .find(|l| l.contains("sh /etc/paru.conf gigas-aur"))
        .expect("gigas-aur entry in /etc/paru.conf");
    assert!(aur_repo.starts_with("arch-chroot /mnt sh -c"), "{aur_repo}");
    assert!(
        aur_repo.contains("Url = https://github.com/Gigas002/gigas-aur.git"),
        "{aur_repo}"
    );
    assert!(aur_repo.contains("Path = aur"), "{aur_repo}");
    assert!(aur_repo.contains("SkipReview"), "{aur_repo}");
    let priv_repo = ls
        .iter()
        .find(|l| l.contains("sh /etc/paru.conf gigas-private"))
        .expect("gigas-private entry in /etc/paru.conf");
    assert!(priv_repo.contains("Path = private"), "{priv_repo}");
    has_line(&p, "paru -Sy --noconfirm --pkgbuilds");

    // Initialized before AUR packages are installed.
    let mut a = answers();
    select(&mut a, &["bars/abar-git"]);
    let ls = lines(&plan(&a));
    let sync_pos = ls
        .iter()
        .position(|l| l.contains("paru -Sy --noconfirm --pkgbuilds"))
        .unwrap();
    let install_pos = ls
        .iter()
        .position(|l| l.contains("paru -S --noconfirm --needed --skipreview abar-git"))
        .unwrap();
    assert!(sync_pos < install_pos, "sync must precede paru -S");

    // With their own paru config, also appended to ~/.config/paru/paru.conf after dotfiles.
    let mut a = answers();
    select(&mut a, &["aur-helper/paru-config"]);
    let p = plan(&a);
    let ls = lines(&p);
    let user_aur = ls
        .iter()
        .find(|l| l.contains("sh /home/gigas/.config/paru/paru.conf gigas-aur"))
        .expect("gigas-aur in user paru.conf");
    assert!(user_aur.starts_with("arch-chroot -u gigas"), "{user_aur}");
    has_line(&p, "cp -rPT");

    // Turning off gigas-aur or switching to yay skips paru repo init.
    let mut a = answers();
    select(&mut a, &["-aur-helper/gigas-aur"]);
    no_line(&plan(&a), "paru -Sy --noconfirm --pkgbuilds");
    no_line(&plan(&a), "gigas-aur");

    let mut a = answers();
    select(&mut a, &["-aur-helper/paru", "aur-helper/yay"]);
    no_line(&plan(&a), "paru -Sy --noconfirm --pkgbuilds");

    // Another repositories folder still applies to PKGBUILD checkouts.
    let mut a = answers();
    a.repos_dir = "src".into();
    select(
        &mut a,
        &["aur-helper/paru", "terminals/alacritty-kitty-git"],
    );
    has_line(
        &plan(&a),
        "git clone --depth 1 https://github.com/Gigas002/gigas-aur.git /home/gigas/src/gigas-aur",
    );
}

#[test]
fn greetd_greeters_write_its_config() {
    let mut a = answers();
    select(&mut a, &["display-manager/regreet"]);
    let p = plan(&a);
    has_line(&p, "systemctl enable");
    let l = has_line(&p, "/etc/greetd/config.toml");
    assert!(l.ends_with("sh 'cage -s -mlast -- regreet'"), "{l}");
    let mut a = answers();
    select(&mut a, &["display-manager/gdm"]);
    no_line(&plan(&a), "/etc/greetd/config.toml");
}

#[test]
fn scheduler_and_ananicy_defaults() {
    let p = plan(&answers());
    has_line(&p, "scx-scheds");
    has_line(&p, "scx_loader.service");
    has_line(&p, "/etc/scx_loader/config.toml' sh scx_lavd");
    has_line(&p, "systemctl disable ananicy-cpp.service");
    let mut a = answers();
    select(&mut a, &["scheduler/none", "ananicy/ananicy-cpp"]);
    let p = plan(&a);
    no_line(&p, "scx-scheds");
    no_line(&p, "scx_loader");
    has_line(&p, "ananicy-cpp.service");
    no_line(&p, "disable ananicy-cpp");
}

#[test]
fn a_keyring_unlocks_at_login_and_starts_for_every_user() {
    let p = plan(&answers());
    no_line(&p, "pam_oo7.so");
    no_line(&p, "pam_gnome_keyring.so");
    for (item, module, unit) in [
        ("keyring/oo7", "pam_oo7.so", "oo7-daemon.service"),
        (
            "keyring/gnome-keyring",
            "pam_gnome_keyring.so",
            "gnome-keyring-daemon.socket",
        ),
    ] {
        let mut a = answers();
        select(&mut a, &[item]);
        let p = plan(&a);
        let pam = has_line(&p, module);
        for f in ["/etc/pam.d/login", "/etc/pam.d/greetd", "/etc/pam.d/passwd"] {
            assert!(pam.contains(f), "{item}: {f} in {pam}");
        }
        let units = has_line(&p, "systemctl --global enable");
        assert!(units.contains(unit), "{item}: {units}");
    }
}

#[test]
fn manual_drivers_skip_chwd_and_add_kernel_modules() {
    let mut a = answers();
    a.boot.kernels = vec!["linux-cachyos".into(), "linux-cachyos-lts".into()];
    has_line(&plan(&a), "chwd --autoconfigure");
    select(
        &mut a,
        &["graphics/manual", "graphics/nvidia-open", "graphics/amd"],
    );
    let p = plan(&a);
    no_line(&p, "chwd --autoconfigure");
    let base = has_line(&p, "pacstrap");
    assert!(base.contains("linux-cachyos-nvidia-open linux-cachyos-lts linux-cachyos-lts-headers linux-cachyos-lts-nvidia-open"), "{base}");
    let pk = has_line(&p, "vulkan-radeon");
    assert!(pk.contains("nvidia-utils"), "{pk}");
}

#[test]
fn btrfs_gets_cachyos_subvolumes() {
    let mut a = answers();
    a.filesystem = Filesystem::Btrfs;
    a.btrfs.extra_args = vec!["--csum".into(), "xxhash".into()];
    a.swap.mode = Some(SwapMode::ZswapFile);
    a.swap.size_mib = 4096;
    let p = plan(&a);
    has_line(
        &p,
        "mkfs.btrfs -f -L cachyos -U 11111111-2222-3333-4444-555555555555 --csum xxhash /dev/sda2",
    );
    has_line(&p, "btrfs subvolume create /mnt/@home");
    has_line(&p, "btrfs subvolume create /mnt/@swap");
    has_line(
        &p,
        "mount --mkdir -t btrfs -o subvol=/@,noatime,compress=zstd /dev/sda2 /mnt",
    );
    has_line(
        &p,
        "mount --mkdir -t btrfs -o subvol=/@log,noatime,compress=zstd /dev/sda2 /mnt/var/log",
    );
    has_line(
        &p,
        "btrfs filesystem mkswapfile --size 4096M /swap/swapfile",
    );
    let fstab = p.to_script("/mnt");
    assert!(fstab.contains("UUID=11111111-2222-3333-4444-555555555555 /home btrfs subvol=/@home,noatime,compress=zstd 0 0"), "{fstab}");
    assert!(fstab.contains("/swap/swapfile none swap"), "{fstab}");
    has_line(&p, "btrfs-progs");
    // Limine's entries get the subvolume; sdboot-manage finds it itself.
    no_line(&p, "rootflags");
    a.boot.loader = Bootloader::Limine;
    assert!(
        plan(&a)
            .to_script("/mnt")
            .contains("root=UUID=11111111-2222-3333-4444-555555555555 rootflags=subvol=/@ rw")
    );
    // bcachefs's module check and hook are not there.
    no_line(&p, "bcachefs");
}

#[test]
fn snapper_on_btrfs_with_its_boot_entries() {
    let mut a = answers();
    a.filesystem = Filesystem::Btrfs;
    a.boot.loader = Bootloader::Limine;
    select(&mut a, &["filesystem/limine-snapper-sync"]);
    let p = plan(&a);
    has_line(&p, "snapper --no-dbus -c root create-config /");
    has_line(&p, "limine-snapper-sync.service");
    let pk = has_line(&p, "snap-pac");
    assert!(pk.contains("limine-snapper-sync"), "{pk}");
    // Not on another filesystem or bootloader.
    a.boot.loader = Bootloader::Grub;
    let e = build(&a, &Catalog::builtin(), &Hardware::demo(), &ctx()).unwrap_err();
    assert!(
        e.to_string()
            .contains("`filesystem/limine-snapper-sync` needs Limine as the bootloader"),
        "{e}"
    );
    a.boot.loader = Bootloader::Limine;
    a.filesystem = Filesystem::Ext4;
    let e = build(&a, &Catalog::builtin(), &Hardware::demo(), &ctx()).unwrap_err();
    assert!(
        e.to_string()
            .contains("`filesystem/limine-snapper-sync` needs a btrfs root"),
        "{e}"
    );
    // snapper itself supports non-btrfs filesystems (LVM thin, bcachefs, etc.).
    let mut non_btrfs = answers();
    non_btrfs.filesystem = Filesystem::Ext4;
    select(&mut non_btrfs, &["filesystem/snapper"]);
    let p = plan(&non_btrfs);
    has_line(&p, "snapper --no-dbus -c root create-config /");
}

#[test]
fn zfs_gets_cachyos_pool_and_module_per_kernel() {
    let mut a = answers();
    a.filesystem = Filesystem::Zfs;
    a.boot.loader = Bootloader::Limine;
    a.boot.kernels = vec!["linux-cachyos".into(), "linux-cachyos-lts".into()];
    let p = plan(&a);
    let create = has_line(&p, "zpool create");
    assert!(create.ends_with("-R /mnt zpcachyos /dev/sda2"), "{create}");
    has_line(
        &p,
        "zfs create -o mountpoint=/ -o canmount=noauto zpcachyos/ROOT/cos/root",
    );
    has_line(&p, "zfs create -o mountpoint=/home zpcachyos/ROOT/cos/home");
    has_line(&p, "zpool set bootfs=zpcachyos/ROOT/cos/root zpcachyos");
    let base = has_line(&p, "pacstrap");
    assert!(
        base.contains("linux-cachyos-zfs")
            && base.contains("linux-cachyos-lts-zfs")
            && base.contains("zfs-utils"),
        "{base}"
    );
    has_line(&p, "cp /etc/hostid /mnt/etc/hostid");
    has_line(&p, "zfs-import-cache.service");
    // Exported at the end too, not only when a former run left it imported.
    let finish = p.steps.last().unwrap();
    assert_eq!(finish.title, "Finish");
    assert!(
        finish
            .actions
            .last()
            .unwrap()
            .describe("/mnt")
            .contains("zpool export zpcachyos"),
        "{:?}",
        finish.actions
    );
    no_line(&p, "mkfs.btrfs");
    no_line(&p, "mkfs.ext4");
    let script = p.to_script("/mnt");
    assert!(
        script.contains("zfs=zpcachyos/ROOT/cos/root rw"),
        "limine entry"
    );
    assert!(script.contains("HOOKS=(base udev autodetect microcode modconf block keyboard keymap consolefont zfs filesystems)"));
    assert!(
        !script.contains(" / ext4") && !script.contains(" / zfs"),
        "no root in fstab"
    );
    // GRUB, swap files and kernels without a zfs package are refused.
    a.boot.loader = Bootloader::Grub;
    a.swap.mode = Some(SwapMode::ZswapFile);
    a.boot.kernels = vec!["linux-cachyos-rt-bore".into()];
    let e = build(&a, &Catalog::builtin(), &Hardware::demo(), &ctx())
        .unwrap_err()
        .to_string();
    for m in [
        "not GRUB",
        "zfs can't hold a swap file",
        "linux-cachyos-rt-bore has no zfs module",
    ] {
        assert!(e.contains(m), "{m}: {e}");
    }
}

#[test]
fn extra_aur_packages_go_to_the_helper() {
    let mut a = answers();
    select(&mut a, &["-aur-helper/paru"]);
    a.packages.extra_aur = vec!["yay-bin".into()];
    let e = build(&a, &Catalog::builtin(), &Hardware::demo(), &ctx())
        .unwrap_err()
        .to_string();
    assert!(
        e.contains("AUR packages need an AUR helper: yay-bin"),
        "{e}"
    );
    select(&mut a, &["aur-helper/paru"]);
    has_line(&plan(&a), "--skipreview yay-bin");
}

#[test]
fn configs_are_fitted_to_the_machine_and_user() {
    let mut a = answers();
    a.user.name = "alice".into();
    a.user.full_name = "Alice Liddell".into();
    select(
        &mut a,
        &[
            "hyprland/hyprland",
            "hyprland/hyprland-config",
            "devtools/git",
            "devtools/git-config",
        ],
    );
    let p = plan(&a);
    // Demo monitors: eDP-1 then DP-2.
    let l = has_line(&p, "/mnt/home/alice/.config/hypr/monitors.lua:");
    assert!(
        l.contains(r#""output = \"DP-3\"" -> "output = \"eDP-1\"""#)
            && l.contains(r#""output = \"HDMI-A-1\"" -> "output = \"DP-2\"""#),
        "{l}"
    );
    has_line(
        &p,
        r#"in /mnt/home/alice/.config/hypr/hyprland.lua: "/home/gigas/" -> "/home/alice/""#,
    );
    has_line(&p, r#""name = gigas002" -> "name = Alice Liddell""#);
    // The owner keeps their identity, and their home needs no rewrite.
    a.user.name = "gigas".into();
    let p = plan(&a);
    no_line(&p, "name = gigas002");
    no_line(&p, r#""/home/gigas/" -> "/home/gigas/""#);
    has_line(&p, "monitors.lua:");
}

#[test]
fn rewrites_without_a_value_are_skipped() {
    let mut a = answers();
    select(&mut a, &["hyprland/hyprland", "hyprland/hyprland-config"]);
    let mut hw = Hardware::demo();
    hw.monitors.truncate(1);
    let p = build(&a, &Catalog::builtin(), &hw, &ctx()).unwrap();
    let l = has_line(&p, "monitors.lua:");
    assert!(l.contains("eDP-1") && !l.contains("HDMI-A-1"), "{l}");
}

#[test]
fn edited_configs_replace_the_repository_copies() {
    let mut a = answers();
    select(&mut a, &["hyprland/hyprland", "hyprland/hyprland-config"]);
    let mut c = ctx();
    c.staged = vec!["HOME/.config/hypr/monitors.lua".into()];
    let p = build(&a, &Catalog::builtin(), &Hardware::demo(), &c).unwrap();
    let s = p.to_script("/mnt");
    assert!(
        s.contains("/run/cachyinstall/configs/HOME/.config/hypr/monitors.lua /mnt/var/tmp/cachyinstall-configs/HOME/.config/hypr/monitors.lua"),
        "{s}"
    );
    no_line(&p, "monitors.lua:");
    has_line(&p, "rm -rf /var/tmp/cachyinstall-configs");
    // The other dotfiles of the item still come from the repository.
    has_line(&p, "hyprland-portals.conf");
}

#[test]
fn asdeps_items_are_marked_as_dependencies_at_the_end() {
    let mut a = answers();
    a.packages.asdeps = vec!["search/jq".into(), "search/fd".into(), "media/mpv".into()];
    let p = plan(&a);
    // mpv isn't picked: nothing to mark for it.
    let l = has_line(&p, "pacman -D --asdeps");
    assert!(l.ends_with("sh fd jq"), "{l}");
    let titles: Vec<&str> = p.steps.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(titles[titles.len() - 2], "Mark packages as dependencies");
    no_line(&plan(&answers()), "--asdeps");
    // Unknown items are refused.
    a.packages.asdeps = vec!["nope/x".into()];
    let e = build(&a, &Catalog::builtin(), &Hardware::demo(), &ctx())
        .unwrap_err()
        .to_string();
    assert!(
        e.contains("`nope/x` in asdeps is not a catalog item"),
        "{e}"
    );
}

#[test]
fn environment_goes_to_pam_env_too() {
    let p = plan(&answers());
    has_line(&p, "append to /mnt/etc/security/pam_env.conf");
    let mut a = answers();
    a.environment.clear();
    no_line(&plan(&a), "pam_env");
}

#[test]
fn filesystem_options_reach_mkfs_zpool_and_fstab() {
    use crate::answers::Filesystem;
    let mut a = answers();
    a.filesystem = Filesystem::Xfs;
    a.xfs.reflink = false;
    has_line(&plan(&a), "reflink=0,bigtime=1,rmapbt=1");
    a.filesystem = Filesystem::Btrfs;
    a.btrfs.compression = "zstd:3".into();
    a.btrfs.checksum = Some("xxhash".into());
    let p = plan(&a);
    has_line(&p, "--csum xxhash");
    has_line(&p, "compress=zstd:3");
    no_line(&p, "compress=zstd,");
    a.filesystem = Filesystem::Zfs;
    a.zfs.ashift = "13".into();
    a.zfs.atime = "off".into();
    let line = has_line(&plan(&a), "zpool create");
    assert!(
        line.contains("ashift=13") && line.contains("atime=off"),
        "{line}"
    );
    assert!(!line.contains("relatime"), "{line}");
}

#[test]
fn the_paru_fork_bootstraps_before_paru_repos_without_repo_paru() {
    let mut a = answers();
    select(
        &mut a,
        &[
            "-aur-helper/paru",
            "aur-helper/paru-fork",
            "aur-helper/gigas-aur",
        ],
    );
    let p = plan(&a);
    let script = p.to_script("/mnt");
    let makepkg_pos = script
        .find("env -C /home/gigas/documents/repos/gigas-aur/private/paru makepkg --syncdeps --install --noconfirm")
        .expect("paru-fork builds via makepkg");
    let sync_pos = script
        .find("paru -Sy --noconfirm --pkgbuilds")
        .expect("gigas-aur syncs paru repos");
    assert!(
        makepkg_pos < sync_pos,
        "paru-fork must build before paru -Sy --pkgbuilds"
    );
    let pkgs = has_line(&p, "pacman -Syu");
    assert!(
        !pkgs.split(' ').any(|w| w == "paru"),
        "repo paru must not be installed alongside paru-fork: {pkgs}"
    );
}
