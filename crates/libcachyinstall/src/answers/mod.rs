//! What the user chose: everything the plan is built from.
//!
//! Answers round-trip through TOML (`--answers`, F2 in the TUI). Passwords are never
//! written: a file carries crypt(3) hashes (`*_hash`) at most, and the TUI keeps typed
//! passwords in [`Secret`]s that serialization skips.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::bcachefs::BcachefsOptions;
use crate::catalog::{Catalog, ItemRef, is_package_name};
use crate::error::{Error, Result};
use crate::hardware::Hardware;
use crate::mkfs::{BtrfsOptions, Ext4Options, XfsOptions, ZfsOptions};

/// Kernels the installer offers. Each is installed with its `-headers` package, which the
/// bcachefs DKMS module needs.
pub const KERNELS: &[&str] = &[
    "linux-cachyos",
    "linux-cachyos-lts",
    "linux-cachyos-bore",
    "linux-cachyos-eevdf",
    "linux-cachyos-bmq",
    "linux-cachyos-rt-bore",
    "linux-cachyos-server",
    "linux-cachyos-hardened",
    "linux-cachyos-gcc",
    "linux-cachyos-rc",
];

/// Module packages built for the CachyOS kernels (`<kernel>-<module>`), with a line about
/// each. They are installed for every picked kernel that has one.
pub const KERNEL_MODULES: &[(&str, &str)] = &[
    (
        "nvidia-open",
        "NVIDIA's open kernel modules, prebuilt per kernel (Turing / GTX 16xx and newer)",
    ),
    (
        "nvidia-580xx",
        "NVIDIA's 580 legacy modules, prebuilt per kernel (Maxwell, Pascal, Volta)",
    ),
    ("zfs", "OpenZFS, prebuilt per kernel"),
];

/// Kernels without a module package (`<kernel>-<module>` isn't in the repositories).
const MISSING_MODULES: &[(&str, &str)] = &[("linux-cachyos-rt-bore", "zfs")];

/// The module package of `module` for `kernel`, when the repositories have one.
pub fn module_package(kernel: &str, module: &str) -> Option<String> {
    (!MISSING_MODULES.contains(&(kernel, module))).then(|| format!("{kernel}-{module}"))
}

/// Smallest root filesystem (MiB): the base system, two kernels with headers, and room.
pub const MIN_ROOT_MIB: u64 = 8 * 1024;

/// The package whose home folders `home_dirs` configures.
pub const XDG_USER_DIRS: &str = "xdg-user-dirs";

/// Smallest extra device of a bcachefs filesystem.
const MIN_DEVICE: u64 = 1 << 30;
/// Smallest reused EFI partition: it holds the kernels and initramfs images (`/boot`).
const MIN_ESP_REUSED: u64 = 256 << 20;

/// Usernames that already exist on a fresh system or have special meaning.
const RESERVED_USERS: &[&str] = &[
    "root",
    "bin",
    "daemon",
    "mail",
    "ftp",
    "http",
    "nobody",
    "dbus",
    "polkitd",
    "git",
    "systemd-coredump",
    "systemd-network",
    "systemd-oom",
    "systemd-journal-remote",
    "systemd-resolve",
    "systemd-timesync",
    "tss",
    "uuidd",
    "avahi",
    "greeter",
    "alpm",
];

/// A password or passphrase typed in the TUI. Never printed, logged or serialized.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    /// Wraps a value.
    pub fn new(s: impl Into<String>) -> Self {
        Self(s.into())
    }

    /// The value, for feeding to a process's stdin.
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// Whether nothing was typed.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(<hidden>)")
    }
}

/// All answers.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields, default)]
pub struct Answers {
    /// Language, formats, keymap, timezone.
    pub locale: Locale,
    /// The machine's name.
    pub hostname: String,
    /// The user account.
    pub user: User,
    /// Partitioning.
    pub disk: Layout,
    /// Root filesystem.
    pub filesystem: Filesystem,
    /// bcachefs options (used when `filesystem = "bcachefs"`).
    pub bcachefs: BcachefsOptions,
    /// ext4 options (used when `filesystem = "ext4"`).
    pub ext4: Ext4Options,
    /// XFS options (used when `filesystem = "xfs"`).
    pub xfs: XfsOptions,
    /// btrfs options (used when `filesystem = "btrfs"`).
    pub btrfs: BtrfsOptions,
    /// ZFS pool options (used when `filesystem = "zfs"`).
    pub zfs: ZfsOptions,
    /// Swap.
    pub swap: Swap,
    /// Environment variables for every user's session, `KEY=value` lines of
    /// `/etc/environment.d/50-cachyinstall.conf` (`$HOME` and `$PATH` expand).
    pub environment: Vec<String>,
    /// Home folders xdg-user-dirs creates (used when it is selected).
    pub home_dirs: HomeDirs,
    /// Where git repositories (PKGBUILDs, configs) are cloned, relative to the home.
    /// Empty: `repos` in the documents folder.
    pub repos_dir: String,
    /// Bootloader and kernels.
    pub boot: Boot,
    /// Optional software.
    pub packages: Packages,
    /// journald's `SystemMaxUse` (`500M`); empty keeps cachyos-settings' 50M.
    pub journal_max_use: String,
    /// Rank mirrors before installing (`cachyos-rate-mirrors`), as CachyOS does.
    pub rank_mirrors: bool,
    /// Turn on the `[multilib]` repository (32-bit libraries). Off by default; catalog
    /// items marked `multilib` need it.
    pub multilib: bool,
}

/// Whether `s` is a journald size: digits with an optional K/M/G/T suffix or `%`, or
/// empty.
pub fn journal_size_ok(s: &str) -> bool {
    let digits = s.trim_end_matches(['K', 'M', 'G', 'T', '%']);
    s.is_empty()
        || (!digits.is_empty()
            && digits.bytes().all(|b| b.is_ascii_digit())
            && s.len() - digits.len() <= 1)
}

/// journald's drop-in, when a size is set.
pub const JOURNALD_FILE: &str = "/etc/systemd/journald.conf.d/50-cachyinstall.conf";

/// The sysctl drop-in for [`Boot::split_lock_mitigate`].
pub const SYSCTL_FILE: &str = "/etc/sysctl.d/99-cachyinstall.conf";

