//! Required packages and pacman configuration, as CachyOS's online installer does it.

use std::collections::BTreeSet;

use crate::answers::{Answers, Bootloader, Filesystem, module_package};
use crate::error::{Error, Result};
use crate::hardware::{CpuVendor, IsaLevel};

/// The base system: CachyOS Calamares' `pacstrap.conf` `basePackages`, without the tools
/// of filesystems that weren't chosen (btrfs-progs, f2fs-tools, jfsutils, xfsprogs),
/// mdadm, netctl and os-prober (GRUB adds it back). Plus the hidden "CachyOS required"
/// netinstall group, which overlaps it. Also left out, as a minimal system: cryptsetup
/// (systemd pulls it), exfatprogs (a catalog item), logrotate (the journal rotates
/// itself), lvm2 (never used by this installer), s-nail, sysfsutils and texinfo
/// (base-devel pulls it). `sudo` stays: the default `sudo/sudo-rs` item replaces it.
pub const BASE: &[&str] = &[
    "base",
    "base-devel",
    "cachyos-hooks",
    "cachyos-keyring",
    "cachyos-mirrorlist",
    "cachyos-v4-mirrorlist",
    "cachyos-v3-mirrorlist",
    "cachyos-rate-mirrors",
    "cachyos-settings",
    "chwd",
    "device-mapper",
    "diffutils",
    "dosfstools",
    "e2fsprogs",
    "efibootmgr",
    "inetutils",
    "less",
    "linux-firmware",
    "lsb-release",
    "man-db",
    "man-pages",
    "mkinitcpio",
    "perl",
    "python",
    "sudo",
    "usbutils",
    "which",
];

/// Every package pacstrap installs for these answers: base (minus what selected items
/// `replace`), kernels with headers and module packages (the Boot page's and `modules`
/// from picked items), microcode, bootloader and filesystem tools.
pub fn base_packages(
    a: &Answers,
    cpu: CpuVendor,
    replaced: &BTreeSet<String>,
    modules: &BTreeSet<String>,
) -> Vec<String> {
    let zfs = String::from("zfs");
    let mut all: Vec<&String> = a.boot.modules.iter().collect();
    all.extend(modules.iter().filter(|m| !a.boot.modules.contains(m)));
    // A ZFS root needs the module in every kernel.
    if a.filesystem == Filesystem::Zfs && !all.contains(&&zfs) {
        all.push(&zfs);
    }
    let mut v: Vec<String> = BASE
        .iter()
        .filter(|p| !replaced.contains(**p))
        .map(|s| (*s).to_owned())
        .collect();
    for k in &a.boot.kernels {
        v.push(k.clone());
        v.push(format!("{k}-headers"));
        v.extend(all.iter().filter_map(|m| module_package(k, m)));
    }
    v.push(
        match cpu {
            CpuVendor::Intel => "intel-ucode",
            CpuVendor::Amd => "amd-ucode",
        }
        .to_owned(),
    );
    let more: &[&str] = match a.boot.loader {
        Bootloader::SystemdBoot => &["systemd-boot-manager"],
        // Calamares installs limine-entry-tool and swaps it for the mkinitcpio hook
        // afterwards; the hook provides the entry tool, so install it directly.
        Bootloader::Limine => &["limine", "limine-mkinitcpio-hook"],
        Bootloader::Grub => &["grub", "grub-hook", "cachyos-grub-theme", "os-prober"],
    };
    v.extend(more.iter().map(|s| (*s).to_owned()));
    let fs: &[&str] = match a.filesystem {
        Filesystem::Bcachefs => &["bcachefs-tools", "bcachefs-dkms"],
        Filesystem::Ext4 => &[],
        Filesystem::Xfs => &["xfsprogs"],
        Filesystem::Btrfs => &["btrfs-progs"],
        Filesystem::Zfs => &["zfs-utils"],
    };
    v.extend(fs.iter().map(|s| (*s).to_owned()));
    v
}

/// Mirror lists the live system ranks and the new system gets.
pub const MIRRORLISTS: &[&str] = &[
    "mirrorlist",
    "cachyos-mirrorlist",
    "cachyos-v3-mirrorlist",
    "cachyos-v4-mirrorlist",
];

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
