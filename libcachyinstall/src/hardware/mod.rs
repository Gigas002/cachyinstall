//! Facts about the machine: disks, firmware, CPU, and the lists the locale screens offer.
//!
//! The parsers are pure; [`probe`] runs the tools and reads the files. [`Hardware::demo`]
//! is the fake machine of `--demo`.

use std::path::Path;
use std::process::Command;

use serde::Deserialize;

use crate::error::{Error, Result};

/// CPU vendor, for the microcode package.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CpuVendor {
    /// GenuineIntel.
    Intel,
    /// AuthenticAMD (and anything else, as CachyOS's installer does).
    Amd,
}

/// The best CachyOS repository level the CPU runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum IsaLevel {
    /// Plain x86-64: only the generic repos.
    Generic,
    /// x86-64-v3 repos.
    V3,
    /// x86-64-v4 repos.
    V4,
    /// Zen 4/5 repos.
    Znver4,
}

impl IsaLevel {
    /// Display name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Generic => "x86-64",
            Self::V3 => "x86-64-v3",
            Self::V4 => "x86-64-v4",
            Self::Znver4 => "znver4",
        }
    }
}

/// A partition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Partition {
    /// `/dev/...`.
    pub path: String,
    /// Bytes.
    pub size: u64,
    /// Filesystem, if any.
    pub fstype: Option<String>,
    /// Filesystem label.
    pub label: Option<String>,
    /// Mounted (or active swap).
    pub mounted: bool,
}

/// A whole disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disk {
    /// `/dev/...`.
    pub path: String,
    /// Model, or empty.
    pub model: String,
    /// Bytes.
    pub size: u64,
    /// Spinning disk.
    pub rotational: bool,
    /// Removable (USB sticks, card readers).
    pub removable: bool,
    /// Transport: nvme, sata, usb, ...
    pub transport: String,
    /// Something on it is mounted, or it holds the live system.
    pub in_use: bool,
    /// Its partitions.
    pub partitions: Vec<Partition>,
}

/// Everything the installer needs to know about the machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hardware {
    /// Booted with UEFI.
    pub uefi: bool,
    /// CPU vendor.
    pub cpu: CpuVendor,
    /// Repository level.
    pub isa: IsaLevel,
    /// Disks that could be installed to.
    pub disks: Vec<Disk>,
    /// Supported locales (`en_US.UTF-8`, ...), UTF-8 only. Empty: anything goes.
    pub locales: Vec<String>,
    /// Console keymaps. Empty: anything goes.
    pub keymaps: Vec<String>,
    /// Timezones. Empty: anything goes.
    pub timezones: Vec<String>,
    /// Connected monitors, laptop panel first.
    pub monitors: Vec<Monitor>,
}

/// A connected display.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Monitor {
    /// Connector name, as compositors call it (`DP-3`, `eDP-1`).
    pub name: String,
    /// Preferred mode (`2560x1440`); empty when unknown.
    pub mode: String,
}

/// Monitors from `/sys/class/drm` entries: `(entry name, status, modes)`, where the
/// entry is `card<N>-<connector>` and `modes` lists the preferred mode first.
pub fn parse_drm(entries: &[(String, String, String)]) -> Vec<Monitor> {
    let mut v: Vec<Monitor> = entries
        .iter()
        .filter(|(_, status, _)| status.trim() == "connected")
        .filter_map(|(entry, _, modes)| {
            let (card, name) = entry.split_once('-')?;
            card.strip_prefix("card")?.parse::<u32>().ok()?;
            Some(Monitor {
                name: name.to_owned(),
                mode: modes.lines().next().unwrap_or("").trim().to_owned(),
            })
        })
        .collect();
    // Laptop panels (eDP, LVDS, DSI) first, then by name.
    v.sort_by_key(|m| {
        let internal = ["eDP", "LVDS", "DSI"].iter().any(|p| m.name.starts_with(p));
        (!internal, m.name.clone())
    });
    v.dedup_by(|a, b| a.name == b.name);
    v
}

