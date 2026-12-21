//! Required packages and pacman configuration, as CachyOS's online installer does it.

use std::collections::BTreeSet;

use crate::answers::{Answers, Bootloader, Filesystem, module_package};
use crate::error::{Error, Result};
use crate::hardware::{CpuVendor, Hardware, IsaLevel};

/// The base system: CachyOS Calamares' `pacstrap.conf` `basePackages`, without the tools
/// of filesystems that weren't chosen (btrfs-progs, f2fs-tools, jfsutils, xfsprogs),
/// mdadm, netctl and os-prober (GRUB adds it back), and the x86-64-v3/v4 mirror lists
/// (only the one this CPU's repositories use is added: [`mirrorlist`]). Plus the hidden "CachyOS required"
/// netinstall group, which overlaps it. Also left out, as a minimal system: cryptsetup
/// (systemd pulls it), exfatprogs (a catalog item), logrotate (the journal rotates
/// itself), lvm2 (never used by this installer), s-nail, sysfsutils and texinfo
/// (base-devel pulls it). `sudo` stays: the default `sudo/sudo-rs` item replaces it.
pub const BASE: &[(&str, &str)] = &[
    (
        "base",
        "Arch's minimal system: filesystem layout, glibc, bash, systemd, pacman, coreutils",
    ),
    (
        "base-devel",
        "Build tools (gcc, make, fakeroot...): AUR helpers and PKGBUILDs need them",
    ),
    ("cachyos-hooks", "CachyOS's pacman hooks"),
    (
        "cachyos-keyring",
        "Signing keys of the CachyOS repositories",
    ),
    ("cachyos-mirrorlist", "Mirrors of the CachyOS repositories"),
    (
        "bpf",
        "bpftool: sched_ext schedulers (scx_loader) load BPF programs with it",
    ),
    ("cachyos-rate-mirrors", "Ranks the mirrors by speed"),
    (
        "cachyos-settings",
        "CachyOS's tuning: sysctl, udev rules, zram, ananicy-cpp and its rules",
    ),
    (
        "chwd",
        "CachyOS's hardware detection: installs GPU drivers (Auto in Graphics drivers)",
    ),
    (
        "device-mapper",
        "Device mapper tools: systemd and disk tools use them",
    ),
    (
        "diffutils",
        "diff and cmp: pacman, makepkg and scripts use them",
    ),
    ("dosfstools", "FAT tools: the EFI partition is FAT32"),
    (
        "e2fsprogs",
        "ext2/3/4 tools (chattr, lsattr): in Arch's base set",
    ),
    (
        "efibootmgr",
        "Manages the UEFI boot entries bootloaders install",
    ),
    ("inetutils", "hostname and the classic network tools"),
    ("less", "The pager man, git and journalctl use"),
    (
        "linux-firmware",
        "Firmware for GPUs, Wi-Fi, Bluetooth and other devices",
    ),
    ("lsb-release", "Tells programs which distribution this is"),
    ("man-db", "The man command"),
    ("man-pages", "Linux and POSIX manual pages"),
    ("mkinitcpio", "Builds the initramfs the kernel boots with"),
    ("perl", "Many system scripts are Perl"),
    (
        "polkit",
        "Lets programs ask for root over D-Bus: udisks, power profiles, NetworkManager, systemctl as a user",
    ),
    ("python", "CachyOS tools and many scripts are Python"),
    (
        "sudo",
        "Root for the wheel group (left out when sudo-rs replaces it)",
    ),
    ("usbutils", "lsusb"),
    ("which", "Finds commands: scripts and makepkg use it"),
];

/// A package the installer always adds, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Required {
    /// The package.
    pub package: String,
    /// Why it's there.
    pub why: String,
}

fn req(package: impl Into<String>, why: impl Into<String>) -> Required {
    Required {
        package: package.into(),
        why: why.into(),
    }
}

/// Every package pacstrap installs for these answers: base (minus what selected items
/// `replace`), kernels with headers and module packages (the Boot page's and `modules`
/// from picked items), microcode, bootloader and filesystem tools.
pub fn base_packages(
    a: &Answers,
    hw: &Hardware,
    replaced: &BTreeSet<String>,
    modules: &BTreeSet<String>,
) -> Vec<String> {
    required(a, hw, replaced, modules)
        .into_iter()
        .map(|r| r.package)
        .collect()
}

