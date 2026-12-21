//! The form pages: which fields each page has, their values, and how a change is
//! applied to the answers.

use cachyinstall_core::answers::{
    AMD_PSTATE, Answers, Bootloader, Filesystem, KERNEL_MODULES, KERNELS, Layout, Member,
    RootLogin, Secret, SwapMode, XDG_USER_DIRS, ZRAM_ALGORITHMS, ZSWAP_COMPRESSORS,
};
use cachyinstall_core::bcachefs::{BLOCK_SIZE, CHECKSUM, COMPRESSION, STR_HASH};
use cachyinstall_core::mkfs::{
    BTRFS_COMPRESS, BTRFS_CSUM, BTRFS_NODE_SIZE, BTRFS_PROFILE, EXT4_BLOCK_SIZE, EXT4_INODE_SIZE,
    XFS_BLOCK_SIZE, ZFS_ASHIFT, ZFS_ATIME, ZFS_COMPRESSION, ZFS_RECORDSIZE,
};
use std::borrow::Cow;

use cachyinstall_core::catalog::{Category, Choice, Item, ItemRef};
use cachyinstall_core::hardware::{Disk, Partition};

use super::Wizard;

/// Wizard pages, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Page {
    /// Mode, network.
    Welcome,
    /// Language, keymap, timezone, hostname.
    Locale,
    /// Partitioning.
    Disk,
    /// Filesystem and bcachefs options.
    Filesystem,
    /// Bootloader, kernels.
    Boot,
    /// Catalog picker.
    Packages,
    /// The account.
    User,
    /// Overview, problems, plan.
    Summary,
    /// Progress.
    Install,
}

impl Page {
    /// Every page.
    pub const ALL: [Self; 9] = [
        Self::Welcome,
        Self::Locale,
        Self::Disk,
        Self::Filesystem,
        Self::Boot,
        Self::Packages,
        Self::User,
        Self::Summary,
        Self::Install,
    ];

    /// Sidebar name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Welcome => "Welcome",
            Self::Locale => "Locale",
            Self::Disk => "Disks",
            Self::Filesystem => "Filesystem",
            Self::Boot => "Boot",
            Self::Packages => "Packages",
            Self::User => "User",
            Self::Summary => "Summary",
            Self::Install => "Install",
        }
    }

    /// Position in [`Page::ALL`].
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|p| *p == self).unwrap_or(0)
    }
}

/// Identifies a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldId {
    Network,
    RankMirrors,
    Multilib,
    Lang,
    Formats,
    /// Individual `LC_*` locale category (`Locale::lc_entries` order).
    Lc(usize),
    Keymap,
    Timezone,
    Hostname,
    DiskMode,
    WipeDisk,
    EspSize,
    ExtraDisks,
    ManualEsp,
    FormatEsp,
    ManualRoot,
    /// Runs cfdisk on a disk.
    Partition,
    Filesystem,
    BcLabel,
    BcBlockSize,
    BcCompression,
    BcBackgroundCompression,
    BcDataChecksum,
    BcMetadataChecksum,
    BcStrHash,
    BcDataReplicas,
    BcMetadataReplicas,
    BcJournalReplicas,
    BcForeground,
    BcBackground,
    BcPromote,
    BcMetadata,
    BcErasureCode,
    BcDiscard,
    BcEncrypted,
    BcPassphrase,
    BcPassphrase2,
    BcExtra,
    /// Extra `mkfs.ext4` / `mkfs.xfs` / `mkfs.btrfs` arguments, for the chosen filesystem.
    MkfsExtra,
    Ext4BlockSize,
    Ext4InodeSize,
    Ext4Reserved,
    Ext4Journal,
    Ext4FastCommit,
    XfsBlockSize,
    XfsReflink,
    XfsBigtime,
    XfsRmapbt,
    BtrfsCsum,
    BtrfsData,
    BtrfsMeta,
    BtrfsNode,
    BtrfsCompress,
    ZfsAshift,
    ZfsCompression,
    ZfsRecordsize,
    ZfsAtime,
    SwapKind,
    SwapSize,
    SwapPartition,
    ZramSize,
    ZramAlgorithm,
    ZswapCompressor,
    ZswapMaxPool,
    ZswapShrinker,
    ZswapAccept,
    MemberLabel(usize),
    MemberDurability(usize),
    MemberFailureDomain(usize),
    /// A home folder's name (`HomeDirs::entries` order).
    HomeDir(usize),
    /// An environment variable line; the one past the end adds a new one.
    EnvVar(usize),
    ReposDir,
    Loader,
    /// A kernel of [`KERNELS`].
    Kernel(usize),
    /// A module package of [`KERNEL_MODULES`].
    KernelModule(usize),
    /// An item of the catalog's [`SOURCE_KERNELS`] category.
    SourceKernel(usize),
    /// A hidden single-choice catalog category shown on the Boot page (CPU scheduler,
    /// process priorities), by its index in the catalog.
    BootChoice(usize),
    AmdPstate,
    MitigationsOff,
    SplitLock,
    JournalSize,
    Cmdline,
    UserName,
    FullName,
    Password,
    Password2,
    RootMode,
    RootPassword,
    RootPassword2,
    ViewPlan,
    SaveAnswers,
    Install,
    Next,
}

/// How a field is edited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// ←/→ cycle through `options`; Enter opens them in a picker.
    Choice {
        /// The values.
        options: Vec<String>,
        /// The current one.
        current: usize,
    },
    /// Enter edits.
    Text,
    /// Enter edits; shown as dots.
    Secret,
    /// Space/←/→ toggle.
    Toggle(bool),
    /// Enter opens a multi-select picker.
    Multi {
        /// The values.
        options: Vec<String>,
        /// Which are picked.
        picked: Vec<bool>,
    },
    /// Enter does something.
    Button,
    /// A heading; not selectable.
    Heading,
}

/// One row of a form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    /// Identity.
    pub id: FieldId,
    /// Left column.
    pub label: String,
    /// Right column (for secrets: dots).
    pub value: String,
    /// How it's edited.
    pub kind: Kind,
    /// Shown at the bottom while selected.
    pub help: Cow<'static, str>,
}

impl Field {
    fn new(
        id: FieldId,
        label: impl Into<String>,
        value: impl Into<String>,
        kind: Kind,
        help: &'static str,
    ) -> Self {
        Self {
            id,
            label: label.into(),
            value: value.into(),
            kind,
            help: Cow::Borrowed(help),
        }
    }

    /// Headings can't be selected.
    pub fn selectable(&self) -> bool {
        self.kind != Kind::Heading
    }
}

fn heading(label: &str) -> Field {
    Field::new(FieldId::Next, label, "", Kind::Heading, "")
}

fn choice(
    id: FieldId,
    label: &str,
    options: Vec<String>,
    current: &str,
    help: &'static str,
) -> Field {
    let idx = options.iter().position(|o| o == current).unwrap_or(0);
    Field::new(
        id,
        label,
        current,
        Kind::Choice {
            options,
            current: idx,
        },
        help,
    )
}