/// Where [`Answers::environment`] goes for PAM logins (consoles, greetd, ssh): appended to
/// pam_env's file, which every login reads whatever the shell.
pub const PAM_ENV_FILE: &str = "/etc/security/pam_env.conf";

/// What `$PATH` stands for in pam_env, where the login's own PATH isn't set yet: Arch's.
pub const DEFAULT_PATH: &str = "/usr/local/sbin:/usr/local/bin:/usr/bin";

/// One `KEY=value` line in pam_env.conf's syntax: `KEY DEFAULT="value"`, `$HOME` as
/// `@{HOME}`, `$PATH` as [`DEFAULT_PATH`], other `$VAR`s as `${VAR}`, quotes and
/// backslashes escaped.
pub fn pam_env_line(line: &str) -> Option<String> {
    let (k, v) = line.split_once('=')?;
    let mut out = String::new();
    let mut rest = v;
    while let Some(c) = rest.chars().next() {
        if c == '$' {
            let after = &rest[1..];
            let (name, len) = if let Some(inner) = after.strip_prefix('{') {
                match inner.find('}') {
                    Some(e) => (&inner[..e], e + 3),
                    None => ("", 1),
                }
            } else {
                let e = after
                    .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .unwrap_or(after.len());
                (&after[..e], e + 1)
            };
            match name {
                "" => out.push_str("\\$"),
                "HOME" => out.push_str("@{HOME}"),
                "PATH" => out.push_str(DEFAULT_PATH),
                n => out.push_str(&format!("${{{n}}}")),
            }
            rest = &rest[if name.is_empty() { 1 } else { len }..];
            continue;
        }
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '@' => out.push_str("\\@"),
            _ => out.push(c),
        }
        rest = &rest[c.len_utf8()..];
    }
    Some(format!("{k} DEFAULT=\"{out}\""))
}

/// Where [`Answers::environment`] goes for systemd user sessions and units.
pub const ENVIRONMENT_FILE: &str = "/etc/environment.d/50-cachyinstall.conf";

/// `KEY=value` as environment.d takes it: a name of letters, digits and `_` not starting
/// with a digit, and no control characters.
pub fn is_env_line(s: &str) -> bool {
    let Some((k, v)) = s.split_once('=') else {
        return false;
    };
    !k.is_empty()
        && !k.starts_with(|c: char| c.is_ascii_digit())
        && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && !v.chars().any(char::is_control)
}

impl Answers {
    /// Where git repositories are cloned, relative to the home: `repos_dir`, or `repos`
    /// in the documents folder (`documents/repos`).
    pub fn repos_dir(&self) -> String {
        if self.repos_dir.is_empty() {
            self.repos_dir_default()
        } else {
            self.repos_dir.trim_end_matches('/').to_owned()
        }
    }

    /// `repos` in the documents folder.
    pub fn repos_dir_default(&self) -> String {
        let docs = if self.home_dirs.documents.is_empty() {
            "documents"
        } else {
            &self.home_dirs.documents
        };
        format!("{docs}/repos")
    }

    /// journald's drop-in, when a size is set: after cachyos-settings' `00-` file.
    pub fn journald_file(&self) -> Option<String> {
        (!self.journal_max_use.is_empty()).then(|| {
            format!(
                "# Written by cachyinstall.\n[Journal]\nSystemMaxUse={}\n",
                self.journal_max_use
            )
        })
    }

    /// The sysctl drop-in, when the split lock mitigation is turned off.
    pub fn sysctl_file(&self) -> Option<String> {
        (!self.boot.split_lock_mitigate).then(|| {
            "# Written by cachyinstall: no slowdown on purpose for programs doing split locks.\nkernel.split_lock_mitigate = 0\n".into()
        })
    }

    /// The lines appended to pam_env.conf, when there are variables.
    pub fn pam_env_text(&self) -> Option<String> {
        (!self.environment.is_empty()).then(|| {
            let mut s = String::from(
                "\n# Added by cachyinstall: every login's environment (also in /etc/environment.d).\n",
            );
            for l in self.environment.iter().filter_map(|e| pam_env_line(e)) {
                s.push_str(&l);
                s.push('\n');
            }
            s
        })
    }

    /// The environment.d file, when there are variables.
    pub fn environment_file(&self) -> Option<String> {
        (!self.environment.is_empty()).then(|| {
            let mut s =
                String::from("# Written by cachyinstall: every user's session environment.\n");
            for e in &self.environment {
                s.push_str(e);
                s.push('\n');
            }
            s
        })
    }
}

/// Compression algorithms the zram kernel module offers.
pub const ZRAM_ALGORITHMS: &[&str] = &["zstd", "lz4", "lz4hc", "lzo-rle", "lzo", "842"];

/// Swap: compressed RAM, compressed cache in front of a swap partition or file, a plain
/// swap partition, or nothing.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields, default)]
pub struct Swap {
    /// What kind. Unset is the default: zswap + swap file, or zswap + swap partition on a
    /// root filesystem that can't hold a swap file ([`Swap::mode`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<SwapMode>,
    /// Size of the new swap partition (erase-disk layouts) or swap file, in MiB.
    pub size_mib: u64,
    /// The existing partition to format as swap (use-existing-partitions layouts).
    pub partition: String,
    /// zram-generator's `zram-size`: an expression of `ram` (MiB).
    pub zram_size: String,
    /// zram's compression algorithm.
    pub zram_algorithm: String,
    /// zswap's compressor (`zswap.compressor`), one of [`ZSWAP_COMPRESSORS`].
    pub zswap_compressor: String,
    /// Share of RAM zswap's pool may take (`zswap.max_pool_percent`), 1-100.
    pub zswap_max_pool_percent: u8,
    /// Write cold pages from the pool out to the disk swap before it fills
    /// (`zswap.shrinker_enabled`).
    pub zswap_shrinker: bool,
    /// After the pool filled, take pages again once it is below this share of its maximum
    /// (`zswap.accept_threshold_percent`), 0-100.
    pub zswap_accept_threshold_percent: u8,
}

/// Kinds of swap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum SwapMode {
    /// Compressed swap in RAM (zram-generator), CachyOS's own default.
    Zram,
    /// zswap (compressed cache) in front of a swap partition.
    ZswapPartition,
    /// zswap in front of a swap file (btrfs, ext4 and XFS: bcachefs and ZFS have no swap
    /// files).
    ZswapFile,
    /// A plain swap partition.
    Partition,
    /// No swap.
    None,
}

