use super::*;
use crate::answers::SwapMode;

#[test]
fn bcachefs_hooks_use_udev_and_the_bcachefs_hook() {
    assert_eq!(
        mkinitcpio_hooks(Filesystem::Bcachefs, true, false).join(" "),
        "base udev autodetect microcode modconf block keyboard keymap consolefont plymouth bcachefs filesystems fsck"
    );
    assert_eq!(
        mkinitcpio_hooks(Filesystem::Ext4, false, false).join(" "),
        "base systemd autodetect microcode modconf block keyboard sd-vconsole filesystems fsck"
    );
    assert!(
        mkinitcpio_conf(Filesystem::Bcachefs, false, false)
            .ends_with("BINARIES+=(mount.bcachefs)\n")
    );
    assert!(mkinitcpio_conf(Filesystem::Xfs, false, false).ends_with("HOOKS=(base systemd autodetect microcode modconf block keyboard sd-vconsole filesystems fsck)\n"));
}

#[test]
fn bootvine_hook_follows_the_systemd_hook_only() {
    for fs in [Filesystem::Ext4, Filesystem::Xfs, Filesystem::Btrfs] {
        assert_eq!(
            mkinitcpio_hooks(fs, false, true).join(" "),
            "base systemd sd-bootvine autodetect microcode modconf block keyboard sd-vconsole filesystems fsck"
        );
    }
    // Their initramfs runs udev: no systemd in it for the hook.
    for fs in [Filesystem::Bcachefs, Filesystem::Zfs] {
        assert_eq!(
            mkinitcpio_hooks(fs, false, true),
            mkinitcpio_hooks(fs, false, false)
        );
    }
}

#[test]
fn kernel_params_add_splash_once() {
    let mut a = Answers::default();
    a.swap.mode = Some(SwapMode::None);
    let intel = CpuVendor::Intel;
    assert_eq!(
        kernel_params(&a, intel, false),
        "nowatchdog quiet pcie_aspm=off"
    );
    assert_eq!(
        kernel_params(&a, intel, true),
        "nowatchdog quiet pcie_aspm=off splash"
    );
    a.boot.cmdline = " quiet  splash ".into();
    assert_eq!(kernel_params(&a, intel, true), "quiet splash");
}

#[test]
fn kernel_params_for_amd_mitigations_and_zram() {
    let mut a = Answers::default();
    a.swap.mode = Some(SwapMode::Zram);
    // zram turns zswap off; AMD CPUs get amd_pstate=guided.
    assert_eq!(
        kernel_params(&a, CpuVendor::Amd, false),
        "nowatchdog quiet pcie_aspm=off zswap.enabled=0 amd_pstate=guided"
    );
    assert!(!kernel_params(&a, CpuVendor::Intel, false).contains("amd_pstate"));
    a.boot.mitigations_off = true;
    a.boot.amd_pstate.clear();
    assert!(kernel_params(&a, CpuVendor::Amd, false).ends_with("zswap.enabled=0 mitigations=off"));
    // A typed parameter wins.
    a.boot.amd_pstate = "guided".into();
    a.boot.cmdline = "amd_pstate=active".into();
    assert_eq!(
        kernel_params(&a, CpuVendor::Amd, false),
        "amd_pstate=active zswap.enabled=0 mitigations=off"
    );
}

#[test]
fn kernel_params_turn_on_zswap_by_default() {
    let mut a = Answers::default();
    a.swap.zswap_compressor = "lz4".into();
    a.swap.zswap_shrinker = false;
    assert_eq!(
        kernel_params(&a, CpuVendor::Intel, false),
        "nowatchdog quiet pcie_aspm=off zswap.enabled=1 zswap.compressor=lz4 zswap.max_pool_percent=20 zswap.shrinker_enabled=N zswap.accept_threshold_percent=90"
    );
}

#[test]
fn locale_files() {
    let mut a = Answers::default();
    assert_eq!(locale_gen(&a), "en_US.UTF-8 UTF-8\n");
    assert_eq!(locale_conf(&a), "LANG=en_US.UTF-8\n");
    a.locale.lang = "de_DE.UTF-8".into();
    a.locale.formats = "ru_RU.UTF-8".into();
    assert_eq!(
        locale_gen(&a),
        "de_DE.UTF-8 UTF-8\nru_RU.UTF-8 UTF-8\nen_US.UTF-8 UTF-8\n"
    );
    let c = locale_conf(&a);
    assert!(c.starts_with("LANG=de_DE.UTF-8\n"));
    assert!(c.contains("LC_TIME=ru_RU.UTF-8\n"));
    assert!(!c.contains("LC_MESSAGES"));
    assert_eq!(vconsole_conf(&a), "KEYMAP=us\n");

    // Individual LC_* fields override formats and allow setting non-format categories too.
    let mut b = Answers::default();
    b.locale.lang = "en_US.UTF-8".into();
    b.locale.lc_time = "ru_RU.UTF-8".into();
    b.locale.lc_measurement = "ru_RU.UTF-8".into();
    b.locale.lc_numeric = "en_US.UTF-8".into();
    b.locale.lc_collate = "C.UTF-8".into();
    b.locale.lc_messages = "ja_JP.UTF-8".into();
    assert_eq!(
        locale_gen(&b),
        "en_US.UTF-8 UTF-8\nru_RU.UTF-8 UTF-8\nja_JP.UTF-8 UTF-8\n"
    );
    let conf = locale_conf(&b);
    assert_eq!(
        conf,
        "LANG=en_US.UTF-8\nLC_NUMERIC=en_US.UTF-8\nLC_TIME=ru_RU.UTF-8\nLC_COLLATE=C.UTF-8\nLC_MESSAGES=ja_JP.UTF-8\nLC_MEASUREMENT=ru_RU.UTF-8\n"
    );
}