/// Connected monitors, from `/sys/class/drm`; none when it can't be read.
pub fn probe_monitors() -> Vec<Monitor> {
    let Ok(dir) = std::fs::read_dir("/sys/class/drm") else {
        return Vec::new();
    };
    let entries: Vec<(String, String, String)> = dir
        .filter_map(std::result::Result::ok)
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let status = std::fs::read_to_string(e.path().join("status")).ok()?;
            let modes = std::fs::read_to_string(e.path().join("modes")).unwrap_or_default();
            Some((name, status, modes))
        })
        .collect();
    parse_drm(&entries)
}

impl Hardware {
    /// A disk by path.
    pub fn disk(&self, path: &str) -> Option<&Disk> {
        self.disks.iter().find(|d| d.path == path)
    }

    /// A partition by path, with its disk.
    pub fn partition(&self, path: &str) -> Option<(&Disk, &Partition)> {
        self.disks
            .iter()
            .find_map(|d| d.partitions.iter().find(|p| p.path == path).map(|p| (d, p)))
    }

    /// The fake machine of `--demo`: UEFI, a Zen 4 CPU, an NVMe drive with Windows on
    /// it, an empty SATA SSD, a big HDD and the USB stick the live system runs from.
    pub fn demo() -> Self {
        let gib = 1u64 << 30;
        let part = |path: &str, size: u64, fstype: Option<&str>, label: Option<&str>| Partition {
            path: path.into(),
            size,
            fstype: fstype.map(Into::into),
            label: label.map(Into::into),
            mounted: false,
        };
        Self {
            uefi: true,
            cpu: CpuVendor::Amd,
            isa: IsaLevel::Znver4,
            disks: vec![
                Disk {
                    path: "/dev/nvme0n1".into(),
                    model: "Samsung SSD 990 PRO 1TB".into(),
                    size: 1000 * gib,
                    rotational: false,
                    removable: false,
                    transport: "nvme".into(),
                    in_use: false,
                    partitions: vec![
                        part("/dev/nvme0n1p1", gib / 4, Some("vfat"), Some("SYSTEM")),
                        part("/dev/nvme0n1p2", gib / 64, None, None),
                        part("/dev/nvme0n1p3", 500 * gib, Some("ntfs"), Some("Windows")),
                        part("/dev/nvme0n1p4", 499 * gib, Some("bcachefs"), Some("old")),
                    ],
                },
                Disk {
                    path: "/dev/sda".into(),
                    model: "CT500MX500SSD1".into(),
                    size: 500 * gib,
                    rotational: false,
                    removable: false,
                    transport: "sata".into(),
                    in_use: false,
                    partitions: vec![],
                },
                Disk {
                    path: "/dev/sdb".into(),
                    model: "WDC WD40EFRX-68N".into(),
                    size: 4000 * gib,
                    rotational: true,
                    removable: false,
                    transport: "sata".into(),
                    in_use: false,
                    partitions: vec![part("/dev/sdb1", 4000 * gib, Some("ext4"), Some("data"))],
                },
                Disk {
                    path: "/dev/sdc".into(),
                    model: "SanDisk Ultra".into(),
                    size: 32 * gib,
                    rotational: false,
                    removable: true,
                    transport: "usb".into(),
                    in_use: true,
                    partitions: vec![part(
                        "/dev/sdc1",
                        3 * gib,
                        Some("iso9660"),
                        Some("COS_202611"),
                    )],
                },
            ],
            locales: [
                "en_US.UTF-8",
                "en_GB.UTF-8",
                "de_DE.UTF-8",
                "ja_JP.UTF-8",
                "ru_RU.UTF-8",
            ]
            .map(String::from)
            .to_vec(),
            keymaps: ["us", "uk", "de-latin1", "jp106", "ru", "dvorak"]
                .map(String::from)
                .to_vec(),
            timezones: [
                "UTC",
                "America/New_York",
                "Asia/Tokyo",
                "Europe/Berlin",
                "Europe/Moscow",
            ]
            .map(String::from)
            .to_vec(),
            monitors: vec![
                Monitor {
                    name: "eDP-1".into(),
                    mode: "2560x1600".into(),
                },
                Monitor {
                    name: "DP-2".into(),
                    mode: "3840x2160".into(),
                },
            ],
        }
    }
}