impl SwapMode {
    /// All, in display order.
    pub const ALL: [Self; 5] = [
        Self::Zram,
        Self::ZswapPartition,
        Self::ZswapFile,
        Self::Partition,
        Self::None,
    ];

    /// Display name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Zram => "zram",
            Self::ZswapPartition => "zswap + swap partition",
            Self::ZswapFile => "zswap + swap file",
            Self::Partition => "swap partition",
            Self::None => "none",
        }
    }

    /// Whether it swaps to a partition.
    pub fn partition(self) -> bool {
        matches!(self, Self::ZswapPartition | Self::Partition)
    }

    /// Whether zswap is turned on.
    pub fn zswap(self) -> bool {
        matches!(self, Self::ZswapPartition | Self::ZswapFile)
    }
}

/// Compressors zswap may use: those built into CachyOS's kernels (the pool starts
/// before modules load).
pub const ZSWAP_COMPRESSORS: &[&str] = &["zstd", "lz4", "lzo-rle", "lzo"];

impl Default for Swap {
    fn default() -> Self {
        Self {
            mode: None,
            size_mib: 8192,
            partition: String::new(),
            // What cachyos-settings' zram-generator.conf sets.
            zram_size: "ram".into(),
            zram_algorithm: "zstd".into(),
            // CachyOS's kernel config defaults.
            zswap_compressor: "zstd".into(),
            zswap_max_pool_percent: 20,
            zswap_shrinker: true,
            zswap_accept_threshold_percent: 90,
        }
    }
}

impl Swap {
    /// The kind of swap on root filesystem `fs`: the chosen one, else zswap + swap file,
    /// or zswap + swap partition where `fs` can't hold a swap file.
    pub fn mode(&self, fs: Filesystem) -> SwapMode {
        self.mode.unwrap_or(if fs.holds_swap_file() {
            SwapMode::ZswapFile
        } else {
            SwapMode::ZswapPartition
        })
    }

    /// MiB a new swap partition takes from the ESP disk (erase-disk layouts).
    pub fn partition_mib(&self, fs: Filesystem, layout: &Layout) -> u64 {
        match layout {
            Layout::Wipe { .. } if self.mode(fs).partition() => self.size_mib,
            _ => 0,
        }
    }

    /// `/etc/systemd/zram-generator.conf`, when it differs from cachyos-settings' file
    /// (which it replaces): CachyOS's own settings write nothing, other modes turn zram off.
    pub fn zram_conf(&self, fs: Filesystem) -> Option<String> {
        let d = Self::default();
        match self.mode(fs) {
            SwapMode::Zram
                if self.zram_size == d.zram_size && self.zram_algorithm == d.zram_algorithm =>
            {
                None
            }
            SwapMode::Zram => Some(format!(
                "# Written by cachyinstall.\n[zram0]\ncompression-algorithm = {}\nzram-size = {}\nswap-priority = 100\nfs-type = swap\n",
                self.zram_algorithm, self.zram_size
            )),
            _ => Some("# Written by cachyinstall: no zram (another swap was chosen).\n".into()),
        }
    }

    /// Kernel parameters for zswap: on with its settings, or off (with zram, and a plain
    /// swap partition).
    pub fn kernel_params(&self, fs: Filesystem) -> String {
        match self.mode(fs) {
            m if m.zswap() => format!(
                "zswap.enabled=1 zswap.compressor={} zswap.max_pool_percent={} zswap.shrinker_enabled={} zswap.accept_threshold_percent={}",
                self.zswap_compressor,
                self.zswap_max_pool_percent,
                if self.zswap_shrinker { "Y" } else { "N" },
                self.zswap_accept_threshold_percent
            ),
            // zram and zswap would compress the same pages twice.
            SwapMode::Partition | SwapMode::Zram => "zswap.enabled=0".into(),
            _ => String::new(),
        }
    }

    fn problems(&self, fs: Filesystem, layout: &Layout, hw: &Hardware, p: &mut Vec<String>) {
        let mode = self.mode(fs);
        if mode == SwapMode::ZswapFile && !fs.holds_swap_file() {
            p.push(format!(
                "{} can't hold a swap file: pick zswap + swap partition, or btrfs/ext4/XFS",
                fs.name()
            ));
        }
        let sized = mode == SwapMode::ZswapFile
            || (mode.partition() && matches!(layout, Layout::Wipe { .. }));
        if sized && !(256..=1 << 20).contains(&self.size_mib) {
            p.push("swap size must be 256 MiB to 1 TiB".into());
        }
        if mode.zswap() {
            if !ZSWAP_COMPRESSORS.contains(&self.zswap_compressor.as_str()) {
                p.push(format!(
                    "unknown zswap compressor `{}` ({})",
                    self.zswap_compressor,
                    ZSWAP_COMPRESSORS.join(", ")
                ));
            }
            if !(1..=100).contains(&self.zswap_max_pool_percent) {
                p.push("zswap max pool must be 1 to 100 percent".into());
            }
            if self.zswap_accept_threshold_percent > 100 {
                p.push("zswap accept threshold must be 0 to 100 percent".into());
            }
        }
        if mode == SwapMode::Zram {
            if !ZRAM_ALGORITHMS.contains(&self.zram_algorithm.as_str()) {
                p.push(format!("unknown zram algorithm `{}`", self.zram_algorithm));
            }
            let z = &self.zram_size;
            if z.trim().is_empty()
                || !z
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || " .,()+-*/_".contains(c))
            {
                p.push(format!(
                    "zram size `{}` must be an expression like `ram`, `ram / 2`, `min(ram, 8192)`",
                    z.escape_debug()
                ));
            }
        }
        if let Layout::Manual { esp, root, .. } = layout
            && mode.partition()
        {
            match hw.partition(&self.partition) {
                None if self.partition.is_empty() => p.push("pick the swap partition".into()),
                None => p.push(format!(
                    "`{}` is not a partition on this machine (swap)",
                    self.partition
                )),
                Some((_, part)) if part.mounted => {
                    p.push(format!(
                        "`{}` is mounted; unmount it first (swap)",
                        self.partition
                    ));
                }
                Some(_) => {}
            }
            if self.partition == *esp || root.iter().any(|m| m.device == self.partition) {
                p.push(format!(
                    "`{}` can't be both swap and another partition",
                    self.partition
                ));
            }
        }
    }
}