#[test]
fn hosts_file() {
    assert!(hosts("box").contains("127.0.1.1\tbox.localdomain\tbox\n"));
}

#[test]
fn fstab_entries() {
    let single = root_entry(Filesystem::Bcachefs, "u1", 1);
    assert_eq!(single.source, "UUID=u1");
    assert_eq!(single.pass, 0);
    let multi = root_entry(Filesystem::Bcachefs, "u1", 2);
    assert_eq!(multi.source, "OLD_BLKID_UUID=u1");
    assert_eq!(root_entry(Filesystem::Ext4, "u", 1).pass, 1);
    let t = fstab(&[single, esp_entry("AB-CD")]);
    assert!(
        t.contains("UUID=u1 / bcachefs defaults,noatime 0 0\n"),
        "{t}"
    );
    assert!(
        t.contains("UUID=AB-CD /boot vfat defaults,umask=0077 0 2\n"),
        "{t}"
    );
    assert!(t.ends_with("tmpfs /tmp tmpfs defaults,noatime,mode=1777 0 0\n"));
}

#[test]
fn shell_vars() {
    let t = "# comment\nLINUX_OPTIONS=\"quiet\"\nOTHER=1\n";
    assert_eq!(
        set_shell_var(t, "LINUX_OPTIONS", "a b"),
        "# comment\nLINUX_OPTIONS=\"a b\"\nOTHER=1\n"
    );
    // A commented-out default is replaced when there's no live one.
    let t = "#GRUB_CMDLINE_LINUX_DEFAULT=\"x\"\nGRUB_TIMEOUT=5\n";
    assert_eq!(
        set_shell_var(t, "GRUB_CMDLINE_LINUX_DEFAULT", "q"),
        "GRUB_CMDLINE_LINUX_DEFAULT=\"q\"\nGRUB_TIMEOUT=5\n"
    );
    // A longer key with the same prefix is left alone.
    assert_eq!(set_shell_var("KEYX=1\n", "KEY", "2"), "KEYX=1\nKEY=\"2\"\n");
    assert_eq!(set_shell_var("", "K", "v"), "K=\"v\"\n");
}

#[test]
fn limine_files() {
    assert!(limine_conf("abc").ends_with("comment: machine-id=abc\n/+CachyOS\n"));
    assert_eq!(
        limine_default(
            &root_param(Filesystem::Ext4, "u"),
            "quiet",
            &["linux-cachyos".into(), "linux-cachyos-lts".into()]
        ),
        "ESP_PATH=\"/boot\"\nKERNEL_CMDLINE[default]+=\"root=UUID=u rw quiet\"\n\
         BOOT_ORDER=\"linux-cachyos, linux-cachyos-lts, *, *fallback, Snapshots\"\n"
    );
}

#[test]
fn bcachefs_check_knows_the_task_euid_removal() {
    // bcachefs 1.39.7's vendored Rust helpers call task_euid(), gone in 7.3 kernels.
    let c = BCACHEFS_CHECK;
    assert!(c.contains("grep -q 'return task_euid(task);'"), "{c}");
    assert!(c.contains("! grep -q 'define task_euid' \"$build/include/linux/cred.h\""));
    assert!(c.contains("'s/return task_euid(task);/return task_cred_xxx(task, euid);/'"));
}

#[test]
fn root_params() {
    assert_eq!(
        root_param(Filesystem::Btrfs, "u"),
        "root=UUID=u rootflags=subvol=/@"
    );
    assert_eq!(
        root_param(Filesystem::Zfs, "u"),
        "zfs=zpcachyos/ROOT/cos/root"
    );
}

#[test]
fn replace_all_is_one_pass() {
    let p = |a: &str, b: &str| (a.to_owned(), b.to_owned());
    // Swapping two monitors: what one pair puts in isn't replaced by the other.
    let pairs = [p("DP-3", "HDMI-A-1"), p("HDMI-A-1", "DP-3")];
    assert_eq!(
        replace_all("a DP-3 b HDMI-A-1 é", &pairs),
        "a HDMI-A-1 b DP-3 é"
    );
    assert_eq!(replace_all("", &pairs), "");
    assert_eq!(replace_all("x", &[p("", "y")]), "x");
}

#[test]
fn fill_needs_every_placeholder() {
    let vars = [
        ("{monitor2}", None),
        ("{monitor}", Some("eDP-1".to_owned())),
    ];
    assert_eq!(fill("out {monitor}", &vars).as_deref(), Some("out eDP-1"));
    assert_eq!(fill("out {monitor2}", &vars), None);
    assert_eq!(fill("plain", &vars).as_deref(), Some("plain"));
}