#[derive(Deserialize)]
struct LsblkOut {
    blockdevices: Vec<LsblkDev>,
}

#[derive(Deserialize)]
struct LsblkDev {
    path: String,
    #[serde(rename = "type")]
    kind: String,
    size: Option<u64>,
    model: Option<String>,
    #[serde(default)]
    rota: bool,
    #[serde(default)]
    rm: bool,
    tran: Option<String>,
    fstype: Option<String>,
    label: Option<String>,
    #[serde(default)]
    mountpoints: Vec<Option<String>>,
    #[serde(default)]
    children: Vec<LsblkDev>,
}

impl LsblkDev {
    fn mounted(&self) -> bool {
        self.mountpoints.iter().any(Option::is_some)
    }

    /// Mounted, live media, or anything below it is.
    fn busy(&self) -> bool {
        self.mounted()
            || self.fstype.as_deref() == Some("iso9660")
            || self.children.iter().any(LsblkDev::busy)
    }
}

/// The lsblk command whose output [`parse_lsblk`] reads.
pub const LSBLK: &[&str] = &[
    "lsblk",
    "--json",
    "--bytes",
    "-o",
    "PATH,TYPE,SIZE,MODEL,ROTA,RM,TRAN,FSTYPE,LABEL,MOUNTPOINTS",
];

/// Disks from `lsblk` JSON. zram, loop and optical devices are left out.
pub fn parse_lsblk(json: &str) -> Result<Vec<Disk>> {
    let out: LsblkOut = serde_json::from_str(json).map_err(|e| Error::Probe {
        what: "lsblk output".into(),
        detail: e.to_string(),
    })?;
    Ok(out
        .blockdevices
        .into_iter()
        .filter(|d| d.kind == "disk" && !d.path.starts_with("/dev/zram") && d.size.unwrap_or(0) > 0)
        .map(|d| Disk {
            in_use: d.busy(),
            path: d.path,
            model: clean(d.model.unwrap_or_default().trim()),
            size: d.size.unwrap_or(0),
            rotational: d.rota,
            removable: d.rm,
            transport: d.tran.unwrap_or_default(),
            partitions: d
                .children
                .into_iter()
                .filter(|c| c.kind == "part")
                .map(|c| Partition {
                    mounted: c.busy(),
                    path: c.path,
                    size: c.size.unwrap_or(0),
                    fstype: c.fstype,
                    label: c.label.map(|l| clean(&l)),
                })
                .collect(),
        })
        .collect())
}

/// Control characters out of text that reaches the terminal (models, labels).
fn clean(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

/// Vendor from `/proc/cpuinfo`.
pub fn parse_cpu_vendor(cpuinfo: &str) -> CpuVendor {
    let intel = cpuinfo
        .lines()
        .find(|l| l.starts_with("vendor_id"))
        .is_some_and(|l| l.contains("GenuineIntel"));
    if intel {
        CpuVendor::Intel
    } else {
        CpuVendor::Amd
    }
}

/// Repository level, from `/proc/cpuinfo` and `ld-linux-x86-64.so.2 --help`; the same
/// rules as CachyOS's `detect-architecture` script.
pub fn parse_isa_level(cpuinfo: &str, ld_help: &str) -> IsaLevel {
    if is_zen45(cpuinfo) {
        return IsaLevel::Znver4;
    }
    // "  x86-64-v4 (supported, searched)" vs. a plain "  x86-64-v4" when unsupported.
    let supported = |level: &str| {
        ld_help
            .lines()
            .any(|l| l.trim_start().starts_with(&format!("{level} (")) && l.contains("supported"))
    };
    if supported("x86-64-v4") {
        IsaLevel::V4
    } else if supported("x86-64-v3") {
        IsaLevel::V3
    } else {
        IsaLevel::Generic
    }
}

fn cpuinfo_field<'a>(cpuinfo: &'a str, key: &str) -> Option<&'a str> {
    cpuinfo.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        (k.trim() == key).then(|| v.trim())
    })
}