/// "default" plus values: `None` shows as "default".
fn opt_choice(
    id: FieldId,
    label: &str,
    values: &[&str],
    current: &Option<String>,
    help: &'static str,
) -> Field {
    let mut options = vec!["default".to_owned()];
    options.extend(values.iter().map(|v| (*v).to_owned()));
    if let Some(c) = current
        && !options.contains(c)
    {
        options.push(c.clone());
    }
    choice(
        id,
        label,
        options,
        current.as_deref().unwrap_or("default"),
        help,
    )
}

fn text(id: FieldId, label: &str, value: &str, help: &'static str) -> Field {
    Field::new(id, label, value, Kind::Text, help)
}

fn secret(id: FieldId, label: &str, value: &Secret, help: &'static str) -> Field {
    let shown = if value.is_empty() {
        "(not set)".to_owned()
    } else {
        "*".repeat(8)
    };
    Field::new(id, label, shown, Kind::Secret, help)
}

fn toggle(id: FieldId, label: &str, on: bool, help: &'static str) -> Field {
    Field::new(
        id,
        label,
        if on { "[x]" } else { "[ ]" },
        Kind::Toggle(on),
        help,
    )
}

fn button(id: FieldId, label: &str, help: &'static str) -> Field {
    Field::new(id, label, "", Kind::Button, help)
}

/// Human-readable size.
pub fn size(bytes: u64) -> String {
    let gib = bytes as f64 / f64::from(1u32 << 30);
    if gib >= 1000.0 {
        format!("{:.1} TiB", gib / 1024.0)
    } else if gib >= 1.0 {
        format!("{gib:.0} GiB")
    } else {
        format!("{} MiB", bytes >> 20)
    }
}

/// How a disk is listed.
pub fn disk_line(d: &Disk) -> String {
    let mut s = format!(
        "{}  {}  {}",
        d.path,
        size(d.size),
        if d.model.is_empty() { "?" } else { &d.model }
    );
    if d.rotational {
        s.push_str("  HDD");
    }
    if d.in_use {
        s.push_str("  (in use)");
    }
    s
}

/// How a partition is listed.
pub fn partition_line(p: &Partition) -> String {
    let mut s = format!(
        "{}  {}  {}",
        p.path,
        size(p.size),
        p.fstype.as_deref().unwrap_or("-")
    );
    if let Some(l) = &p.label {
        s.push_str(&format!("  \"{l}\""));
    }
    if p.mounted {
        s.push_str("  (mounted)");
    }
    s
}

/// The catalog category whose items are kernels built from source; the Boot page lists
/// them with the packaged kernels.
pub const SOURCE_KERNELS: &str = "kernel-source";