/// The folders xdg-user-dirs creates in each home, by name; an empty name isn't created.
/// Written to `/etc/xdg/user-dirs.defaults`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields, default)]
pub struct HomeDirs {
    /// `DESKTOP`.
    pub desktop: String,
    /// `DOWNLOAD`.
    pub download: String,
    /// `TEMPLATES`.
    pub templates: String,
    /// `PUBLICSHARE`.
    pub publicshare: String,
    /// `DOCUMENTS`.
    pub documents: String,
    /// `MUSIC`.
    pub music: String,
    /// `PICTURES`.
    pub pictures: String,
    /// `VIDEOS`.
    pub videos: String,
}

impl Default for HomeDirs {
    fn default() -> Self {
        Self {
            desktop: "desktop".into(),
            download: "downloads".into(),
            templates: String::new(),
            publicshare: String::new(),
            documents: "documents".into(),
            music: String::new(),
            pictures: "images".into(),
            videos: "videos".into(),
        }
    }
}

impl HomeDirs {
    /// Number of folders.
    pub const LEN: usize = 8;

    /// Each folder: its xdg-user-dirs key, a label, and the name.
    pub fn entries(&self) -> [(&'static str, &'static str, &str); Self::LEN] {
        [
            ("DESKTOP", "Desktop", &self.desktop),
            ("DOWNLOAD", "Downloads", &self.download),
            ("TEMPLATES", "Templates", &self.templates),
            ("PUBLICSHARE", "Public", &self.publicshare),
            ("DOCUMENTS", "Documents", &self.documents),
            ("MUSIC", "Music", &self.music),
            ("PICTURES", "Pictures", &self.pictures),
            ("VIDEOS", "Videos", &self.videos),
        ]
    }

    /// The name of folder `i` (in `entries` order), to edit.
    pub fn get_mut(&mut self, i: usize) -> Option<&mut String> {
        Some(match i {
            0 => &mut self.desktop,
            1 => &mut self.download,
            2 => &mut self.templates,
            3 => &mut self.publicshare,
            4 => &mut self.documents,
            5 => &mut self.music,
            6 => &mut self.pictures,
            7 => &mut self.videos,
            _ => return None,
        })
    }

    /// `/etc/xdg/user-dirs.defaults`: one `KEY=name` line per folder to create.
    pub fn defaults_file(&self) -> String {
        let mut s = String::from(
            "# Written by cachyinstall: the folders xdg-user-dirs creates in each home.\n",
        );
        for (key, _, name) in self.entries() {
            if !name.is_empty() {
                s.push_str(&format!("{key}={name}\n"));
            }
        }
        s
    }

    /// Problems with the names.
    pub fn problems(&self) -> Vec<String> {
        let mut p = Vec::new();
        let mut seen = BTreeSet::new();
        for (_, label, name) in self.entries() {
            if name.is_empty() {
                continue;
            }
            if name == "."
                || name == ".."
                || name.contains('/')
                || name.chars().any(char::is_control)
            {
                p.push(format!(
                    "home folder `{}` ({label}) must be a plain folder name",
                    name.escape_debug()
                ));
            }
            if !seen.insert(name) {
                p.push(format!("home folder `{name}` is used twice"));
            }
        }
        p
    }
}

/// Locale settings.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields, default)]
pub struct Locale {
    /// `LANG`, e.g. `en_US.UTF-8`.
    pub lang: String,
    /// Shorthand for numbers, dates, units (`LC_*` except `LC_CTYPE`, `LC_COLLATE`,
    /// `LC_MESSAGES`, `LC_ALL`); `lang` when empty. Individual `lc_*` fields override it.
    pub formats: String,
    /// `LC_CTYPE` (character classification and case conversion); empty = default.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub lc_ctype: String,
    /// `LC_NUMERIC` (number formatting); empty = `formats` or `lang`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub lc_numeric: String,
    /// `LC_TIME` (date and time formatting); empty = `formats` or `lang`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub lc_time: String,
    /// `LC_COLLATE` (sorting order); empty = default.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub lc_collate: String,
    /// `LC_MONETARY` (currency formatting); empty = `formats` or `lang`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub lc_monetary: String,
    /// `LC_MESSAGES` (system and program messages); empty = default.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub lc_messages: String,
    /// `LC_PAPER` (default paper size); empty = `formats` or `lang`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub lc_paper: String,
    /// `LC_NAME` (personal name formats); empty = `formats` or `lang`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub lc_name: String,
    /// `LC_ADDRESS` (postal address formats); empty = `formats` or `lang`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub lc_address: String,
    /// `LC_TELEPHONE` (telephone number formats); empty = `formats` or `lang`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub lc_telephone: String,
    /// `LC_MEASUREMENT` (measurement units); empty = `formats` or `lang`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub lc_measurement: String,
    /// `LC_IDENTIFICATION` (locale metadata); empty = `formats` or `lang`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub lc_identification: String,
    /// `LC_ALL` (overrides `LANG` and every `LC_*` variable when set); empty = unset.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub lc_all: String,
    /// Console keymap (`/etc/vconsole.conf`).
    pub keymap: String,
    /// `Region/City`.
    pub timezone: String,
}

/// Built-in glibc locales that are always valid without `/etc/locale.gen`.
pub const BUILTIN_LOCALES: &[&str] = &["C", "C.UTF-8", "POSIX"];

impl Locale {
    /// Number of individual `LC_*` fields.
    pub const LC_LEN: usize = 13;