/// [`base_packages`], each with why it is installed: what the Packages page lists as
/// always installed.
pub fn required(
    a: &Answers,
    hw: &Hardware,
    replaced: &BTreeSet<String>,
    modules: &BTreeSet<String>,
) -> Vec<Required> {
    let zfs = String::from("zfs");
    let mut all: Vec<&String> = a.boot.modules.iter().collect();
    all.extend(modules.iter().filter(|m| !a.boot.modules.contains(m)));
    // A ZFS root needs the module in every kernel.
    if a.filesystem == Filesystem::Zfs && !all.contains(&&zfs) {
        all.push(&zfs);
    }
    let mut v: Vec<Required> = BASE
        .iter()
        .filter(|(p, _)| !replaced.contains(*p))
        .map(|(p, why)| req(*p, *why))
        .collect();
    for k in &a.boot.kernels {
        v.push(req(k.clone(), "A kernel picked on the Boot page"));
        v.push(req(
            format!("{k}-headers"),
            format!("{k}'s headers: DKMS modules build against them"),
        ));
        for m in &all {
            if let Some(p) = module_package(k, m) {
                v.push(req(p, format!("The {m} module built for {k}")));
            }
        }
    }
    v.push(match hw.cpu {
        CpuVendor::Intel => req("intel-ucode", "Microcode updates for this Intel CPU"),
        CpuVendor::Amd => req("amd-ucode", "Microcode updates for this AMD CPU"),
    });
    if let Some(m) = mirrorlist(hw.isa) {
        v.push(req(
            m,
            format!(
                "Mirrors of the {} repositories this CPU uses",
                hw.isa.name()
            ),
        ));
    }
    let more: &[(&str, &str)] = match a.boot.loader {
        Bootloader::SystemdBoot => &[(
            "systemd-boot-manager",
            "sdboot-manage: writes systemd-boot's entries for every kernel",
        )],
        // Calamares installs limine-entry-tool and swaps it for the mkinitcpio hook
        // afterwards; the hook provides the entry tool, so install it directly.
        Bootloader::Limine => &[
            ("limine", "The Limine bootloader"),
            (
                "limine-mkinitcpio-hook",
                "Keeps Limine's entries in step with the kernels",
            ),
        ],
        Bootloader::Grub => &[
            ("grub", "The GRUB bootloader"),
            ("grub-hook", "Regenerates grub.cfg when kernels change"),
            ("cachyos-grub-theme", "CachyOS's GRUB theme"),
            ("os-prober", "Finds other systems for GRUB's menu"),
        ],
    };
    v.extend(more.iter().map(|(p, why)| req(*p, *why)));
    let fs: &[(&str, &str)] = match a.filesystem {
        Filesystem::Bcachefs => &[
            ("bcachefs-tools", "bcachefs tools: the root filesystem's"),
            (
                "bcachefs-dkms",
                "The bcachefs module, built for every kernel",
            ),
        ],
        Filesystem::Ext4 => &[],
        Filesystem::Xfs => &[("xfsprogs", "XFS tools: the root filesystem's")],
        Filesystem::Btrfs => &[("btrfs-progs", "btrfs tools: the root filesystem's")],
        Filesystem::Zfs => &[("zfs-utils", "ZFS tools: the root pool's")],
    };
    v.extend(fs.iter().map(|(p, why)| req(*p, *why)));
    v
}

/// The mirror list package of the optimized repositories for `isa`, if any: v3 and v4
/// are interchangeable, so only the one this CPU uses is installed.
pub fn mirrorlist(isa: IsaLevel) -> Option<&'static str> {
    match isa {
        IsaLevel::Generic => None,
        IsaLevel::V3 => Some("cachyos-v3-mirrorlist"),
        IsaLevel::V4 | IsaLevel::Znver4 => Some("cachyos-v4-mirrorlist"),
    }
}

/// Mirror lists the new system gets from the live system (ranked there): Arch's,
/// CachyOS's, and the optimized repositories' for `isa`.
pub fn mirrorlists(isa: IsaLevel) -> Vec<&'static str> {
    let mut v = vec!["mirrorlist", "cachyos-mirrorlist"];
    v.extend(mirrorlist(isa));
    v
}

/// Adds the optimized CachyOS repositories for `isa` in front of `[cachyos]`, like
/// CachyOS's `detect-architecture` script.
pub fn insert_repos(conf: &str, isa: IsaLevel) -> Result<String> {
    let (repos, list): (&[&str], &str) = match isa {
        IsaLevel::Generic => return Ok(conf.to_owned()),
        IsaLevel::V3 => (
            &["cachyos-v3", "cachyos-extra-v3", "cachyos-core-v3"],
            "cachyos-v3-mirrorlist",
        ),
        IsaLevel::V4 => (
            &["cachyos-v4", "cachyos-extra-v4", "cachyos-core-v4"],
            "cachyos-v4-mirrorlist",
        ),
        IsaLevel::Znver4 => (
            &[
                "cachyos-znver4",
                "cachyos-core-znver4",
                "cachyos-extra-znver4",
            ],
            "cachyos-v4-mirrorlist",
        ),
    };
    let mut out = String::with_capacity(conf.len() + 256);
    let mut done = false;
    for line in conf.split_inclusive('\n') {
        if !done && line.trim_end() == "[cachyos]" {
            for r in repos {
                out.push_str(&format!("[{r}]\nInclude = /etc/pacman.d/{list}\n\n"));
            }
            done = true;
        }
        out.push_str(line);
    }
    if !done {
        return Err(Error::Probe {
            what: "pacman.conf".into(),
            detail: "it has no [cachyos] repository to put the optimized repositories in front of"
                .into(),
        });
    }
    Ok(out)
}

/// Turns the `[multilib]` repository (32-bit libraries) on or off: its section header and
/// `Include` lines are commented out or uncommented. `[multilib-testing]` is left alone.
pub fn set_multilib(conf: &str, on: bool) -> String {
    let mut out = String::with_capacity(conf.len() + 8);
    let mut inside = false;
    for line in conf.split_inclusive('\n') {
        let t = line.trim();
        let bare = t.trim_start_matches('#').trim();
        if bare.starts_with('[') {
            inside = bare == "[multilib]";
        }
        let ours = inside && (bare.starts_with('[') || bare.starts_with("Include"));
        if !ours {
            out.push_str(line);
            continue;
        }
        let nl = if line.ends_with('\n') { "\n" } else { "" };
        if on {
            out.push_str(bare);
        } else {
            out.push('#');
            out.push_str(bare);
        }
        out.push_str(nl);
    }
    out
}

#[cfg(test)]
mod tests;