/// The fields of a form page.
pub fn fields(w: &Wizard, page: Page) -> Vec<Field> {
    let a = &w.session.answers;
    let hw = &w.session.hardware;
    let mut f = Vec::new();
    match page {
        Page::Welcome => {
            f.push(button(FieldId::Network, "Network", "Open nmtui to connect (Wi-Fi, static addresses). The install downloads everything."));
            f.push(toggle(
                FieldId::RankMirrors,
                "Rank mirrors first",
                a.rank_mirrors,
                "Run cachyos-rate-mirrors before installing, as CachyOS's installer does.",
            ));
            f.push(toggle(
                FieldId::Multilib,
                "multilib (32-bit)",
                a.multilib,
                "The [multilib] repository of 32-bit libraries: off for a 64-bit only system. Packages that need it ask to turn it on.",
            ));
        }
        Page::Locale => {
            let l = &a.locale;
            f.push(choice(
                FieldId::Lang,
                "Language",
                hw.locales.clone(),
                &l.lang,
                "LANG. Enter opens the list; type to filter.",
            ));
            let mut formats = vec!["same as language".to_owned()];
            formats.extend(hw.locales.iter().cloned());
            let cur = if l.formats.is_empty() {
                "same as language"
            } else {
                &l.formats
            };
            f.push(choice(
                FieldId::Formats,
                "Formats",
                formats,
                cur,
                "Numbers, dates, units, paper (LC_*).",
            ));
            f.push(choice(
                FieldId::Keymap,
                "Keymap",
                hw.keymaps.clone(),
                &l.keymap,
                "Console keymap (/etc/vconsole.conf).",
            ));
            f.push(choice(
                FieldId::Timezone,
                "Timezone",
                hw.timezones.clone(),
                &l.timezone,
                "Region/City.",
            ));
            f.push(text(
                FieldId::Hostname,
                "Hostname",
                &a.hostname,
                "The machine's name: lowercase letters, digits, dashes.",
            ));
            f.push(heading("locale fields (LC_*; Enter to pick)"));
            for (i, (var, help, val, inherits_formats)) in l.lc_entries().into_iter().enumerate() {
                let default_label = if var == "LC_ALL" {
                    "none".to_owned()
                } else if inherits_formats && !l.formats.is_empty() {
                    format!("same as formats ({})", l.formats)
                } else {
                    "same as language".to_owned()
                };
                let mut opts = vec![default_label.clone()];
                for b in cachyinstall_core::answers::BUILTIN_LOCALES {
                    if !hw.locales.iter().any(|x| x == b) {
                        opts.push((*b).to_owned());
                    }
                }
                opts.extend(hw.locales.iter().cloned());
                let cur = if val.is_empty() {
                    default_label.as_str()
                } else {
                    val
                };
                f.push(choice(FieldId::Lc(i), var, opts, cur, help));
            }
        }
        Page::Disk => disk_fields(w, &mut f),
        Page::Filesystem => fs_fields(w, &mut f),
        Page::Boot => {
            let loaders: Vec<String> = Bootloader::ALL
                .iter()
                .map(|b| b.name().to_owned())
                .collect();
            f.push(choice(
                FieldId::Loader,
                "Bootloader",
                loaders,
                a.boot.loader.name(),
                "systemd-boot (sdboot-manage), Limine (limine-mkinitcpio-hook) or GRUB. UEFI only.",
            ));
            f.push(heading("kernels (pick any; each with its headers)"));
            for (i, k) in KERNELS.iter().enumerate() {
                f.push(toggle(
                    FieldId::Kernel(i),
                    k,
                    a.boot.kernels.iter().any(|x| x == k),
                    "A packaged CachyOS kernel. The first one picked boots by default; bcachefs is built for each by DKMS.",
                ));
            }
            f.push(heading("module packages (for every kernel picked)"));
            for (i, (m, _)) in KERNEL_MODULES.iter().enumerate() {
                f.push(toggle(
                    FieldId::KernelModule(i),
                    m,
                    a.boot.modules.iter().any(|x| x == m),
                    match *m {
                        "nvidia-open" => "NVIDIA's open modules built for each kernel (Turing / GTX 16xx and newer), instead of DKMS. The Graphics drivers category's NVIDIA items add theirs too.",
                        "nvidia-580xx" => "NVIDIA's 580 legacy modules built for each kernel (Maxwell, Pascal, Volta).",
                        _ => "OpenZFS built for each kernel (not for rt-bore: there is no package).",
                    },
                ));
            }
            if let Some(cat) = w.session.catalog.category(SOURCE_KERNELS) {
                f.push(heading("built from source (slow: an hour or more)"));
                for (i, item) in cat.items.iter().enumerate() {
                    let r = ItemRef::new(&cat.id, &item.id);
                    f.push(toggle(
                        FieldId::SourceKernel(i),
                        item.display_name(),
                        w.selection.contains(&r),
                        "Built from its PKGBUILD after the base install, as an extra kernel: keep a packaged one to boot if the build fails.",
                    ));
                }
            }
            boot_choices(w, &mut f);
            f.push(text(
                FieldId::Cmdline,
                "Kernel parameters",
                &a.boot.cmdline,
                "Besides root= (and splash, added with Plymouth). pcie_aspm=off: no PCIe power saving (fewer link drops and stutters).",
            ));
            f.push(heading("kernel and system tuning"));
            let mut modes = vec!["kernel default".to_owned()];
            modes.extend(AMD_PSTATE.iter().map(|m| (*m).to_owned()));
            let cur = if a.boot.amd_pstate.is_empty() {
                "kernel default"
            } else {
                &a.boot.amd_pstate
            };
            f.push(choice(
                FieldId::AmdPstate,
                "AMD P-State",
                modes,
                cur,
                "amd_pstate= on AMD CPUs (ignored on Intel and CPUs without CPPC). guided: the CPU picks the frequency within the governor's limits.",
            ));
            f.push(toggle(
                FieldId::MitigationsOff,
                "No CPU mitigations",
                a.boot.mitigations_off,
                "mitigations=off: no protection against Spectre-like CPU flaws. Faster, less safe; off by default.",
            ));
            f.push(toggle(
                FieldId::SplitLock,
                "Split lock slowdown",
                a.boot.split_lock_mitigate,
                "Off (default): kernel.split_lock_mitigate=0, so programs doing split locks (some games) aren't slowed down on purpose.",
            ));
            f.push(text(
                FieldId::JournalSize,
                "Journal size limit",
                &a.journal_max_use,
                "journald SystemMaxUse: 500M, 2G, 10%... Empty keeps cachyos-settings' 50M.",
            ));
        }
        Page::User => {
            let u = &a.user;
            f.push(text(
                FieldId::UserName,
                "Username",
                &u.name,
                "Login name: lowercase letters, digits, - and _. Member of wheel (sudo).",
            ));
            f.push(text(
                FieldId::FullName,
                "Full name",
                &u.full_name,
                "Optional.",
            ));
            if u.password_hash.is_some() && u.password.is_empty() {
                f.push(Field::new(
                    FieldId::Password,
                    "Password",
                    "(hash from answers file)",
                    Kind::Secret,
                    "Set from the answers file; Enter to type a new one.",
                ));
            } else {
                f.push(secret(
                    FieldId::Password,
                    "Password",
                    &u.password,
                    "The user's password.",
                ));
                f.push(secret(
                    FieldId::Password2,
                    "Repeat password",
                    &w.password2,
                    "Type it again.",
                ));
            }
            let modes = vec![
                "locked (use sudo)".to_owned(),
                "same as user".to_owned(),
                "separate".to_owned(),
            ];
            let cur = match u.root {
                RootLogin::Locked => 0,
                RootLogin::Same => 1,
                RootLogin::Separate => 2,
            };
            let label = modes[cur].clone();
            f.push(Field::new(
                FieldId::RootMode,
                "Root password",
                label,
                Kind::Choice {
                    options: modes,
                    current: cur,
                },
                "Root's password; locked means root can't log in.",
            ));
            if u.root == RootLogin::Separate {
                f.push(secret(
                    FieldId::RootPassword,
                    "Root password",
                    &u.root_password,
                    "Root's own password.",
                ));
                f.push(secret(
                    FieldId::RootPassword2,
                    "Repeat root password",
                    &w.root_password2,
                    "Type it again.",
                ));
            }
            let clones = w
                .session
                .catalog
                .resolve(&w.selection)
                .is_ok_and(|r| !r.pkgbuilds.is_empty() || !r.dotfiles.is_empty());
            if clones {
                f.push(heading("git checkouts (PKGBUILDs, configs)"));
                f.push(text(
                    FieldId::ReposDir,
                    "Repositories folder",
                    &format!("~/{}", a.repos_dir()),
                    "Where PKGBUILD and config repositories are cloned, in the home; paru's private repository points there.",
                ));
            }
            f.push(heading(
                "environment (pam_env and environment.d: every login)",
            ));
            for (i, e) in a.environment.iter().enumerate() {
                f.push(text(
                    FieldId::EnvVar(i),
                    &format!("variable {}", i + 1),
                    e,
                    "KEY=value; $HOME and $PATH expand. Every login (console, greetd, ssh, any shell) and systemd user units get it; empty removes it.",
                ));
            }
            f.push(text(
                FieldId::EnvVar(a.environment.len()),
                "add a variable",
                "",
                "KEY=value, e.g. EDITOR=helix or PATH=$HOME/.cargo/bin:$PATH.",
            ));
            let xdg = w
                .session
                .catalog
                .resolve(&w.selection)
                .is_ok_and(|r| r.packages.contains(XDG_USER_DIRS));
            if xdg {
                f.push(heading("home folders (xdg-user-dirs)"));
                for (i, (_, label, name)) in a.home_dirs.entries().into_iter().enumerate() {
                    f.push(text(
                        FieldId::HomeDir(i),
                        label,
                        name,
                        "The folder's name in your home; empty: not created.",
                    ));
                }
            }
        }
        Page::Summary => {
            f.push(button(
                FieldId::ViewPlan,
                "View the install plan",
                "Every command the install runs, as a script. Secrets are hidden.",
            ));
            f.push(button(
                FieldId::SaveAnswers,
                "Save answers (F2)",
                "Write these answers (without passwords) to a TOML file for --answers.",
            ));
            let label = if w.session.dry_run {
                "Print the plan and quit (dry run)"
            } else if w.session.demo {
                "Install (demo: nothing runs)"
            } else {
                "Install"
            };
            f.push(button(
                FieldId::Install,
                label,
                "Start the install. You'll be asked to confirm.",
            ));
            return f;
        }
        Page::Packages | Page::Install => return f,
    }
    f.push(button(
        FieldId::Next,
        "Next >",
        "Go to the next page (Tab).",
    ));
    f
}