    /// Every `LC_*` field: `(env var name, short description, configured value, inherits formats)`.
    pub fn lc_entries(&self) -> [(&'static str, &'static str, &str, bool); Self::LC_LEN] {
        [
            (
                "LC_CTYPE",
                "Character classification and case conversion.",
                &self.lc_ctype,
                false,
            ),
            (
                "LC_NUMERIC",
                "Number formatting (decimal separator, grouping).",
                &self.lc_numeric,
                true,
            ),
            ("LC_TIME", "Date and time formats.", &self.lc_time, true),
            (
                "LC_COLLATE",
                "Sorting and alphabetical order (C sorts ASCII/case-sensitively).",
                &self.lc_collate,
                false,
            ),
            (
                "LC_MONETARY",
                "Currency symbol and formatting.",
                &self.lc_monetary,
                true,
            ),
            (
                "LC_MESSAGES",
                "Language of system and program messages.",
                &self.lc_messages,
                false,
            ),
            (
                "LC_PAPER",
                "Default paper size (A4, Letter).",
                &self.lc_paper,
                true,
            ),
            ("LC_NAME", "Personal name formats.", &self.lc_name, true),
            (
                "LC_ADDRESS",
                "Postal address formats.",
                &self.lc_address,
                true,
            ),
            (
                "LC_TELEPHONE",
                "Telephone number formats.",
                &self.lc_telephone,
                true,
            ),
            (
                "LC_MEASUREMENT",
                "Measurement units (metric, imperial).",
                &self.lc_measurement,
                true,
            ),
            (
                "LC_IDENTIFICATION",
                "Locale metadata identification.",
                &self.lc_identification,
                true,
            ),
            (
                "LC_ALL",
                "Leave as none: overrides LANG and every LC_* category when set.",
                &self.lc_all,
                false,
            ),
        ]
    }

    /// Mutable reference to `LC_*` field `i` (in [`Locale::lc_entries`] order).
    pub fn lc_mut(&mut self, i: usize) -> Option<&mut String> {
        Some(match i {
            0 => &mut self.lc_ctype,
            1 => &mut self.lc_numeric,
            2 => &mut self.lc_time,
            3 => &mut self.lc_collate,
            4 => &mut self.lc_monetary,
            5 => &mut self.lc_messages,
            6 => &mut self.lc_paper,
            7 => &mut self.lc_name,
            8 => &mut self.lc_address,
            9 => &mut self.lc_telephone,
            10 => &mut self.lc_measurement,
            11 => &mut self.lc_identification,
            12 => &mut self.lc_all,
            _ => return None,
        })
    }

    /// Effective `LC_*` assignments for `/etc/locale.conf`: explicit per-category values
    /// win over `formats`; unset format categories inherit `formats` when it differs from
    /// `lang`.
    pub fn effective_lc(&self) -> Vec<(&'static str, &str)> {
        let mut out = Vec::new();
        let formats = (!self.formats.is_empty() && self.formats != self.lang)
            .then_some(self.formats.as_str());
        for (var, _, val, inherits_formats) in self.lc_entries() {
            if !val.is_empty() {
                out.push((var, val));
            } else if inherits_formats && let Some(f) = formats {
                out.push((var, f));
            }
        }
        out
    }
}

/// The user account.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields, default)]
pub struct User {
    /// Login name.
    pub name: String,
    /// GECOS full name; may be empty.
    pub full_name: String,
    /// Password typed in the TUI.
    #[serde(skip)]
    pub password: Secret,
    /// crypt(3) hash, for unattended installs (`openssl passwd -6`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password_hash: Option<String>,
    /// How root logs in.
    pub root: RootLogin,
    /// Root's password when `root = "separate"`.
    #[serde(skip)]
    pub root_password: Secret,
    /// Root's crypt(3) hash when `root = "separate"`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub root_password_hash: Option<String>,
}

/// Root's password.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RootLogin {
    /// Locked; use sudo.
    #[default]
    Locked,
    /// The user's password.
    Same,
    /// Its own password.
    Separate,
}

/// Partitioning.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields, tag = "mode", rename_all = "lowercase")]
pub enum Layout {
    /// Erase `disk`: a new GPT with an ESP and one root partition. `extra` disks are
    /// erased too and join a bcachefs root as members.
    Wipe {
        /// The disk getting the ESP.
        disk: Member,
        /// ESP size in MiB.
        esp_size_mib: u64,
        /// More whole disks for a multi-device bcachefs.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        extra: Vec<Member>,
    },
    /// Use existing partitions.
    Manual {
        /// The EFI system partition.
        esp: String,
        /// Format the ESP (otherwise it's reused, e.g. for dual boot).
        format_esp: bool,
        /// Root partitions; more than one only for bcachefs.
        root: Vec<Member>,
    },
}

/// A device of the root filesystem, with its bcachefs device options.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Member {
    /// Disk (wipe) or partition (manual).
    pub device: String,
    /// bcachefs device label, e.g. `ssd.fast` (targets refer to it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// bcachefs durability.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub durability: Option<u8>,
    /// bcachefs failure domain (a shelf, a chassis): replicas and erasure-coded stripe
    /// blocks are spread across domains.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_domain: Option<String>,
}

impl Member {
    /// A member with default options.
    pub fn new(device: impl Into<String>) -> Self {
        Self {
            device: device.into(),
            ..Self::default()
        }
    }
}

/// Root filesystem type.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Filesystem {
    /// bcachefs (DKMS module).
    #[default]
    Bcachefs,
    /// ext4.
    Ext4,
    /// XFS.
    Xfs,
    /// btrfs with CachyOS's subvolumes, zstd compressed.
    Btrfs,
    /// OpenZFS: CachyOS's pool and datasets, the zfs module of every kernel.
    Zfs,
}

impl Filesystem {
    /// All, in display order.
    pub const ALL: [Self; 5] = [
        Self::Bcachefs,
        Self::Btrfs,
        Self::Zfs,
        Self::Ext4,
        Self::Xfs,
    ];

    /// The name `mount -t` and fstab use.
    pub fn name(self) -> &'static str {
        match self {
            Self::Bcachefs => "bcachefs",
            Self::Ext4 => "ext4",
            Self::Xfs => "xfs",
            Self::Btrfs => "btrfs",
            Self::Zfs => "zfs",
        }
    }

    /// Whether it can hold a swap file (bcachefs and ZFS can't).
    pub fn holds_swap_file(self) -> bool {
        !matches!(self, Self::Bcachefs | Self::Zfs)
    }
}

/// Bootloader.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Bootloader {
    /// systemd-boot with CachyOS's `sdboot-manage`.
    #[default]
    SystemdBoot,
    /// Limine with `limine-mkinitcpio-hook`.
    Limine,
    /// GRUB.
    Grub,
}

impl Bootloader {
    /// All, in display order.
    pub const ALL: [Self; 3] = [Self::SystemdBoot, Self::Limine, Self::Grub];

    /// Display name.
    pub fn name(self) -> &'static str {
        match self {
            Self::SystemdBoot => "systemd-boot",
            Self::Limine => "Limine",
            Self::Grub => "GRUB",
        }
    }
}

