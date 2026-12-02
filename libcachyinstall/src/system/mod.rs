//! Contents of the configuration files the installer writes into the new system.

use crate::answers::{Answers, Filesystem};
use crate::hardware::CpuVendor;

/// Groups the user joins. Only `wheel` (sudo): CachyOS Calamares' `users.conf` also adds
/// rfkill, sys, users, lp, video, network, storage and audio, groups from before
/// systemd-logind, which now grants the seat's user access to those devices (see the Arch
/// wiki's "Users and groups", pre-systemd groups).
pub const USER_GROUPS: &[&str] = &["wheel"];

/// Where the bcachefs module check is installed in the new system.
pub const BCACHEFS_CHECK_PATH: &str = "/usr/local/lib/cachyinstall/bcachefs-dkms-check";
/// The check: builds a missing bcachefs module with known fixes; fails if one is still missing.
pub const BCACHEFS_CHECK: &str = include_str!("bcachefs-dkms-check.sh");
/// The pacman hook running the check after DKMS (70-*) and before mkinitcpio (90-*).
pub const BCACHEFS_HOOK_PATH: &str = "/etc/pacman.d/hooks/71-bcachefs-dkms-check.hook";
/// Its triggers are DKMS's own.
pub const BCACHEFS_HOOK: &str = "\
# Installed by cachyinstall: after DKMS, make sure every kernel has a bcachefs module
# (the root filesystem). Remove this file to turn the check off.
[Trigger]
Operation = Install
Operation = Upgrade
Type = Path
Target = usr/src/*/dkms.conf
Target = usr/lib/modules/*/build/include/
Target = usr/lib/modules/*/modules.alias

[Action]
Description = Checking that every kernel has a bcachefs module...
Depends = dkms
When = PostTransaction
Exec = /usr/local/lib/cachyinstall/bcachefs-dkms-check
";

/// Units every install enables (CachyOS's `services-systemd.conf`, those that are in the
/// base system). Catalog items add their own.
pub const BASE_SERVICES: &[&str] = &["systemd-timesyncd.service", "fstrim.timer"];

/// mkinitcpio HOOKS, by CachyOS's rules: no systemd hook with bcachefs or ZFS (their
/// hooks need the udev-based init; bcachefs's unlocks encrypted roots), no `kms`.
pub fn mkinitcpio_hooks(fs: Filesystem, plymouth: bool) -> Vec<&'static str> {
    let mut h = match fs {
        Filesystem::Bcachefs | Filesystem::Zfs => vec![
            "base",
            "udev",
            "autodetect",
            "microcode",
            "modconf",
            "block",
            "keyboard",
            "keymap",
            "consolefont",
        ],
        Filesystem::Ext4 | Filesystem::Xfs | Filesystem::Btrfs => vec![
            "base",
            "systemd",
            "autodetect",
            "microcode",
            "modconf",
            "block",
            "keyboard",
            "sd-vconsole",
        ],
    };
    if plymouth {
        h.push("plymouth");
    }
    if fs == Filesystem::Bcachefs {
        h.push("bcachefs");
    }
    if fs == Filesystem::Zfs {
        // ZFS imports and mounts the pool itself and has no fsck.
        h.extend(["zfs", "filesystems"]);
        return h;
    }
    h.extend(["filesystems", "fsck"]);
    h
}

/// The mkinitcpio drop-in with the hooks. bcachefs also gets its mount helper, which
/// assembles multi-device filesystems from the members it finds.
pub fn mkinitcpio_conf(fs: Filesystem, plymouth: bool) -> String {
    let mut s = format!(
        "# Written by cachyinstall.\nHOOKS=({})\n",
        mkinitcpio_hooks(fs, plymouth).join(" ")
    );
    if fs == Filesystem::Bcachefs {
        s.push_str("BINARIES+=(mount.bcachefs)\n");
    }
    s
}

/// btrfs subvolumes (CachyOS Calamares' layout) and where they are mounted. No `@tmp`:
/// /tmp is a tmpfs. `@swap` holds the swap file, when there is one: a swap file can't be
/// in a subvolume that gets snapshotted.
pub fn btrfs_subvolumes(swap_file: bool) -> Vec<(&'static str, &'static str)> {
    let mut v = vec![
        ("@", "/"),
        ("@home", "/home"),
        ("@root", "/root"),
        ("@srv", "/srv"),
        ("@cache", "/var/cache"),
        ("@log", "/var/log"),
    ];
    if swap_file {
        v.push(("@swap", "/swap"));
    }
    v
}

/// The ZFS pool, as CachyOS's Calamares names it.
pub const ZFS_POOL: &str = "zpcachyos";

/// The ZFS root dataset.
pub const ZFS_ROOT: &str = "zpcachyos/ROOT/cos/root";

/// ZFS datasets after the root, with their mount points (CachyOS Calamares' layout).
pub const ZFS_DATASETS: &[(&str, &str)] = &[
    ("zpcachyos/ROOT/cos/home", "/home"),
    ("zpcachyos/ROOT/cos/varcache", "/var/cache"),
    ("zpcachyos/ROOT/cos/varlog", "/var/log"),
];

/// How the kernel finds the root, for bootloaders whose entries the installer writes
/// (Limine): the @ subvolume on btrfs, the root dataset on ZFS. sdboot-manage and
/// grub-mkconfig work it out themselves.
pub fn root_param(fs: Filesystem, uuid: &str) -> String {
    match fs {
        Filesystem::Btrfs => format!("root=UUID={uuid} rootflags=subvol=/@"),
        Filesystem::Zfs => format!("zfs={ZFS_ROOT}"),
        _ => format!("root=UUID={uuid}"),
    }
}

/// Mount options of btrfs subvolumes, as CachyOS's Calamares mounts them.
pub const BTRFS_OPTIONS: &str = "noatime,compress=zstd";

/// The kernel command line besides `root=` (and `rw`): the typed parameters, splash,
/// zswap, `amd_pstate` on AMD and `mitigations=off`.
pub fn kernel_params(a: &Answers, cpu: CpuVendor, plymouth: bool) -> String {
    let mut p: Vec<String> = a
        .boot
        .cmdline
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    if plymouth && !p.iter().any(|x| x == "splash") {
        p.push("splash".into());
    }
    let mut auto: Vec<String> = a
        .swap
        .kernel_params()
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    if cpu == CpuVendor::Amd && !a.boot.amd_pstate.is_empty() {
        auto.push(format!("amd_pstate={}", a.boot.amd_pstate));
    }
    if a.boot.mitigations_off {
        auto.push("mitigations=off".into());
    }
    // What the user typed wins over the same parameter set here.
    for z in auto {
        let key = z.split('=').next().unwrap_or(&z).to_owned();
        if !p.iter().any(|x| x.split('=').next() == Some(key.as_str())) {
            p.push(z);
        }
    }
    p.join(" ")
}

/// `/etc/locale.gen` lines to enable.
pub fn locale_gen(a: &Answers) -> String {
    let mut v = vec![a.locale.lang.as_str()];
    if !a.locale.formats.is_empty() && a.locale.formats != a.locale.lang {
        v.push(&a.locale.formats);
    }
    if !v.contains(&"en_US.UTF-8") {
        // Tools and scripts assume it exists.
        v.push("en_US.UTF-8");
    }
    v.iter().map(|l| format!("{l} UTF-8\n")).collect()
}

/// `/etc/locale.conf`.
pub fn locale_conf(a: &Answers) -> String {
    let mut s = format!("LANG={}\n", a.locale.lang);
    let f = &a.locale.formats;
    if !f.is_empty() && *f != a.locale.lang {
        for var in [
            "LC_ADDRESS",
            "LC_IDENTIFICATION",
            "LC_MEASUREMENT",
            "LC_MONETARY",
            "LC_NAME",
            "LC_NUMERIC",
            "LC_PAPER",
            "LC_TELEPHONE",
            "LC_TIME",
        ] {
            s.push_str(&format!("{var}={f}\n"));
        }
    }
    s
}

/// `/etc/vconsole.conf`.
pub fn vconsole_conf(a: &Answers) -> String {
    format!("KEYMAP={}\n", a.locale.keymap)
}

/// `/etc/hosts`.
pub fn hosts(hostname: &str) -> String {
    format!(
        "127.0.0.1\tlocalhost\n::1\t\tlocalhost\n127.0.1.1\t{hostname}.localdomain\t{hostname}\n"
    )
}

/// One fstab line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FstabEntry {
    /// `UUID=...` or another source.
    pub source: String,
    /// Mount point.
    pub target: String,
    /// Filesystem type.
    pub fstype: String,
    /// Options.
    pub options: String,
    /// fsck pass.
    pub pass: u8,
}

/// The root entries: `/`, and on btrfs every other subvolume. Multi-device bcachefs uses
/// `OLD_BLKID_UUID=`, so systemd leaves the device lookup to the bcachefs mount helper
/// (bcachefs-mount(8)).
pub fn root_entries(
    fs: Filesystem,
    uuid: &str,
    members: usize,
    swap_file: bool,
) -> Vec<FstabEntry> {
    match fs {
        // ZFS mounts its datasets itself.
        Filesystem::Zfs => return Vec::new(),
        Filesystem::Btrfs => {}
        _ => return vec![root_entry(fs, uuid, members)],
    }
    btrfs_subvolumes(swap_file)
        .into_iter()
        .map(|(sv, at)| FstabEntry {
            source: format!("UUID={uuid}"),
            target: at.into(),
            fstype: "btrfs".into(),
            options: format!("subvol=/{sv},{BTRFS_OPTIONS}"),
            pass: 0,
        })
        .collect()
}

fn root_entry(fs: Filesystem, uuid: &str, members: usize) -> FstabEntry {
    let source = if fs == Filesystem::Bcachefs && members > 1 {
        format!("OLD_BLKID_UUID={uuid}")
    } else {
        format!("UUID={uuid}")
    };
    FstabEntry {
        source,
        target: "/".into(),
        fstype: fs.name().into(),
        options: "defaults,noatime".into(),
        // bcachefs and XFS check themselves at mount time.
        pass: u8::from(fs == Filesystem::Ext4),
    }
}

/// The ESP entry.
pub fn esp_entry(uuid: &str) -> FstabEntry {
    FstabEntry {
        source: format!("UUID={uuid}"),
        target: "/boot".into(),
        fstype: "vfat".into(),
        options: "defaults,umask=0077".into(),
        pass: 2,
    }
}

/// Where the swap file goes (zswap + swap file).
pub const SWAP_FILE: &str = "/swapfile";

/// The swap file of a btrfs root, in its own subvolume.
pub const BTRFS_SWAP_FILE: &str = "/swap/swapfile";

/// Where the swap file goes on `fs`.
pub fn swap_file(fs: Filesystem) -> &'static str {
    if fs == Filesystem::Btrfs {
        BTRFS_SWAP_FILE
    } else {
        SWAP_FILE
    }
}

/// A swap entry: a partition's `UUID=...` or the swap file.
pub fn swap_entry(source: &str) -> FstabEntry {
    FstabEntry {
        source: source.to_owned(),
        target: "none".into(),
        fstype: "swap".into(),
        options: "defaults".into(),
        pass: 0,
    }
}

/// `/etc/fstab`, with `/tmp` on tmpfs (what CachyOS's fstab module does on SSDs).
pub fn fstab(entries: &[FstabEntry]) -> String {
    let mut s = String::from(
        "# /etc/fstab, written by cachyinstall.\n# <source> <target> <type> <options> <dump> <pass>\n",
    );
    for e in entries {
        s.push_str(&format!(
            "{} {} {} {} 0 {}\n",
            e.source, e.target, e.fstype, e.options, e.pass
        ));
    }
    s.push_str("tmpfs /tmp tmpfs defaults,noatime,mode=1777 0 0\n");
    s
}

/// Replaces every occurrence of each `from` with its `to`, all in one pass: text a
/// pair put in is never replaced again, and at one position the first pair wins.
pub fn replace_all(text: &str, pairs: &[(String, String)]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    'outer: while i < text.len() {
        for (from, to) in pairs {
            if !from.is_empty() && text[i..].starts_with(from.as_str()) {
                out.push_str(to);
                i += from.len();
                continue 'outer;
            }
        }
        let c = text[i..].chars().next().expect("i is on a char boundary");
        out.push(c);
        i += c.len_utf8();
    }
    out
}

/// `template` with its `{name}` placeholders filled from `vars`; `None` when one has no
/// value.
pub fn fill(template: &str, vars: &[(&str, Option<String>)]) -> Option<String> {
    let mut s = template.to_owned();
    for (k, v) in vars {
        if s.contains(k) {
            s = s.replace(k, v.as_deref()?);
        }
    }
    Some(s)
}

/// Sets `KEY="value"` in a shell-style config file, replacing an existing (or
/// commented-out) assignment, or appending one.
pub fn set_shell_var(text: &str, key: &str, value: &str) -> String {
    let line = format!("{key}=\"{value}\"");
    let is_key = |l: &str| {
        let t = l.trim_start().trim_start_matches('#').trim_start();
        t.strip_prefix(key).is_some_and(|r| r.starts_with('='))
    };
    let mut out = String::with_capacity(text.len() + line.len() + 1);
    let mut done = false;
    for l in text.lines() {
        // Replace the first live assignment; else the first commented one.
        if !done && is_key(l) && !l.trim_start().starts_with('#') {
            out.push_str(&line);
            done = true;
        } else {
            out.push_str(l);
        }
        out.push('\n');
    }
    if !done {
        let mut replaced = String::with_capacity(out.len());
        for l in out.lines() {
            if !done && is_key(l) {
                replaced.push_str(&line);
                done = true;
            } else {
                replaced.push_str(l);
            }
            replaced.push('\n');
        }
        out = replaced;
    }
    if !done {
        out.push_str(&line);
        out.push('\n');
    }
    out
}

/// `/boot/limine.conf` as CachyOS's installer starts it; `limine-update` fills in the
/// entries below the `/+CachyOS` header.
pub fn limine_conf(machine_id: &str) -> String {
    format!(
        "timeout: 5\ndefault_entry: 2\nremember_last_entry: yes\n\ncomment: machine-id={machine_id}\n/+CachyOS\n"
    )
}

/// `/etc/default/limine`. `BOOT_ORDER` lists the kernels in the order they were picked:
/// limine-entry-tool's default (`*`) keeps insertion order, which put the LTS kernel
/// first.
pub fn limine_default(root: &str, params: &str, kernels: &[String]) -> String {
    let mut order: Vec<&str> = kernels.iter().map(String::as_str).collect();
    order.extend(["*", "*fallback", "Snapshots"]);
    format!(
        "ESP_PATH=\"/boot\"\nKERNEL_CMDLINE[default]+=\"{root} rw {params}\"\nBOOT_ORDER=\"{}\"\n",
        order.join(", ")
    )
}

#[cfg(test)]
mod tests;