fn disk_fields(w: &Wizard, f: &mut Vec<Field>) {
    let a = &w.session.answers;
    let hw = &w.session.hardware;
    let wipe = matches!(a.disk, Layout::Wipe { .. });
    let modes = vec![
        "erase disk".to_owned(),
        "use existing partitions".to_owned(),
    ];
    let cur = usize::from(!wipe);
    f.push(Field::new(
        FieldId::DiskMode,
        "Partitioning",
        modes[cur].clone(),
        Kind::Choice {
            options: modes,
            current: cur,
        },
        "Erase a disk (new GPT: ESP + root), or use partitions you make here with cfdisk (or made before).",
    ));
    let disks: Vec<String> = hw.disks.iter().map(disk_line).collect();
    match &a.disk {
        Layout::Wipe {
            disk,
            esp_size_mib,
            extra,
        } => {
            let cur = hw.disks.iter().position(|d| d.path == disk.device);
            let value = cur.map_or_else(|| "(pick a disk)".to_owned(), |i| disks[i].clone());
            f.push(Field::new(
                FieldId::WipeDisk,
                "Disk to erase",
                value,
                Kind::Choice {
                    options: disks.clone(),
                    current: cur.unwrap_or(0),
                },
                "EVERYTHING on it is erased. Disks in use (the live USB) can't be picked.",
            ));
            f.push(text(
                FieldId::EspSize,
                "EFI partition (MiB)",
                &esp_size_mib.to_string(),
                "Size of the EFI system partition, mounted at /boot (kernels live there).",
            ));
            if a.filesystem == Filesystem::Bcachefs {
                let picked = hw
                    .disks
                    .iter()
                    .map(|d| extra.iter().any(|m| m.device == d.path))
                    .collect();
                let names: Vec<&str> = extra.iter().map(|m| m.device.as_str()).collect();
                let value = if names.is_empty() {
                    "none".to_owned()
                } else {
                    names.join(", ")
                };
                f.push(Field::new(FieldId::ExtraDisks, "More bcachefs disks", value, Kind::Multi { options: disks, picked }, "Erased too, and added to the bcachefs filesystem (multi-device: cache, tiering, replicas)."));
            }
        }
        Layout::Manual {
            esp,
            format_esp,
            root,
        } => {
            f.push(button(
                FieldId::Partition,
                "Partition a disk (cfdisk)...",
                "Create, delete and resize partitions with cfdisk; the lists below are read again after it.",
            ));
            let parts: Vec<&Partition> = hw.disks.iter().flat_map(|d| &d.partitions).collect();
            let lines: Vec<String> = parts.iter().map(|p| partition_line(p)).collect();
            let cur = parts.iter().position(|p| p.path == *esp);
            let value = cur.map_or_else(
                || "(pick the EFI partition)".to_owned(),
                |i| lines[i].clone(),
            );
            f.push(Field::new(
                FieldId::ManualEsp,
                "EFI partition",
                value,
                Kind::Choice {
                    options: lines.clone(),
                    current: cur.unwrap_or(0),
                },
                "FAT partition mounted at /boot. Keep it unformatted to share it (dual boot).",
            ));
            f.push(toggle(
                FieldId::FormatEsp,
                "Format EFI partition",
                *format_esp,
                "Erase the EFI partition (FAT32). Off: reuse it.",
            ));
            let picked = parts
                .iter()
                .map(|p| root.iter().any(|m| m.device == p.path))
                .collect();
            let names: Vec<&str> = root.iter().map(|m| m.device.as_str()).collect();
            let value = if names.is_empty() {
                "(pick)".to_owned()
            } else {
                names.join(", ")
            };
            f.push(Field::new(
                FieldId::ManualRoot,
                "Root partition(s)",
                value,
                Kind::Multi {
                    options: lines,
                    picked,
                },
                "Formatted as the root filesystem. Several only with bcachefs.",
            ));
        }
    }
}

fn swap_fields(w: &Wizard, f: &mut Vec<Field>) {
    let a = &w.session.answers;
    let sw = &a.swap;
    let mode = sw.mode(a.filesystem);
    f.push(heading("swap"));
    let modes: Vec<String> = SwapMode::ALL.iter().map(|m| m.name().to_owned()).collect();
    f.push(choice(
        FieldId::SwapKind,
        "Swap",
        modes,
        mode.name(),
        "zswap: compressed cache in front of a disk swap (default: a swap file, or a partition on bcachefs and ZFS, which hold no swap files). zram: compressed swap in RAM (CachyOS's default).",
    ));
    let manual = matches!(a.disk, Layout::Manual { .. });
    if mode.zswap() {
        f.push(choice(
            FieldId::ZswapCompressor,
            "zswap compressor",
            ZSWAP_COMPRESSORS.iter().map(|x| (*x).to_owned()).collect(),
            &sw.zswap_compressor,
            "zstd compresses best; lz4 is faster.",
        ));
        f.push(text(
            FieldId::ZswapMaxPool,
            "zswap max pool (%)",
            &sw.zswap_max_pool_percent.to_string(),
            "Share of RAM the compressed pool may take, 1-100 (kernel default 20).",
        ));
        f.push(toggle(
            FieldId::ZswapShrinker,
            "zswap shrinker",
            sw.zswap_shrinker,
            "Write cold pages from the pool out to the disk swap before the pool fills.",
        ));
        f.push(text(
            FieldId::ZswapAccept,
            "zswap accept threshold (%)",
            &sw.zswap_accept_threshold_percent.to_string(),
            "Once full, the pool takes pages again below this share of its maximum, 0-100 (kernel default 90).",
        ));
    }
    if mode == SwapMode::Zram {
        f.push(text(
            FieldId::ZramSize,
            "zram size (MiB)",
            &sw.zram_size,
            "zram-generator's zram-size, an expression of ram (MiB): ram, ram / 2, min(ram, 8192).",
        ));
        f.push(choice(
            FieldId::ZramAlgorithm,
            "zram compression",
            ZRAM_ALGORITHMS.iter().map(|x| (*x).to_owned()).collect(),
            &sw.zram_algorithm,
            "zstd compresses best; lz4 is faster.",
        ));
    } else if mode.partition() && manual {
        let parts: Vec<&Partition> = w
            .session
            .hardware
            .disks
            .iter()
            .flat_map(|d| &d.partitions)
            .collect();
        let lines: Vec<String> = parts.iter().map(|p| partition_line(p)).collect();
        let cur = parts.iter().position(|p| p.path == sw.partition);
        f.push(Field::new(
            FieldId::SwapPartition,
            "Swap partition",
            cur.map_or_else(|| "(pick)".to_owned(), |i| lines[i].clone()),
            Kind::Choice {
                options: lines,
                current: cur.unwrap_or(0),
            },
            "Formatted as swap (mkswap).",
        ));
    }
    if mode == SwapMode::ZswapFile || (mode.partition() && !manual) {
        f.push(text(
            FieldId::SwapSize,
            if mode == SwapMode::ZswapFile {
                "Swap file (MiB)"
            } else {
                "Swap partition (MiB)"
            },
            &sw.size_mib.to_string(),
            "Its size. The partition goes at the end of the erased disk; the file is /swapfile.",
        ));
    }
}

/// The filesystem page: the filesystem's options, then swap.
fn fs_fields(w: &Wizard, f: &mut Vec<Field>) {
    fs_options(w, f);
    swap_fields(w, f);
}

fn ext4_fields(a: &Answers, f: &mut Vec<Field>) {
    let o = &a.ext4;
    f.push(heading("mkfs.ext4 options"));
    f.push(opt_choice(
        FieldId::Ext4BlockSize,
        "Block size",
        EXT4_BLOCK_SIZE,
        &o.block_size,
        "-b: bytes per block (default: 4096 on most disks).",
    ));
    f.push(opt_choice(
        FieldId::Ext4InodeSize,
        "Inode size",
        EXT4_INODE_SIZE,
        &o.inode_size,
        "-I: bytes per inode (default 256: room for extended attributes and nanosecond times).",
    ));
    let reserved = o.reserved_percent.map(|m| m.to_string());
    f.push(opt_choice(
        FieldId::Ext4Reserved,
        "Reserved for root (%)",
        &["0", "1", "2", "5"],
        &reserved,
        "-m: blocks only root may use, so a full disk still lets root log in (default 5%).",
    ));
    f.push(toggle(
        FieldId::Ext4Journal,
        "Journal",
        o.journal,
        "Off (-O ^has_journal): slightly faster, but a crash can need a long fsck and lose data.",
    ));
    f.push(toggle(FieldId::Ext4FastCommit, "Fast commit", o.fast_commit, "-O fast_commit: lighter journal commits, faster fsync (databases, package managers). Needs the journal."));
}