/// Bootloader and kernels.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields, default)]
pub struct Boot {
    /// Bootloader.
    pub loader: Bootloader,
    /// Kernels, from [`KERNELS`].
    pub kernels: Vec<String>,
    /// Kernel module packages for every kernel, from [`KERNEL_MODULES`].
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub modules: Vec<String>,
    /// Kernel parameters besides `root=` (and `splash` with plymouth).
    pub cmdline: String,
    /// `amd_pstate=` on AMD CPUs ([`AMD_PSTATE`]); empty leaves the kernel's default.
    /// CPUs without CPPC ignore it.
    pub amd_pstate: String,
    /// `mitigations=off`: no CPU vulnerability mitigations (faster, less safe).
    pub mitigations_off: bool,
    /// Keep the kernel's split lock mitigation, which slows down programs that do split
    /// locks (some games) on purpose. Off: `kernel.split_lock_mitigate = 0`.
    pub split_lock_mitigate: bool,
}

/// `amd_pstate=` modes: guided (the kernel picks the frequency within limits the
/// governor sets), active (EPP: the CPU picks), passive.
pub const AMD_PSTATE: &[&str] = &["guided", "active", "passive"];

/// Optional software.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields, default)]
pub struct Packages {
    /// Catalog items, `<category>/<item>`. Absent: the catalog's defaults.
    pub selected: Option<Vec<String>>,
    /// More repository packages.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub extra: Vec<String>,
    /// More AUR packages (need an AUR helper).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub extra_aur: Vec<String>,
    /// Picked items whose packages are installed as dependencies (`pacman -D --asdeps`),
    /// `<category>/<item>`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub asdeps: Vec<String>,
}

impl Default for Answers {
    fn default() -> Self {
        Self {
            locale: Locale::default(),
            hostname: "cachyos".into(),
            user: User::default(),
            disk: Layout::Wipe {
                disk: Member::default(),
                esp_size_mib: 2048,
                extra: Vec::new(),
            },
            filesystem: Filesystem::default(),
            bcachefs: BcachefsOptions::default(),
            ext4: Ext4Options::default(),
            xfs: XfsOptions::default(),
            btrfs: BtrfsOptions::default(),
            zfs: ZfsOptions::default(),
            swap: Swap::default(),
            environment: vec![
                "PATH=$HOME/.local/bin:$PATH".into(),
                // GTK programs open the portal's file chooser (GTK 4; GTK 3 and Firefox
                // still read GTK_USE_PORTAL).
                "GDK_DEBUG=portals".into(),
                "GTK_USE_PORTAL=1".into(),
            ],
            home_dirs: HomeDirs::default(),
            repos_dir: String::new(),
            boot: Boot::default(),
            packages: Packages::default(),
            journal_max_use: "500M".into(),
            rank_mirrors: true,
            multilib: false,
        }
    }
}

impl Default for Locale {
    fn default() -> Self {
        Self {
            lang: "en_US.UTF-8".into(),
            formats: String::new(),
            lc_ctype: String::new(),
            lc_numeric: String::new(),
            lc_time: String::new(),
            lc_collate: String::new(),
            lc_monetary: String::new(),
            lc_messages: String::new(),
            lc_paper: String::new(),
            lc_name: String::new(),
            lc_address: String::new(),
            lc_telephone: String::new(),
            lc_measurement: String::new(),
            lc_identification: String::new(),
            lc_all: String::new(),
            keymap: "us".into(),
            timezone: "UTC".into(),
        }
    }
}

impl Default for User {
    fn default() -> Self {
        Self {
            name: String::new(),
            full_name: String::new(),
            password: Secret::default(),
            password_hash: None,
            root: RootLogin::Locked,
            root_password: Secret::default(),
            root_password_hash: None,
        }
    }
}

impl Default for Boot {
    fn default() -> Self {
        Self {
            loader: Bootloader::default(),
            // What CachyOS installs.
            kernels: vec!["linux-cachyos".into()],
            modules: Vec::new(),
            cmdline: "nowatchdog quiet pcie_aspm=off".into(),
            amd_pstate: "guided".into(),
            mitigations_off: false,
            split_lock_mitigate: false,
        }
    }
}

impl Answers {
    /// Parses answers. `what` names the source in errors.
    pub fn parse(text: &str, what: &str) -> Result<Self> {
        toml::from_str(text).map_err(|source| Error::Toml {
            what: what.to_owned(),
            source,
        })
    }

    /// The answers as TOML. Passwords are left out; hashes are kept.
    pub fn to_toml(&self) -> String {
        // Plain data structs always serialize.
        toml::to_string_pretty(self).expect("answers serialize")
    }

    /// The selected catalog items (the catalog's defaults when none are listed).
    /// Unparsable entries are kept out here and reported by [`Answers::validate`].
    pub fn selection(&self, catalog: &Catalog) -> BTreeSet<ItemRef> {
        match &self.packages.selected {
            None => catalog.defaults(),
            Some(list) => list.iter().filter_map(|s| ItemRef::parse(s)).collect(),
        }
    }

    /// The items to install as dependencies.
    pub fn asdeps(&self) -> BTreeSet<ItemRef> {
        self.packages
            .asdeps
            .iter()
            .filter_map(|s| ItemRef::parse(s))
            .collect()
    }

    /// Stores a selection.
    pub fn set_selection(&mut self, selection: &BTreeSet<ItemRef>) {
        self.packages.selected = Some(selection.iter().map(ToString::to_string).collect());
    }

    /// The root filesystem's members, in order (the ESP disk's member first).
    pub fn members(&self) -> Vec<&Member> {
        match &self.disk {
            Layout::Wipe { disk, extra, .. } => std::iter::once(disk).chain(extra).collect(),
            Layout::Manual { root, .. } => root.iter().collect(),
        }
    }