fn is_zen45(cpuinfo: &str) -> bool {
    let has_avx512 = cpuinfo_field(cpuinfo, "flags")
        .is_some_and(|f| f.split_whitespace().any(|x| x == "avx512f"));
    let num = |k| cpuinfo_field(cpuinfo, k).and_then(|v| v.parse::<u32>().ok());
    let (Some(family), Some(model)) = (num("cpu family"), num("model")) else {
        return false;
    };
    has_avx512
        && match family {
            0x19 => (0x10..=0x1f).contains(&model) || (0x60..=0xaf).contains(&model),
            0x1a => true,
            _ => false,
        }
}

/// UTF-8 locales from glibc's `SUPPORTED` file (`en_US.UTF-8 UTF-8`).
pub fn parse_supported_locales(text: &str) -> Vec<String> {
    let mut v: Vec<String> = text
        .lines()
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            let name = it.next()?;
            (it.next() == Some("UTF-8") && !name.starts_with('#')).then(|| name.to_owned())
        })
        .collect();
    v.sort();
    v.dedup();
    v
}

/// One name per line (`localectl list-keymaps`, `timedatectl list-timezones`).
pub fn parse_lines(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.contains(char::is_control))
        .map(str::to_owned)
        .collect()
}

fn run(cmd: &[&str]) -> Result<String> {
    let out = Command::new(cmd[0])
        .args(&cmd[1..])
        .output()
        .map_err(|e| Error::Command {
            command: cmd.join(" "),
            detail: e.to_string(),
        })?;
    if !out.status.success() {
        return Err(Error::Command {
            command: cmd.join(" "),
            detail: format!(
                "{}: {}",
                out.status,
                String::from_utf8_lossy(&out.stderr).trim()
            ),
        });
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn read(path: &str) -> Result<String> {
    std::fs::read(path)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .map_err(|e| Error::io("cannot read", path, e))
}

/// The locale, keymap and timezone lists of this system; empty lists where a source is
/// missing. Used by real mode and by `--demo` when available.
pub fn probe_lists() -> (Vec<String>, Vec<String>, Vec<String>) {
    let locales = read("/usr/share/i18n/SUPPORTED")
        .map(|t| parse_supported_locales(&t))
        .unwrap_or_default();
    let keymaps = run(&["localectl", "list-keymaps"])
        .map(|t| parse_lines(&t))
        .unwrap_or_default();
    let timezones = run(&["timedatectl", "list-timezones"])
        .map(|t| parse_lines(&t))
        .unwrap_or_default();
    (locales, keymaps, timezones)
}

/// Probes the real machine.
pub fn probe() -> Result<Hardware> {
    let disks = probe_disks()?;
    let cpuinfo = read("/proc/cpuinfo")?;
    let ld = run(&["/lib/ld-linux-x86-64.so.2", "--help"]).unwrap_or_default();
    let (locales, keymaps, timezones) = probe_lists();
    Ok(Hardware {
        uefi: Path::new("/sys/firmware/efi").exists(),
        cpu: parse_cpu_vendor(&cpuinfo),
        isa: parse_isa_level(&cpuinfo, &ld),
        disks,
        locales,
        keymaps,
        timezones,
        monitors: probe_monitors(),
    })
}

/// The disks and their partitions, as `lsblk` sees them now (after partitioning).
pub fn probe_disks() -> Result<Vec<Disk>> {
    parse_lsblk(&run(LSBLK)?)
}

#[cfg(test)]
mod tests;