fn xfs_fields(a: &Answers, f: &mut Vec<Field>) {
    let o = &a.xfs;
    f.push(heading("mkfs.xfs options"));
    f.push(opt_choice(
        FieldId::XfsBlockSize,
        "Block size",
        XFS_BLOCK_SIZE,
        &o.block_size,
        "-b size=: bytes per block (default 4096).",
    ));
    f.push(toggle(
        FieldId::XfsReflink,
        "Reflink",
        o.reflink,
        "-m reflink=1: shared extents, so cp --reflink copies instantly.",
    ));
    f.push(toggle(
        FieldId::XfsBigtime,
        "Big timestamps",
        o.bigtime,
        "-m bigtime=1: dates past 2038.",
    ));
    f.push(toggle(
        FieldId::XfsRmapbt,
        "Reverse mapping",
        o.rmapbt,
        "-m rmapbt=1: the reverse mapping btree xfs_scrub needs to repair online.",
    ));
}

fn btrfs_fields(a: &Answers, f: &mut Vec<Field>) {
    let o = &a.btrfs;
    f.push(heading("mkfs.btrfs options"));
    f.push(choice(
        FieldId::BtrfsCompress,
        "Compression",
        BTRFS_COMPRESS.iter().map(|x| (*x).to_owned()).collect(),
        &o.compression,
        "compress= mount option of every subvolume (zstd:N sets a level; none: no compression).",
    ));
    f.push(opt_choice(FieldId::BtrfsCsum, "Checksum", BTRFS_CSUM, &o.checksum, "--csum: crc32c (default, fastest), xxhash (fast, fewer collisions), sha256 or blake2 (cryptographic)."));
    f.push(opt_choice(
        FieldId::BtrfsData,
        "Data profile",
        BTRFS_PROFILE,
        &o.data_profile,
        "-d: single (default) or dup (two copies of all data on the one disk).",
    ));
    f.push(opt_choice(
        FieldId::BtrfsMeta,
        "Metadata profile",
        BTRFS_PROFILE,
        &o.metadata_profile,
        "-m: dup (default: two copies of metadata) or single.",
    ));
    f.push(opt_choice(
        FieldId::BtrfsNode,
        "Node size",
        BTRFS_NODE_SIZE,
        &o.node_size,
        "-n: metadata block size (default 16k).",
    ));
}

fn zfs_fields(a: &Answers, f: &mut Vec<Field>) {
    let o = &a.zfs;
    let list = |v: &[&str]| v.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>();
    f.push(heading(
        "ZFS pool options (pool zpcachyos, CachyOS's datasets)",
    ));
    f.push(choice(FieldId::ZfsAshift, "ashift", list(ZFS_ASHIFT), &o.ashift, "Sector size as 2^n: 12 (4K) fits most disks, 13 some SSDs, 9 only old 512-byte disks. Can't change later."));
    f.push(choice(
        FieldId::ZfsCompression,
        "Compression",
        list(ZFS_COMPRESSION),
        &o.compression,
        "compression= of every dataset: zstd (default here), lz4 (fastest), zstd-N levels, off.",
    ));
    f.push(opt_choice(
        FieldId::ZfsRecordsize,
        "Record size",
        ZFS_RECORDSIZE,
        &o.recordsize,
        "recordsize=: the largest block (default 128K; 1M suits big files, 16K databases).",
    ));
    f.push(choice(FieldId::ZfsAtime, "Access times", list(ZFS_ATIME), &o.atime, "relatime (default here), on (every read writes), off (fastest; some mail tools need atime)."));
}

fn fs_options(w: &Wizard, f: &mut Vec<Field>) {
    let a = &w.session.answers;
    let names: Vec<String> = Filesystem::ALL
        .iter()
        .map(|x| x.name().to_owned())
        .collect();
    f.push(choice(
        FieldId::Filesystem,
        "Root filesystem",
        names,
        a.filesystem.name(),
        "bcachefs (module built by DKMS for every kernel), btrfs (subvolumes @, @home, @root, @srv, @cache, @log, zstd compressed), ZFS (pool zpcachyos, the zfs module of every kernel; systemd-boot or Limine), ext4 or XFS.",
    ));
    match a.filesystem {
        Filesystem::Bcachefs => {}
        Filesystem::Zfs => return zfs_fields(a, f),
        fs => {
            match fs {
                Filesystem::Ext4 => ext4_fields(a, f),
                Filesystem::Xfs => xfs_fields(a, f),
                _ => btrfs_fields(a, f),
            }
            f.push(text(
                FieldId::MkfsExtra,
                "Extra arguments",
                &mkfs_extra(a).join(" "),
                if fs == Filesystem::Xfs {
                    "More mkfs.xfs arguments, space separated (man mkfs.xfs). The installer sets the label and UUID."
                } else if fs == Filesystem::Btrfs {
                    "More mkfs.btrfs arguments, space separated (man mkfs.btrfs). The installer sets the label and UUID."
                } else {
                    "More mkfs.ext4 arguments, space separated (man mkfs.ext4). The installer sets the label and UUID."
                },
            ));
            return;
        }
    }
    let o = &a.bcachefs;
    f.push(heading("bcachefs format options"));
    f.push(text(
        FieldId::BcLabel,
        "Filesystem label",
        &o.fs_label,
        "--fs_label",
    ));
    f.push(opt_choice(
        FieldId::BcBlockSize,
        "Block size",
        BLOCK_SIZE,
        &o.block_size,
        "--block_size",
    ));
    let comp: Vec<&str> = COMPRESSION
        .iter()
        .copied()
        .chain(["zstd:1", "zstd:3", "zstd:6", "zstd:15", "lz4:1"])
        .collect();
    f.push(opt_choice(
        FieldId::BcCompression,
        "Compression",
        &comp,
        &o.compression,
        "--compression: for foreground writes. zstd:N sets a level.",
    ));
    f.push(opt_choice(
        FieldId::BcBackgroundCompression,
        "Background compression",
        &comp,
        &o.background_compression,
        "--background_compression: data is recompressed with this when moved in the background.",
    ));
    f.push(opt_choice(
        FieldId::BcDataChecksum,
        "Data checksum",
        CHECKSUM,
        &o.data_checksum,
        "--data_checksum",
    ));
    f.push(opt_choice(
        FieldId::BcMetadataChecksum,
        "Metadata checksum",
        CHECKSUM,
        &o.metadata_checksum,
        "--metadata_checksum",
    ));
    f.push(opt_choice(
        FieldId::BcStrHash,
        "String hash",
        STR_HASH,
        &o.str_hash,
        "--str_hash: hash for directory entries and xattrs.",
    ));
    let reps = ["1", "2", "3", "4"];
    let s = |v: Option<u8>| v.map(|r| r.to_string());
    f.push(opt_choice(
        FieldId::BcDataReplicas,
        "Data replicas",
        &reps,
        &s(o.data_replicas),
        "--data_replicas: copies of data (needs that many devices).",
    ));
    f.push(opt_choice(
        FieldId::BcMetadataReplicas,
        "Metadata replicas",
        &reps,
        &s(o.metadata_replicas),
        "--metadata_replicas",
    ));
    f.push(opt_choice(
        FieldId::BcJournalReplicas,
        "Journal replicas",
        &reps,
        &s(o.journal_replicas),
        "--journal_replicas (bcachefs 1.40): copies of the journal; default follows metadata replicas.",
    ));
    f.push(toggle(
        FieldId::BcErasureCode,
        "Erasure coding",
        o.erasure_code,
        "--erasure_code: parity instead of full copies; data replicas 2-4 give 1-3 parity blocks and need one device more, in distinct failure domains.",
    ));
    f.push(toggle(
        FieldId::BcDiscard,
        "Discard (TRIM)",
        o.discard,
        "--discard on every device.",
    ));
    f.push(toggle(
        FieldId::BcEncrypted,
        "Encrypt",
        o.encrypted,
        "--encrypted: whole-filesystem ChaCha20/Poly1305. The passphrase is asked at every boot.",
    ));
    if o.encrypted {
        f.push(secret(
            FieldId::BcPassphrase,
            "Passphrase",
            &o.passphrase,
            "Asked at boot by the bcachefs initramfs hook.",
        ));
        f.push(secret(
            FieldId::BcPassphrase2,
            "Repeat passphrase",
            &w.passphrase2,
            "Type it again.",
        ));
    }
    f.push(text(
        FieldId::BcExtra,
        "Extra arguments",
        &o.extra_args.join(" "),
        "More --option=value arguments for bcachefs format, space separated.",
    ));
    let members = a.members();
    let labels: Vec<String> = members.iter().filter_map(|m| m.label.clone()).collect();
    let target_values: Vec<&str> = labels.iter().map(String::as_str).collect();
    if !labels.is_empty() || members.len() > 1 {
        f.push(heading("targets (device labels)"));
        f.push(opt_choice(
            FieldId::BcForeground,
            "Foreground target",
            &target_values,
            &o.foreground_target,
            "--foreground_target: where writes go first (fast devices).",
        ));
        f.push(opt_choice(
            FieldId::BcBackground,
            "Background target",
            &target_values,
            &o.background_target,
            "--background_target: where data moves later (big devices).",
        ));
        f.push(opt_choice(
            FieldId::BcPromote,
            "Promote target",
            &target_values,
            &o.promote_target,
            "--promote_target: read cache.",
        ));
        f.push(opt_choice(
            FieldId::BcMetadata,
            "Metadata target",
            &target_values,
            &o.metadata_target,
            "--metadata_target",
        ));
    }
    f.push(heading("devices"));
    for (i, m) in members.iter().enumerate() {
        let dev = if m.device.is_empty() {
            "(no disk picked)"
        } else {
            &m.device
        };
        f.push(text(
            FieldId::MemberLabel(i),
            &format!("{dev} label"),
            m.label.as_deref().unwrap_or(""),
            "--label: e.g. ssd, ssd.fast, hdd. Targets refer to labels (or their prefix).",
        ));
        f.push(text(
            FieldId::MemberDurability(i),
            &format!("{dev} durability"),
            &m.durability.map(|d| d.to_string()).unwrap_or_default(),
            "--durability: how many copies data on this device counts as (0 = cache only). Empty = default.",
        ));
        f.push(text(
            FieldId::MemberFailureDomain(i),
            &format!("{dev} failure domain"),
            m.failure_domain.as_deref().unwrap_or(""),
            "--failure_domain: what fails together (shelf1, rack2); replicas and parity go to different domains. Empty = its own.",
        ));
    }
}