    /// Every problem that keeps these answers from being installed on `hw`.
    pub fn problems(&self, catalog: &Catalog, hw: &Hardware) -> Vec<String> {
        let mut p = Vec::new();
        self.check_locale(hw, &mut p);
        self.check_user(&mut p);
        self.check_disk(hw, &mut p);
        self.check_boot(&mut p);
        match self.filesystem {
            Filesystem::Bcachefs => p.extend(self.bcachefs.problems(&self.members())),
            Filesystem::Ext4 => p.extend(self.ext4.problems()),
            Filesystem::Xfs => p.extend(self.xfs.problems()),
            Filesystem::Btrfs => p.extend(self.btrfs.problems()),
            Filesystem::Zfs => {
                p.extend(self.zfs.problems());
                self.check_zfs(&mut p);
            }
        }
        self.swap.problems(self.filesystem, &self.disk, hw, &mut p);
        let r = &self.repos_dir;
        if !r.is_empty()
            && (r.starts_with('/')
                || r.split('/').any(|s| s == "..")
                || r.chars().any(|c| c.is_control() || c.is_whitespace()))
        {
            p.push(format!(
                "repositories folder `{}` must be a folder inside the home, without spaces",
                r.escape_debug()
            ));
        }
        for e in &self.environment {
            if !is_env_line(e) {
                p.push(format!(
                    "environment variable `{}` must look like KEY=value (letters, digits, _ in KEY)",
                    e.escape_debug()
                ));
            }
        }
        self.check_packages(catalog, &mut p);
        if !hw.uefi {
            p.push("this machine booted without UEFI; only UEFI installs are supported".into());
        }
        p
    }

    /// [`Answers::problems`] as a result.
    pub fn validate(&self, catalog: &Catalog, hw: &Hardware) -> Result<()> {
        let p = self.problems(catalog, hw);
        if p.is_empty() {
            Ok(())
        } else {
            Err(Error::Answers(p))
        }
    }

