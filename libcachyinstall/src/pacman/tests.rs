use super::*;

const CONF: &str = "[options]\nArchitecture = auto\n\n[cachyos]\nInclude = /etc/pacman.d/cachyos-mirrorlist\n\n[core]\nInclude = /etc/pacman.d/mirrorlist\n";

#[test]
fn repos_go_in_front_of_cachyos() {
    let out = insert_repos(CONF, IsaLevel::V3).unwrap();
    let v3 = out.find("[cachyos-v3]").unwrap();
    let core_v3 = out.find("[cachyos-core-v3]").unwrap();
    let cachyos = out.find("[cachyos]\n").unwrap();
    assert!(v3 < core_v3 && core_v3 < cachyos, "{out}");
    assert!(out.contains("[cachyos-extra-v3]\nInclude = /etc/pacman.d/cachyos-v3-mirrorlist\n"));
    assert!(out.ends_with("[core]\nInclude = /etc/pacman.d/mirrorlist\n"));
}

#[test]
fn znver4_uses_the_v4_mirrorlist() {
    let out = insert_repos(CONF, IsaLevel::Znver4).unwrap();
    assert!(out.contains("[cachyos-znver4]\nInclude = /etc/pacman.d/cachyos-v4-mirrorlist\n"));
    assert!(!out.contains("[cachyos-v4]"));
}

#[test]
fn generic_changes_nothing() {
    assert_eq!(insert_repos(CONF, IsaLevel::Generic).unwrap(), CONF);
}

#[test]
fn missing_cachyos_repo_is_an_error() {
    let e = insert_repos("[core]\n", IsaLevel::V3)
        .unwrap_err()
        .to_string();
    assert!(e.contains("no [cachyos] repository"), "{e}");
}

#[test]
fn base_packages_follow_the_answers() {
    let mut a = Answers::default();
    let v = base_packages(
        &a,
        &hw(CpuVendor::Amd, IsaLevel::Znver4),
        &BTreeSet::new(),
        &BTreeSet::new(),
    );
    for p in [
        "base",
        "cachyos-settings",
        "chwd",
        "linux-cachyos",
        "linux-cachyos-headers",
        "amd-ucode",
        "systemd-boot-manager",
        "bcachefs-tools",
        "bcachefs-dkms",
        "bpf",
        "polkit",
        "cachyos-v4-mirrorlist",
    ] {
        assert!(v.iter().any(|x| x == p), "{p} missing");
    }
    assert!(
        !v.iter().any(|x| x == "cachyos-v3-mirrorlist"),
        "one level only"
    );
    for p in [
        "btrfs-progs",
        "xfsprogs",
        "plasma-desktop",
        "grub",
        "os-prober",
        "linux-cachyos-lts",
        "lvm2",
        "logrotate",
        "exfatprogs",
    ] {
        assert!(!v.iter().any(|x| x == p), "{p} should not be there");
    }
    a.boot.loader = Bootloader::Grub;
    a.filesystem = Filesystem::Xfs;
    a.boot.kernels = vec!["linux-cachyos-bore".into()];
    let v = base_packages(
        &a,
        &hw(CpuVendor::Intel, IsaLevel::Generic),
        &BTreeSet::from(["sudo".to_owned()]),
        &BTreeSet::new(),
    );
    for p in [
        "grub",
        "os-prober",
        "xfsprogs",
        "intel-ucode",
        "linux-cachyos-bore-headers",
    ] {
        assert!(v.iter().any(|x| x == p), "{p} missing");
    }
    assert!(!v.iter().any(|x| x == "bcachefs-dkms"));
    assert!(
        !v.iter()
            .any(|x| x.ends_with("-mirrorlist") && x != "cachyos-mirrorlist"),
        "a generic CPU uses no optimized repositories"
    );
    assert!(
        !v.iter().any(|x| x == "sudo"),
        "replaced by a selected item"
    );
    assert!(!v.iter().any(|x| x == "linux-cachyos"));
}

#[test]
fn module_packages_come_for_every_kernel_that_has_them() {
    let mut a = Answers::default();
    a.boot.kernels = vec!["linux-cachyos".into(), "linux-cachyos-rt-bore".into()];
    a.boot.modules = vec!["nvidia-open".into(), "zfs".into()];
    let v = base_packages(
        &a,
        &hw(CpuVendor::Amd, IsaLevel::Znver4),
        &BTreeSet::new(),
        &BTreeSet::new(),
    );
    for p in [
        "linux-cachyos-nvidia-open",
        "linux-cachyos-zfs",
        "linux-cachyos-rt-bore-nvidia-open",
    ] {
        assert!(v.iter().any(|x| x == p), "{p} missing");
    }
    // The repositories have no zfs package for rt-bore.
    assert!(!v.iter().any(|x| x == "linux-cachyos-rt-bore-zfs"));
}

#[test]
fn multilib_is_turned_on_and_off() {
    let on = "[core]\nInclude = /etc/pacman.d/mirrorlist\n\n[multilib]\nInclude = /etc/pacman.d/mirrorlist\n\n#[multilib-testing]\n#Include = /etc/pacman.d/mirrorlist\n";
    let off = set_multilib(on, false);
    assert_eq!(
        off,
        "[core]\nInclude = /etc/pacman.d/mirrorlist\n\n#[multilib]\n#Include = /etc/pacman.d/mirrorlist\n\n#[multilib-testing]\n#Include = /etc/pacman.d/mirrorlist\n"
    );
    assert_eq!(set_multilib(&off, true), on);
    // Idempotent both ways.
    assert_eq!(set_multilib(&off, false), off);
    assert_eq!(set_multilib(on, true), on);
}

fn hw(cpu: CpuVendor, isa: IsaLevel) -> Hardware {
    Hardware {
        cpu,
        isa,
        ..Hardware::demo()
    }
}

#[test]
fn only_the_cpus_mirror_lists_are_copied() {
    assert_eq!(
        mirrorlists(IsaLevel::Generic),
        ["mirrorlist", "cachyos-mirrorlist"]
    );
    assert_eq!(
        mirrorlists(IsaLevel::V3),
        ["mirrorlist", "cachyos-mirrorlist", "cachyos-v3-mirrorlist"]
    );
    assert_eq!(mirrorlist(IsaLevel::Znver4), Some("cachyos-v4-mirrorlist"));
}