/// The chosen filesystem's extra mkfs arguments (ext4, XFS or btrfs).
fn mkfs_extra(a: &cachyinstall_core::answers::Answers) -> &[String] {
    match a.filesystem {
        Filesystem::Xfs => &a.xfs.extra_args,
        Filesystem::Btrfs => &a.btrfs.extra_args,
        _ => &a.ext4.extra_args,
    }
}

/// The text a text field edits.
pub fn text_value(w: &Wizard, id: FieldId) -> String {
    let a = &w.session.answers;
    let o = &a.bcachefs;
    match id {
        FieldId::Hostname => a.hostname.clone(),
        FieldId::EspSize => match &a.disk {
            Layout::Wipe { esp_size_mib, .. } => esp_size_mib.to_string(),
            Layout::Manual { .. } => String::new(),
        },
        FieldId::BcLabel => o.fs_label.clone(),
        FieldId::BcExtra => o.extra_args.join(" "),
        FieldId::MkfsExtra => mkfs_extra(a).join(" "),
        FieldId::MemberLabel(i) => a
            .members()
            .get(i)
            .and_then(|m| m.label.clone())
            .unwrap_or_default(),
        FieldId::MemberDurability(i) => a
            .members()
            .get(i)
            .and_then(|m| m.durability.map(|d| d.to_string()))
            .unwrap_or_default(),
        FieldId::MemberFailureDomain(i) => a
            .members()
            .get(i)
            .and_then(|m| m.failure_domain.clone())
            .unwrap_or_default(),
        FieldId::Cmdline => a.boot.cmdline.clone(),
        FieldId::JournalSize => a.journal_max_use.clone(),
        FieldId::SwapSize => a.swap.size_mib.to_string(),
        FieldId::ZramSize => a.swap.zram_size.clone(),
        FieldId::ZswapMaxPool => a.swap.zswap_max_pool_percent.to_string(),
        FieldId::ZswapAccept => a.swap.zswap_accept_threshold_percent.to_string(),
        FieldId::UserName => a.user.name.clone(),
        FieldId::FullName => a.user.full_name.clone(),
        FieldId::EnvVar(i) => a.environment.get(i).cloned().unwrap_or_default(),
        FieldId::ReposDir => a.repos_dir(),
        FieldId::HomeDir(i) => a
            .home_dirs
            .entries()
            .get(i)
            .map(|e| e.2.to_owned())
            .unwrap_or_default(),
        _ => String::new(),
    }
}

fn member_mut(w: &mut Wizard, i: usize) -> Option<&mut Member> {
    match &mut w.session.answers.disk {
        Layout::Wipe { disk, extra, .. } => {
            if i == 0 {
                Some(disk)
            } else {
                extra.get_mut(i - 1)
            }
        }
        Layout::Manual { root, .. } => root.get_mut(i),
    }
}

/// `v` as a percentage, 0-100.
fn percent(v: &str) -> Option<u8> {
    v.trim().parse().ok().filter(|n| *n <= 100)
}