    fn check_locale(&self, hw: &Hardware, p: &mut Vec<String>) {
        let l = &self.locale;
        let known = |list: &[String], v: &str| list.is_empty() || list.iter().any(|x| x == v);
        let known_locale = |v: &str| BUILTIN_LOCALES.contains(&v) || known(&hw.locales, v);
        if !known_locale(&l.lang) {
            p.push(format!("unknown language `{}`", l.lang));
        }
        if !l.formats.is_empty() && !known_locale(&l.formats) {
            p.push(format!("unknown formats locale `{}`", l.formats));
        }
        for (var, _, val, _) in l.lc_entries() {
            if !val.is_empty() && !known_locale(val) {
                p.push(format!("unknown {var} locale `{val}`"));
            }
        }
        if !known(&hw.keymaps, &l.keymap) {
            p.push(format!("unknown keymap `{}`", l.keymap));
        }
        if !known(&hw.timezones, &l.timezone)
            || l.timezone.contains("..")
            || l.timezone.starts_with('/')
        {
            p.push(format!("unknown timezone `{}`", l.timezone));
        }
        let h = &self.hostname;
        if h.is_empty()
            || h.len() > 63
            || h.starts_with('-')
            || !h
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            p.push(format!(
                "hostname `{h}` must be 1-63 lowercase letters, digits and dashes"
            ));
        }
    }

    fn check_user(&self, p: &mut Vec<String>) {
        let u = &self.user;
        let n = &u.name;
        let valid = !n.is_empty()
            && n.len() <= 32
            && n.starts_with(|c: char| c.is_ascii_lowercase() || c == '_')
            && n.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-');
        if !valid {
            p.push(format!("username `{n}` must start with a lowercase letter and have only lowercase letters, digits, - and _"));
        } else if RESERVED_USERS.contains(&n.as_str()) {
            p.push(format!("username `{n}` is reserved"));
        }
        if u.full_name.contains([':', ',']) || u.full_name.chars().any(char::is_control) {
            p.push("full name can't contain `:`, `,` or control characters".into());
        }
        if u.password.is_empty() && u.password_hash.is_none() {
            p.push("the user needs a password".into());
        }
        // chpasswd reads one `user:password` per line: a line break would end the line.
        for (what, pw) in [
            ("password", &u.password),
            ("root_password", &u.root_password),
        ] {
            if pw.expose().contains(['\n', '\r']) {
                p.push(format!("{what} can't contain a line break"));
            }
        }
        if u.root == RootLogin::Separate
            && u.root_password.is_empty()
            && u.root_password_hash.is_none()
        {
            p.push("root needs a password (or lock it / reuse the user's)".into());
        }
        for (what, h) in [
            ("password_hash", &u.password_hash),
            ("root_password_hash", &u.root_password_hash),
        ] {
            if let Some(h) = h
                && (!h.starts_with('$') || h.contains([':', '\n']))
            {
                p.push(format!(
                    "{what} must be a crypt(3) hash such as `openssl passwd -6` prints"
                ));
            }
        }
    }

    fn check_disk(&self, hw: &Hardware, p: &mut Vec<String>) {
        let members = self.members();
        let mut seen = BTreeSet::new();
        match &self.disk {
            Layout::Wipe {
                disk,
                esp_size_mib,
                extra,
            } => {
                for m in std::iter::once(disk).chain(extra) {
                    match hw.disk(&m.device) {
                        None if m.device.is_empty() => p.push("pick a disk to install to".into()),
                        None => p.push(format!("`{}` is not a disk on this machine", m.device)),
                        Some(d) if d.in_use => p.push(format!(
                            "`{}` is in use (mounted, or holds the live system)",
                            m.device
                        )),
                        Some(d) => {
                            // The ESP size comes from the user: no overflow.
                            let need = esp_size_mib
                                .checked_add(MIN_ROOT_MIB)
                                .and_then(|mib| {
                                    mib.checked_add(
                                        self.swap.partition_mib(self.filesystem, &self.disk),
                                    )
                                })
                                .and_then(|mib| mib.checked_mul(1 << 20));
                            if m.device == disk.device && need.is_none_or(|n| d.size < n) {
                                p.push(format!(
                                    "`{}` is too small: it needs at least {} GiB",
                                    m.device,
                                    need.map_or(u64::MAX >> 30, |n| n >> 30)
                                ));
                            } else if m.device != disk.device && d.size < MIN_DEVICE {
                                p.push(format!(
                                    "`{}` is too small: it needs at least 1 GiB",
                                    m.device
                                ));
                            }
                        }
                    }
                    if !seen.insert(m.device.as_str()) {
                        p.push(format!("`{}` is listed twice", m.device));
                    }
                }
                if *esp_size_mib < 512 {
                    p.push("the EFI partition needs at least 512 MiB".into());
                }
            }
            Layout::Manual {
                esp,
                format_esp,
                root,
            } => {
                match hw.partition(esp) {
                    None => p.push(format!(
                        "`{esp}` is not a partition on this machine (EFI partition)"
                    )),
                    Some((_, part)) => {
                        if !format_esp && part.fstype.as_deref() != Some("vfat") {
                            p.push(format!(
                                "`{esp}` is not FAT; format it or pick the EFI partition"
                            ));
                        }
                        if part.mounted {
                            p.push(format!("`{esp}` is mounted; unmount it first"));
                        }
                        if part.size < MIN_ESP_REUSED {
                            p.push(format!(
                                "`{esp}` is too small for the kernels: the EFI partition needs at least 256 MiB"
                            ));
                        }
                    }
                }
                if root.is_empty() {
                    p.push("pick a root partition".into());
                }
                let total: u64 = root
                    .iter()
                    .filter_map(|m| hw.partition(&m.device))
                    .map(|(_, part)| part.size)
                    .fold(0, u64::saturating_add);
                if !root.is_empty() && total < MIN_ROOT_MIB << 20 {
                    p.push("the root partitions need at least 8 GiB".into());
                }
                for m in root {
                    match hw.partition(&m.device) {
                        None => {
                            p.push(format!("`{}` is not a partition on this machine", m.device))
                        }
                        Some((_, part)) if part.mounted => {
                            p.push(format!("`{}` is mounted; unmount it first", m.device));
                        }
                        Some(_) => {}
                    }
                    if m.device == *esp {
                        p.push(format!(
                            "`{}` can't be both the EFI and a root partition",
                            m.device
                        ));
                    }
                    if !seen.insert(m.device.as_str()) {
                        p.push(format!("`{}` is listed twice", m.device));
                    }
                }
            }
        }
        if self.filesystem != Filesystem::Bcachefs && members.len() > 1 {
            p.push(format!(
                "only bcachefs can span several devices, not {}",
                self.filesystem.name()
            ));
        }
    }

    fn check_boot(&self, p: &mut Vec<String>) {
        if self.boot.kernels.is_empty() {
            p.push("pick at least one kernel".into());
        }
        for k in &self.boot.kernels {
            if !KERNELS.contains(&k.as_str()) {
                p.push(format!("unknown kernel `{k}`"));
            }
        }
        for m in &self.boot.modules {
            if !KERNEL_MODULES.iter().any(|(k, _)| k == m) {
                p.push(format!("unknown kernel module package `{m}`"));
            }
        }
        let ap = &self.boot.amd_pstate;
        if !ap.is_empty() && !AMD_PSTATE.contains(&ap.as_str()) {
            p.push(format!(
                "amd_pstate `{ap}` must be one of {} (or empty)",
                AMD_PSTATE.join(", ")
            ));
        }
        if !journal_size_ok(&self.journal_max_use) {
            p.push(format!(
                "journal size `{}` must be like 500M, 2G or 10% (or empty)",
                self.journal_max_use.escape_debug()
            ));
        }
        if self.boot.cmdline.contains(['\n', '"', '\'', '\\']) {
            p.push("kernel parameters can't contain quotes, backslashes or line breaks".into());
        }
    }

    /// ZFS: booted by systemd-boot or Limine (GRUB's ZFS support lags OpenZFS), and every
    /// kernel needs its zfs module package.
    fn check_zfs(&self, p: &mut Vec<String>) {
        if self.boot.loader == Bootloader::Grub {
            p.push("a ZFS root boots with systemd-boot or Limine, not GRUB".into());
        }
        for k in &self.boot.kernels {
            if module_package(k, "zfs").is_none() {
                p.push(format!(
                    "{k} has no zfs module package: pick another kernel for a ZFS root"
                ));
            }
        }
    }

    fn check_packages(&self, catalog: &Catalog, p: &mut Vec<String>) {
        // pacman's rule: letters, digits and `@._+-`, not starting with `-` or `.`. A name
        // starting with `-` would reach pacman and the AUR helper as an option.
        let package_name = |n: &str| {
            !n.is_empty()
                && !n.starts_with(['-', '.'])
                && n.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"@._+-".contains(&b))
        };
        for n in self.packages.extra.iter().chain(&self.packages.extra_aur) {
            if !package_name(n) {
                p.push(format!("`{n}` is not a package name"));
            }
        }
        if let Some(list) = &self.packages.selected {
            for s in list {
                if ItemRef::parse(s).is_none() {
                    p.push(format!(
                        "package selection `{s}` must look like `category/item`"
                    ));
                }
            }
        }
        for s in &self.packages.asdeps {
            match ItemRef::parse(s) {
                Some(r) if catalog.item(&r).is_some() => {}
                _ => p.push(format!("`{s}` in asdeps is not a catalog item")),
            }
        }
        for r in catalog.with_requirements(&self.selection(catalog)) {
            let Some(i) = catalog.item(&r) else { continue };
            if !i.filesystems.is_empty() && !i.filesystems.contains(&self.filesystem) {
                let names: Vec<&str> = i.filesystems.iter().map(|f| f.name()).collect();
                p.push(format!("`{r}` needs a {} root", names.join(" or ")));
            }
            if !i.bootloaders.is_empty() && !i.bootloaders.contains(&self.boot.loader) {
                let names: Vec<&str> = i.bootloaders.iter().map(|b| b.name()).collect();
                p.push(format!(
                    "`{r}` needs {} as the bootloader",
                    names.join(" or ")
                ));
            }
        }
        match catalog.resolve(&self.selection(catalog)) {
            Ok(r) => {
                if r.packages.contains(XDG_USER_DIRS) {
                    p.extend(self.home_dirs.problems());
                }
                if !self.packages.extra_aur.is_empty() && r.aur_helper.is_none() {
                    p.push(format!(
                        "AUR packages need an AUR helper: {}",
                        self.packages.extra_aur.join(", ")
                    ));
                }
                if !self.multilib && !r.multilib.is_empty() {
                    p.push(format!(
                        "{} need the multilib repository (32-bit libraries): turn it on (`multilib = true`) or unpick them",
                        r.multilib.join(", ")
                    ));
                }
            }
            Err(e) => p.extend(e),
        }
        for x in self.packages.extra.iter().chain(&self.packages.extra_aur) {
            if !is_package_name(x) {
                p.push(format!("`{x}` is not a valid package name"));
            }
        }
    }
}

#[cfg(test)]
mod tests;