/// Stores an edited text (or secret). Returns an error message for unusable input.
pub fn set_text(w: &mut Wizard, id: FieldId, v: String) -> Result<(), String> {
    let a = &mut w.session.answers;
    let opt = |v: &str| (!v.trim().is_empty()).then(|| v.trim().to_owned());
    match id {
        FieldId::Hostname => a.hostname = v.trim().to_owned(),
        FieldId::EspSize => {
            let n: u64 = v
                .trim()
                .parse()
                .map_err(|_| format!("`{v}` is not a number of MiB"))?;
            if let Layout::Wipe { esp_size_mib, .. } = &mut a.disk {
                *esp_size_mib = n;
            }
        }
        FieldId::SwapSize => {
            a.swap.size_mib = v
                .trim()
                .parse()
                .map_err(|_| format!("`{v}` is not a number of MiB"))?;
        }
        FieldId::ZramSize => a.swap.zram_size = v.trim().to_owned(),
        FieldId::ZswapMaxPool => {
            a.swap.zswap_max_pool_percent = percent(&v)
                .filter(|n| *n >= 1)
                .ok_or_else(|| format!("`{v}` is not a percentage from 1 to 100"))?;
        }
        FieldId::ZswapAccept => {
            a.swap.zswap_accept_threshold_percent =
                percent(&v).ok_or_else(|| format!("`{v}` is not a percentage from 0 to 100"))?;
        }
        FieldId::BcLabel => a.bcachefs.fs_label = v.trim().to_owned(),
        FieldId::BcExtra => {
            a.bcachefs.extra_args = v.split_whitespace().map(str::to_owned).collect()
        }
        FieldId::MkfsExtra => {
            let args = v.split_whitespace().map(str::to_owned).collect();
            match a.filesystem {
                Filesystem::Xfs => a.xfs.extra_args = args,
                Filesystem::Btrfs => a.btrfs.extra_args = args,
                _ => a.ext4.extra_args = args,
            }
        }
        FieldId::BcPassphrase => {
            a.bcachefs.passphrase = Secret::new(v);
        }
        FieldId::BcPassphrase2 => w.passphrase2 = Secret::new(v),
        FieldId::MemberLabel(i) => {
            if let Some(m) = member_mut(w, i) {
                m.label = opt(&v);
            }
        }
        FieldId::MemberDurability(i) => {
            let d = match opt(&v) {
                None => None,
                Some(s) => Some(
                    s.parse::<u8>()
                        .map_err(|_| format!("`{s}` is not a durability (0-4)"))?,
                ),
            };
            if let Some(m) = member_mut(w, i) {
                m.durability = d;
            }
        }
        FieldId::MemberFailureDomain(i) => {
            if let Some(m) = member_mut(w, i) {
                m.failure_domain = opt(&v);
            }
        }
        FieldId::Cmdline => a.boot.cmdline = v.split_whitespace().collect::<Vec<_>>().join(" "),
        FieldId::JournalSize => a.journal_max_use = v.trim().to_owned(),
        FieldId::UserName => a.user.name = v.trim().to_owned(),
        FieldId::FullName => a.user.full_name = v.trim().to_owned(),
        FieldId::ReposDir => {
            let v = v
                .trim()
                .trim_start_matches("~/")
                .trim_matches('/')
                .to_owned();
            // The default follows the documents folder's name.
            a.repos_dir = if v == a.repos_dir_default() {
                String::new()
            } else {
                v
            };
        }
        FieldId::EnvVar(i) => {
            let v = v.trim().to_owned();
            if !v.is_empty() && !cachyinstall_core::answers::is_env_line(&v) {
                return Err(format!("`{v}` must look like KEY=value"));
            }
            match (a.environment.get_mut(i), v.is_empty()) {
                (Some(_), true) => {
                    a.environment.remove(i);
                }
                (Some(e), false) => *e = v,
                (None, false) => a.environment.push(v),
                (None, true) => {}
            }
        }
        FieldId::HomeDir(i) => {
            if let Some(name) = a.home_dirs.get_mut(i) {
                *name = v.trim().to_owned();
            }
        }
        FieldId::Password => {
            a.user.password = Secret::new(v);
            a.user.password_hash = None;
        }
        FieldId::Password2 => w.password2 = Secret::new(v),
        FieldId::RootPassword => {
            a.user.root_password = Secret::new(v);
            a.user.root_password_hash = None;
        }
        FieldId::RootPassword2 => w.root_password2 = Secret::new(v),
        _ => {}
    }
    Ok(())
}

fn none_if_default(options: &[String], i: usize) -> Option<String> {
    options.get(i).filter(|v| *v != "default").cloned()
}

/// Stores choice `i` of a choice field.
pub fn set_choice(w: &mut Wizard, id: FieldId, options: &[String], i: usize) {
    if let FieldId::BootChoice(ci) = id {
        set_boot_choice(w, ci, i);
        return;
    }
    let hw = w.session.hardware.clone();
    let a = &mut w.session.answers;
    let Some(value) = options.get(i).cloned() else {
        return;
    };
    let o = &mut a.bcachefs;
    match id {
        FieldId::Lang => a.locale.lang = value,
        FieldId::Formats => a.locale.formats = if i == 0 { String::new() } else { value },
        FieldId::Lc(idx) => {
            if let Some(slot) = a.locale.lc_mut(idx) {
                *slot = if i == 0 { String::new() } else { value };
            }
        }
        FieldId::Keymap => a.locale.keymap = value,
        FieldId::Timezone => a.locale.timezone = value,
        FieldId::DiskMode => {
            a.disk = if i == 0 {
                Layout::Wipe {
                    disk: Member::default(),
                    esp_size_mib: 2048,
                    extra: Vec::new(),
                }
            } else {
                Layout::Manual {
                    esp: String::new(),
                    format_esp: false,
                    root: Vec::new(),
                }
            };
        }
        FieldId::WipeDisk => {
            if let (Layout::Wipe { disk, extra, .. }, Some(d)) = (&mut a.disk, hw.disks.get(i)) {
                disk.device = d.path.clone();
                extra.retain(|m| m.device != d.path);
            }
        }
        FieldId::ManualEsp => {
            let parts: Vec<String> = hw
                .disks
                .iter()
                .flat_map(|d| &d.partitions)
                .map(|p| p.path.clone())
                .collect();
            if let (Layout::Manual { esp, root, .. }, Some(p)) = (&mut a.disk, parts.get(i)) {
                esp.clone_from(p);
                root.retain(|m| m.device != *p);
            }
        }
        FieldId::Filesystem => {
            a.filesystem = Filesystem::ALL.get(i).copied().unwrap_or_default();
        }
        FieldId::SwapKind => a.swap.mode = SwapMode::ALL.get(i).copied(),
        FieldId::ZramAlgorithm => a.swap.zram_algorithm = value,
        FieldId::ZswapCompressor => a.swap.zswap_compressor = value,
        FieldId::SwapPartition => {
            if let Some(p) = hw.disks.iter().flat_map(|d| &d.partitions).nth(i) {
                a.swap.partition.clone_from(&p.path);
            }
        }
        FieldId::BcBlockSize => o.block_size = none_if_default(options, i),
        FieldId::BcCompression => o.compression = none_if_default(options, i),
        FieldId::BcBackgroundCompression => o.background_compression = none_if_default(options, i),
        FieldId::BcDataChecksum => o.data_checksum = none_if_default(options, i),
        FieldId::BcMetadataChecksum => o.metadata_checksum = none_if_default(options, i),
        FieldId::BcStrHash => o.str_hash = none_if_default(options, i),
        FieldId::BcDataReplicas => {
            o.data_replicas = none_if_default(options, i).and_then(|v| v.parse().ok())
        }
        FieldId::BcMetadataReplicas => {
            o.metadata_replicas = none_if_default(options, i).and_then(|v| v.parse().ok())
        }
        FieldId::BcJournalReplicas => {
            o.journal_replicas = none_if_default(options, i).and_then(|v| v.parse().ok())
        }
        FieldId::BcForeground => o.foreground_target = none_if_default(options, i),
        FieldId::BcBackground => o.background_target = none_if_default(options, i),
        FieldId::BcPromote => o.promote_target = none_if_default(options, i),
        FieldId::BcMetadata => o.metadata_target = none_if_default(options, i),
        FieldId::Loader => a.boot.loader = Bootloader::ALL.get(i).copied().unwrap_or_default(),
        FieldId::Ext4BlockSize => a.ext4.block_size = none_if_default(options, i),
        FieldId::Ext4InodeSize => a.ext4.inode_size = none_if_default(options, i),
        FieldId::Ext4Reserved => {
            a.ext4.reserved_percent = none_if_default(options, i).and_then(|v| v.parse().ok());
        }
        FieldId::XfsBlockSize => a.xfs.block_size = none_if_default(options, i),
        FieldId::BtrfsCsum => a.btrfs.checksum = none_if_default(options, i),
        FieldId::BtrfsData => a.btrfs.data_profile = none_if_default(options, i),
        FieldId::BtrfsMeta => a.btrfs.metadata_profile = none_if_default(options, i),
        FieldId::BtrfsNode => a.btrfs.node_size = none_if_default(options, i),
        FieldId::BtrfsCompress => a.btrfs.compression = value,
        FieldId::ZfsAshift => a.zfs.ashift = value,
        FieldId::ZfsCompression => a.zfs.compression = value,
        FieldId::ZfsRecordsize => a.zfs.recordsize = none_if_default(options, i),
        FieldId::ZfsAtime => a.zfs.atime = value,
        FieldId::AmdPstate => a.boot.amd_pstate = if i == 0 { String::new() } else { value },
        FieldId::RootMode => {
            a.user.root = [RootLogin::Locked, RootLogin::Same, RootLogin::Separate][i.min(2)];
        }
        _ => {}
    }
}

/// Stores the picks of a multi-select field.
pub fn set_multi(w: &mut Wizard, id: FieldId, picked: &[bool]) {
    let hw = w.session.hardware.clone();
    let a = &mut w.session.answers;
    match id {
        FieldId::ExtraDisks => {
            if let Layout::Wipe { disk, extra, .. } = &mut a.disk {
                let old = std::mem::take(extra);
                for (d, p) in hw.disks.iter().zip(picked) {
                    if *p && d.path != disk.device && !d.in_use {
                        // Keep options of disks that stay picked.
                        extra.push(
                            old.iter()
                                .find(|m| m.device == d.path)
                                .cloned()
                                .unwrap_or_else(|| Member::new(&d.path)),
                        );
                    }
                }
            }
        }
        FieldId::ManualRoot => {
            let parts: Vec<&Partition> = hw.disks.iter().flat_map(|d| &d.partitions).collect();
            if let Layout::Manual { esp, root, .. } = &mut a.disk {
                let old = std::mem::take(root);
                for (p, on) in parts.iter().zip(picked) {
                    if *on && p.path != *esp && !p.mounted {
                        root.push(
                            old.iter()
                                .find(|m| m.device == p.path)
                                .cloned()
                                .unwrap_or_else(|| Member::new(&p.path)),
                        );
                    }
                }
            }
        }
        _ => {}
    }
}

/// Flips a toggle.
pub fn toggle_field(w: &mut Wizard, id: FieldId) {
    let a = &mut w.session.answers;
    match id {
        FieldId::RankMirrors => a.rank_mirrors = !a.rank_mirrors,
        FieldId::Multilib => a.multilib = !a.multilib,
        FieldId::ZswapShrinker => a.swap.zswap_shrinker = !a.swap.zswap_shrinker,
        FieldId::MitigationsOff => a.boot.mitigations_off = !a.boot.mitigations_off,
        FieldId::Ext4Journal => a.ext4.journal = !a.ext4.journal,
        FieldId::Ext4FastCommit => a.ext4.fast_commit = !a.ext4.fast_commit,
        FieldId::XfsReflink => a.xfs.reflink = !a.xfs.reflink,
        FieldId::XfsBigtime => a.xfs.bigtime = !a.xfs.bigtime,
        FieldId::XfsRmapbt => a.xfs.rmapbt = !a.xfs.rmapbt,
        FieldId::SplitLock => a.boot.split_lock_mitigate = !a.boot.split_lock_mitigate,
        FieldId::FormatEsp => {
            if let Layout::Manual { format_esp, .. } = &mut a.disk {
                *format_esp = !*format_esp;
            }
        }
        FieldId::BcErasureCode => a.bcachefs.erasure_code = !a.bcachefs.erasure_code,
        FieldId::BcDiscard => a.bcachefs.discard = !a.bcachefs.discard,
        FieldId::BcEncrypted => a.bcachefs.encrypted = !a.bcachefs.encrypted,
        FieldId::Kernel(i) => {
            if let Some(k) = KERNELS.get(i) {
                flip(&mut a.boot.kernels, k);
            }
        }
        FieldId::KernelModule(i) => {
            if let Some((m, _)) = KERNEL_MODULES.get(i) {
                flip(&mut a.boot.modules, m);
            }
        }
        FieldId::SourceKernel(i) => {
            let r = w
                .session
                .catalog
                .category(SOURCE_KERNELS)
                .and_then(|c| c.items.get(i).map(|item| ItemRef::new(&c.id, &item.id)));
            if let Some(r) = r {
                w.toggle_item(&r);
            }
        }
        _ => {}
    }
}

/// The hidden single-choice catalog categories (CPU scheduler, process priorities): not
/// packages to browse but how the system runs, so the Boot page shows them as choices.
fn boot_choices(w: &Wizard, f: &mut Vec<Field>) {
    let cats: Vec<(usize, &Category)> = w
        .session
        .catalog
        .categories
        .iter()
        .enumerate()
        .filter(|(_, c)| c.hidden && c.choice == Choice::One)
        .collect();
    if cats.is_empty() {
        return;
    }
    f.push(heading("scheduling"));
    for (ci, cat) in cats {
        let choices: Vec<&Item> = cat.items.iter().filter(|i| cat.is_choice(i)).collect();
        let options: Vec<String> = choices
            .iter()
            .map(|i| i.display_name().to_owned())
            .collect();
        let current = choices
            .iter()
            .position(|i| w.selection.contains(&ItemRef::new(&cat.id, &i.id)))
            .unwrap_or(0);
        let mut field = Field::new(
            FieldId::BootChoice(ci),
            &cat.name,
            options.get(current).cloned().unwrap_or_default(),
            Kind::Choice { options, current },
            "",
        );
        field.help = Cow::Owned(
            choices
                .get(current)
                .map(|i| i.description.clone())
                .unwrap_or_default(),
        );
        f.push(field);
    }
}

/// Picks choice `i` of the hidden category at catalog index `ci`.
fn set_boot_choice(w: &mut Wizard, ci: usize, i: usize) {
    let r = w.session.catalog.categories.get(ci).and_then(|cat| {
        cat.items
            .iter()
            .filter(|x| cat.is_choice(x))
            .nth(i)
            .map(|x| ItemRef::new(&cat.id, &x.id))
    });
    if let Some(r) = r {
        w.toggle_item(&r);
    }
}

/// Adds `v` to a list, or takes it out.
fn flip(list: &mut Vec<String>, v: &str) {
    if let Some(i) = list.iter().position(|x| x == v) {
        list.remove(i);
    } else {
        list.push(v.to_owned());
    }
}
