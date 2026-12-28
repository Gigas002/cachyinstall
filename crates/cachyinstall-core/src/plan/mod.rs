//! The install plan: every action the installer performs, computed up front from the
//! answers, the catalog and the hardware.
//!
//! Building a plan has no side effects. Real mode hands it to a
//! [`crate::runner::Runner`]; `--dry-run` and `plan` print it with [`Plan::to_script`];
//! `--demo` walks it with the demo runner. The order follows CachyOS Calamares' online
//! sequence (`settings_online.conf`).

use std::fmt::Write as _;

use crate::answers::{Answers, Bootloader, Filesystem, RootLogin, Secret, SwapMode, XDG_USER_DIRS};
use crate::catalog::{AurHelper, Catalog, ParuRepo, Resolved};
use crate::disk;
use crate::error::{Error, Result};
use crate::hardware::{Hardware, IsaLevel};
use crate::pacman;
use crate::system;

/// Values the plan needs that come from outside: where to mount, and identifiers the
/// app generates (random in real mode, fixed in tests).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Context {
    /// Mount point of the new system.
    pub target: String,
    /// The new system's `/etc/machine-id` (32 hex digits).
    pub machine_id: String,
    /// UUID of the new root filesystem.
    pub root_uuid: String,
    /// Directory on tmpfs for the passphrase file.
    pub run_dir: String,
    /// Dotfiles (paths under `dotfiles_root`) edited before the install: their copies in
    /// [`staged_dir`] replace the repository's, already rewritten.
    pub staged: Vec<String>,
}

/// Where edited dotfiles wait on the live system: `<run_dir>/configs/<dotfile>`.
pub fn staged_dir(run_dir: &str) -> String {
    format!("{run_dir}/configs")
}

/// Where a dotfile lands in the new system, and whether the user owns it.
pub fn dotfile_dest(dotfile: &str, user: &str) -> (String, bool) {
    match dotfile.strip_prefix("HOME/") {
        Some(rel) => (format!("/home/{user}/{rel}"), true),
        None => (format!("/{dotfile}"), false),
    }
}

/// How the copied `dotfile` is fitted to this machine and user: `(path under
/// dotfiles_root, (from, to) pairs)`, the items' rules file by file, then the owner's
/// home becoming the user's in everything under it.
pub fn dotfile_rewrites(
    a: &Answers,
    hw: &Hardware,
    r: &Resolved,
    dotfile: &str,
) -> Vec<(String, Vec<(String, String)>)> {
    let user = &a.user.name;
    let home = format!("/home/{user}");
    let owner = r.dotfiles_home.rsplit('/').next().unwrap_or_default();
    let monitor = |i: usize| hw.monitors.get(i).map(|m| m.name.clone());
    let mode = |i: usize| {
        hw.monitors
            .get(i)
            .filter(|m| !m.mode.is_empty())
            .map(|m| m.mode.clone())
    };
    let full_name = if a.user.full_name.trim().is_empty() {
        user.clone()
    } else {
        a.user.full_name.trim().to_owned()
    };
    let vars = [
        ("{user}", Some(user.clone())),
        ("{home}", Some(home.clone())),
        ("{full_name}", Some(full_name)),
        ("{repos}", Some(a.repos_dir())),
        ("{monitor2}", monitor(1)),
        ("{mode2}", mode(1)),
        ("{monitor}", monitor(0)),
        ("{mode}", mode(0)),
    ];
    let mut out: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for rw in &r.rewrites {
        let inside = rw.file == dotfile || rw.file.starts_with(&format!("{dotfile}/"));
        if !inside || (rw.others && owner == user.as_str()) {
            continue;
        }
        let Some(to) = system::fill(&rw.to, &vars) else {
            continue;
        };
        match out.iter_mut().find(|(f, _)| *f == rw.file) {
            Some((_, pairs)) => pairs.push((rw.from.clone(), to)),
            None => out.push((rw.file.clone(), vec![(rw.from.clone(), to)])),
        }
    }
    let old = r.dotfiles_home.trim_end_matches('/');
    if !old.is_empty() && old != home {
        out.push((
            dotfile.to_owned(),
            vec![(format!("{old}/"), format!("{home}/"))],
        ));
    }
    out
}

/// File contents: text, or a secret that is never shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    /// Shown in scripts and logs.
    Text(String),
    /// Written, but shown as `<hidden>`.
    Secret(Secret),
}

/// One thing to do. Paths are on the live system (target paths include the mount point).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Runs a command on the live system.
    Run {
        /// Program and arguments.
        argv: Vec<String>,
        /// Fed to stdin.
        stdin: Option<Secret>,
        /// A failure is a warning, not the end of the install.
        optional: bool,
        /// Extra attempts after a failure (network operations).
        retries: u8,
    },
    /// Runs a command inside the new system (`arch-chroot`), as root or as a user in
    /// their home.
    Chroot {
        /// Program and arguments.
        argv: Vec<String>,
        /// Run as this user, in their home.
        user: Option<String>,
        /// Fed to stdin.
        stdin: Option<Secret>,
        /// A failure is a warning.
        optional: bool,
        /// Extra attempts after a failure.
        retries: u8,
    },
    /// Writes a file (creating parent directories).
    Write {
        /// The file.
        path: String,
        /// Its contents.
        content: Content,
        /// Permission bits.
        mode: u32,
    },
    /// Appends text to a file.
    Append {
        /// The file.
        path: String,
        /// The text.
        text: String,
    },
    /// Sets `KEY="value"` in a shell-style config file.
    SetVar {
        /// The file.
        path: String,
        /// Variable name.
        key: String,
        /// Value.
        value: String,
    },
    /// Replaces text in a file, or in every text file under a directory. A missing
    /// path is not an error (its copy failed, which was already a warning).
    Replace {
        /// The file or directory.
        path: String,
        /// `(from, to)`, applied in one pass ([`system::replace_all`]).
        pairs: Vec<(String, String)>,
    },
    /// Copies the live `pacman.conf`, adding the optimized repositories for `isa`.
    PacmanConf {
        /// The live system's config to start from.
        source: String,
        /// Where the new system's goes.
        dest: String,
        /// Repository level.
        isa: IsaLevel,
        /// Whether `[multilib]` is on.
        multilib: bool,
    },
    /// Writes `/etc/fstab`; the ESP's UUID is read with `blkid` when it runs.
    Fstab {
        /// The file.
        dest: String,
        /// The root entry, and btrfs's other subvolumes.
        root: Vec<system::FstabEntry>,
        /// The ESP partition.
        esp: String,
        /// Swap: a partition (its UUID read with `blkid` too) or the swap file's path.
        swap: Option<String>,
    },
    /// Removes a file if it exists.
    Remove {
        /// The file.
        path: String,
    },
    /// Copies the installer's log into the new system.
    SaveLog {
        /// The destination.
        dest: String,
    },
}

/// A titled group of actions (one line of the progress screen).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// Shown while it runs.
    pub title: String,
    /// What it does.
    pub actions: Vec<Action>,
}

/// The whole install.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// Steps, in order.
    pub steps: Vec<Step>,
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| (*x).to_owned()).collect()
}

fn run(argv: Vec<String>) -> Action {
    Action::Run {
        argv,
        stdin: None,
        optional: false,
        retries: 0,
    }
}

fn chroot(argv: Vec<String>) -> Action {
    Action::Chroot {
        argv,
        user: None,
        stdin: None,
        optional: false,
        retries: 0,
    }
}

fn optional(mut a: Action) -> Action {
    match &mut a {
        Action::Run { optional, .. } | Action::Chroot { optional, .. } => *optional = true,
        _ => {}
    }
    a
}

fn retry(mut a: Action, n: u8) -> Action {
    match &mut a {
        Action::Run { retries, .. } | Action::Chroot { retries, .. } => *retries = n,
        _ => {}
    }
    a
}

fn as_user(mut a: Action, name: &str) -> Action {
    if let Action::Chroot { user, .. } = &mut a {
        *user = Some(name.to_owned());
    }
    a
}

fn write(path: String, text: String) -> Action {
    Action::Write {
        path,
        content: Content::Text(text),
        mode: 0o644,
    }
}

/// Takes out what chwd installs for X11: X.Org drivers (and the X server they pulled)
/// and VirtualBox's X11 tools (for their `-nox` build).
const NO_X11: &str = r#"x=$(pacman -Qqs '^xf86-(video|input)-')
[ -z "$x" ] || pacman -Rns --noconfirm $x
if pacman -Q virtualbox-guest-utils >/dev/null 2>&1; then
  pacman -Rdd --noconfirm virtualbox-guest-utils && pacman -S --noconfirm --needed virtualbox-guest-utils-nox
fi
o=$(pacman -Qqdt) && [ -n "$o" ] && pacman -Rns --noconfirm $o
true"#;

/// Builds the plan. The answers are validated first.
pub fn build(a: &Answers, catalog: &Catalog, hw: &Hardware, ctx: &Context) -> Result<Plan> {
    a.validate(catalog, hw)?;
    let mut resolved = catalog
        .resolve(&a.selection(catalog))
        .map_err(Error::Answers)?;
    resolved.aur.extend(a.packages.extra_aur.iter().cloned());
    resolved.asdeps = catalog.dependency_packages(&a.selection(catalog), &a.asdeps());
    Ok(Builder {
        a,
        hw,
        ctx,
        r: &resolved,
    }
    .plan())
}

struct Builder<'a> {
    a: &'a Answers,
    hw: &'a Hardware,
    ctx: &'a Context,
    r: &'a Resolved,
}

impl Builder<'_> {
    fn t(&self, path: &str) -> String {
        format!("{}{path}", self.ctx.target)
    }

    fn plymouth(&self) -> bool {
        self.r.packages.contains("plymouth")
            || self.a.packages.extra.iter().any(|p| p == "plymouth")
    }

    /// Only the catalog item: it also enables the units the hook's part hands over to.
    fn bootvine(&self) -> bool {
        self.r.packages.contains("bootvine")
    }

    fn passphrase_file(&self) -> String {
        format!("{}/passphrase", self.ctx.run_dir)
    }

    fn plan(&self) -> Plan {
        let mut steps = vec![
            self.prepare(),
            self.partition(),
            self.format(),
            self.mount(),
            self.init_pacman(),
            self.repositories(),
            self.pacstrap(),
        ];
        if self.a.filesystem == Filesystem::Bcachefs {
            steps.push(self.bcachefs_module());
        }
        steps.push(self.configure());
        if self.a.filesystem == Filesystem::Zfs {
            steps.push(self.zfs_setup());
        }
        steps.push(self.swap());
        if !self.r.no_chwd {
            steps.push(Step {
                title: "Install drivers (chwd)".into(),
                actions: vec![
                    retry(chroot(s(&["chwd", "--autoconfigure"])), 2),
                    // No X11 here: chwd's profiles add X.Org drivers (xf86-video-*,
                    // which pull the X server) and the X11 VirtualBox tools.
                    optional(chroot(vec!["sh".into(), "-c".into(), NO_X11.into()])),
                ],
            });
        }
        if let Some(step) = self.packages() {
            steps.push(step);
        }
        steps.push(self.user());
        steps.push(self.fstab());
        steps.push(self.initramfs());
        steps.push(self.bootloader());
        steps.push(self.services());
        if let Some(step) = self.aur_helper_pkgbuilds() {
            steps.push(step);
        }
        if let Some(step) = self.paru_repos() {
            steps.push(step);
        }
        if let Some(step) = self.aur() {
            steps.push(step);
        }
        if let Some(step) = self.dotfiles() {
            steps.push(step);
        }
        if let Some(step) = self.user_paru_repos() {
            steps.push(step);
        }
        if let Some(step) = self.commands() {
            steps.push(step);
        }
        if let Some(step) = self.asdeps() {
            steps.push(step);
        }
        steps.push(self.finish());
        steps.retain(|s| !s.actions.is_empty());
        Plan { steps }
    }

    fn prepare(&self) -> Step {
        Step {
            title: "Prepare the live system".into(),
            actions: vec![
                optional(run(s(&["timedatectl", "set-ntp", "true"]))),
                // Leftovers of an earlier attempt.
                optional(run(vec![
                    "umount".into(),
                    "--recursive".into(),
                    self.ctx.target.clone(),
                ])),
            ]
            .into_iter()
            // Exported, the pool imports cleanly on the first boot.
            .chain(
                (self.a.filesystem == Filesystem::Zfs)
                    .then(|| optional(run(s(&["zpool", "export", system::ZFS_POOL])))),
            )
            .collect(),
        }
    }

    fn partition(&self) -> Step {
        let plan = disk::plan(self.a);
        let mut actions = Vec::new();
        for w in &plan.wipe {
            actions.push(run(s(&["wipefs", "--all", "--force", &w.disk])));
            actions.push(run(s(&["sgdisk", "--zap-all", &w.disk])));
            actions.push(run(disk::sgdisk_args(w)));
            actions.push(optional(run(s(&["partprobe", &w.disk]))));
        }
        if !actions.is_empty() {
            actions.push(run(s(&["udevadm", "settle"])));
        }
        Step {
            title: "Partition disks".into(),
            actions,
        }
    }

    fn format(&self) -> Step {
        let plan = disk::plan(self.a);
        let mut actions = Vec::new();
        if plan.format_esp {
            actions.push(run(disk::mkfs_esp_args(&plan.esp)));
        }
        if let Some(swap) = &plan.swap {
            actions.push(run(s(&["mkswap", "--label", "swap", swap])));
        }
        match self.a.filesystem {
            Filesystem::Bcachefs => {
                let o = &self.a.bcachefs;
                if o.encrypted {
                    actions.push(Action::Write {
                        path: self.passphrase_file(),
                        content: Content::Secret(o.passphrase.clone()),
                        mode: 0o600,
                    });
                }
                let devs: Vec<(&str, &crate::answers::Member)> =
                    plan.root.iter().map(|(d, m)| (d.as_str(), m)).collect();
                actions.push(run(o.format_args(
                    &devs,
                    &self.ctx.root_uuid,
                    &self.passphrase_file(),
                )));
            }
            Filesystem::Zfs => actions.extend(self.zfs_pool(&plan.root[0].0)),
            fs => {
                let (meta, extra) = match fs {
                    Filesystem::Xfs => (self.a.xfs.meta(), self.a.xfs.args()),
                    Filesystem::Btrfs => (String::new(), self.a.btrfs.args()),
                    _ => (String::new(), self.a.ext4.args()),
                };
                actions.push(run(disk::mkfs_args(
                    fs,
                    &plan.root[0].0,
                    &self.ctx.root_uuid,
                    &meta,
                    &extra,
                )));
            }
        }
        Step {
            title: "Format partitions".into(),
            actions,
        }
    }

    /// CachyOS Calamares' ZFS layout: pool `zpcachyos`, `ROOT/cos/root` as /, home and
    /// /var's cache and logs in their own datasets, mounted under the target. The live
    /// system's host id goes with the pool, so the new system imports it as its own.
    fn zfs_pool(&self, device: &str) -> Vec<Action> {
        let target = &self.ctx.target;
        let pool = system::ZFS_POOL;
        let mut v = vec![
            run(s(&["modprobe", "zfs"])),
            run(s(&["zgenhostid", "-f"])),
            run(vec![
                "zpool".into(),
                "create".into(),
                "-f".into(),
                "-o".into(),
                "autotrim=on".into(),
                "-O".into(),
                "acltype=posixacl".into(),
                "-O".into(),
                "xattr=sa".into(),
            ]
            .into_iter()
            .chain(self.a.zfs.args())
            .chain([
                "-O".into(),
                "mountpoint=none".into(),
                "-O".into(),
                "canmount=off".into(),
                "-R".into(),
                target.clone(),
                pool.into(),
                device.into(),
            ])
            .collect()),
        ];
        for d in [format!("{pool}/ROOT"), format!("{pool}/ROOT/cos")] {
            v.push(run(vec![
                "zfs".into(),
                "create".into(),
                "-o".into(),
                "mountpoint=none".into(),
                "-o".into(),
                "canmount=off".into(),
                d,
            ]));
        }
        v.push(run(s(&[
            "zfs",
            "create",
            "-o",
            "mountpoint=/",
            "-o",
            "canmount=noauto",
            system::ZFS_ROOT,
        ])));
        v.push(run(s(&["zfs", "mount", system::ZFS_ROOT])));
        for (d, at) in system::ZFS_DATASETS {
            v.push(run(vec![
                "zfs".into(),
                "create".into(),
                "-o".into(),
                format!("mountpoint={at}"),
                (*d).into(),
            ]));
        }
        v.push(run(vec![
            "zpool".into(),
            "set".into(),
            format!("bootfs={}", system::ZFS_ROOT),
            pool.into(),
        ]));
        v.push(run(s(&[
            "zpool",
            "set",
            "cachefile=/etc/zfs/zpool.cache",
            pool,
        ])));
        v
    }

    /// The new system imports the pool from its cache at boot, with the live system's
    /// host id, and mounts the datasets.
    fn zfs_setup(&self) -> Step {
        Step {
            title: "Set up ZFS".into(),
            actions: vec![
                run(vec![
                    "cp".into(),
                    "/etc/hostid".into(),
                    self.t("/etc/hostid"),
                ]),
                run(vec!["mkdir".into(), "-p".into(), self.t("/etc/zfs")]),
                run(vec![
                    "cp".into(),
                    "/etc/zfs/zpool.cache".into(),
                    self.t("/etc/zfs/zpool.cache"),
                ]),
                chroot(s(&[
                    "systemctl",
                    "enable",
                    "zfs.target",
                    "zfs-import-cache.service",
                    "zfs-mount.service",
                    "zfs-import.target",
                ])),
            ],
        }
    }

    fn mount(&self) -> Step {
        let plan = disk::plan(self.a);
        let target = self.ctx.target.clone();
        let mut actions = Vec::new();
        let devices = plan
            .root
            .iter()
            .map(|(d, _)| d.as_str())
            .collect::<Vec<_>>()
            .join(":");
        match self.a.filesystem {
            Filesystem::Bcachefs if self.a.bcachefs.encrypted => {
                actions.push(run(vec![
                    "bcachefs".into(),
                    "mount".into(),
                    "--passphrase-file".into(),
                    self.passphrase_file(),
                    "-o".into(),
                    "noatime".into(),
                    devices,
                    target.clone(),
                ]));
                actions.push(Action::Remove {
                    path: self.passphrase_file(),
                });
            }
            // The pool's datasets are mounted under the target already (altroot).
            Filesystem::Zfs => {}
            Filesystem::Btrfs => {
                // Subvolumes are made on the top level, then mounted in their place.
                let subvolumes = system::btrfs_subvolumes(
                    self.a.swap.mode(self.a.filesystem) == SwapMode::ZswapFile,
                );
                actions.push(run(vec![
                    "mount".into(),
                    "--mkdir".into(),
                    "-t".into(),
                    "btrfs".into(),
                    devices.clone(),
                    target.clone(),
                ]));
                for (sv, _) in &subvolumes {
                    actions.push(run(vec![
                        "btrfs".into(),
                        "subvolume".into(),
                        "create".into(),
                        format!("{target}/{sv}"),
                    ]));
                }
                actions.push(run(vec!["umount".into(), target.clone()]));
                for (sv, at) in &subvolumes {
                    actions.push(run(vec![
                        "mount".into(),
                        "--mkdir".into(),
                        "-t".into(),
                        "btrfs".into(),
                        "-o".into(),
                        format!("subvol=/{sv},{}", self.a.btrfs.mount_options()),
                        devices.clone(),
                        format!("{target}{}", at.trim_end_matches('/')),
                    ]));
                }
            }
            fs => actions.push(run(vec![
                "mount".into(),
                "--mkdir".into(),
                "-t".into(),
                fs.name().into(),
                "-o".into(),
                "noatime".into(),
                devices,
                target.clone(),
            ])),
        }
        actions.push(run(vec![
            "mount".into(),
            "--mkdir".into(),
            "-o".into(),
            "umask=0077".into(),
            plan.esp,
            format!("{target}/boot"),
        ]));
        Step {
            title: "Mount filesystems".into(),
            actions,
        }
    }

    fn init_pacman(&self) -> Step {
        // CachyOS's create-pacman-keyring and update-mirrorlist scripts.
        let mut actions = vec![
            run(s(&["pacman-key", "--init"])),
            retry(
                run(s(&[
                    "pacman",
                    "-Sy",
                    "--noconfirm",
                    "--needed",
                    "cachyos-keyring",
                ])),
                4,
            ),
            retry(
                run(s(&[
                    "pacman",
                    "-Sy",
                    "--noconfirm",
                    "--needed",
                    "archlinux-keyring",
                ])),
                4,
            ),
            run(s(&["pacman-key", "--populate"])),
        ];
        if self.a.rank_mirrors {
            actions.push(optional(run(s(&["cachyos-rate-mirrors"]))));
        }
        Step {
            title: "Initialize pacman and rank mirrors".into(),
            actions,
        }
    }

    fn repositories(&self) -> Step {
        let mut actions = vec![run(vec![
            "mkdir".into(),
            "-p".into(),
            self.t("/etc/pacman.d"),
        ])];
        for m in pacman::mirrorlists(self.hw.isa) {
            actions.push(run(vec![
                "cp".into(),
                format!("/etc/pacman.d/{m}"),
                self.t(&format!("/etc/pacman.d/{m}")),
            ]));
        }
        actions.push(run(vec![
            "cp".into(),
            "-a".into(),
            "/etc/pacman.d/gnupg".into(),
            self.t("/etc/pacman.d/"),
        ]));
        actions.push(Action::PacmanConf {
            source: "/etc/pacman-more.conf".into(),
            dest: self.t("/etc/pacman.conf"),
            isa: self.hw.isa,
            multilib: self.a.multilib,
        });
        Step {
            title: format!("Configure repositories ({})", self.hw.isa.name()),
            actions,
        }
    }

    fn pacstrap(&self) -> Step {
        let mut argv = s(&["pacstrap", "-C"]);
        argv.push(self.t("/etc/pacman.conf"));
        // -G/-M: keyring and mirror lists are already in place.
        argv.extend(s(&["-G", "-M"]));
        argv.push(self.ctx.target.clone());
        argv.extend(pacman::base_packages(
            self.a,
            self.hw,
            &self.r.replaces,
            &self.r.kernel_modules,
        ));
        argv.extend(self.r.early.iter().cloned());
        Step {
            title: "Install the base system".into(),
            actions: vec![retry(run(argv), 2)],
        }
    }

    /// The root needs a bcachefs module for every kernel; DKMS can fail for a kernel
    /// newer than the released bcachefs. The check (with its known fixes) also runs as
    /// a pacman hook after every DKMS build, so kernel updates keep a bootable system.
    fn bcachefs_module(&self) -> Step {
        Step {
            title: "Check the bcachefs module".into(),
            actions: vec![
                Action::Write {
                    path: self.t(system::BCACHEFS_CHECK_PATH),
                    content: Content::Text(system::BCACHEFS_CHECK.into()),
                    mode: 0o755,
                },
                Action::Write {
                    path: self.t(system::BCACHEFS_HOOK_PATH),
                    content: Content::Text(system::BCACHEFS_HOOK.into()),
                    mode: 0o644,
                },
                chroot(vec![system::BCACHEFS_CHECK_PATH.into()]),
            ],
        }
    }

    fn configure(&self) -> Step {
        let a = self.a;
        Step {
            title: "Configure the system".into(),
            actions: vec![
                write(
                    self.t("/etc/machine-id"),
                    format!("{}\n", self.ctx.machine_id),
                ),
                write(self.t("/etc/hostname"), format!("{}\n", a.hostname)),
                write(self.t("/etc/hosts"), system::hosts(&a.hostname)),
                Action::Append {
                    path: self.t("/etc/locale.gen"),
                    text: system::locale_gen(a),
                },
                chroot(s(&["locale-gen"])),
                write(self.t("/etc/locale.conf"), system::locale_conf(a)),
                write(self.t("/etc/vconsole.conf"), system::vconsole_conf(a)),
                chroot(vec![
                    "ln".into(),
                    "-sf".into(),
                    format!("/usr/share/zoneinfo/{}", a.locale.timezone),
                    "/etc/localtime".into(),
                ]),
                optional(chroot(s(&["hwclock", "--systohc"]))),
            ]
            .into_iter()
            .chain(
                a.environment_file()
                    .map(|t| write(self.t(crate::answers::ENVIRONMENT_FILE), t)),
            )
            .chain(a.pam_env_text().map(|text| Action::Append {
                path: self.t(crate::answers::PAM_ENV_FILE),
                text,
            }))
            .chain(
                a.journald_file()
                    .map(|t| write(self.t(crate::answers::JOURNALD_FILE), t)),
            )
            .chain(
                a.sysctl_file()
                    .map(|t| write(self.t(crate::answers::SYSCTL_FILE), t)),
            )
            .collect(),
        }
    }

    /// zram's settings (or zram off), and the swap file. zswap is a kernel parameter.
    fn swap(&self) -> Step {
        let sw = &self.a.swap;
        let mode = sw.mode(self.a.filesystem);
        let mut actions = Vec::new();
        if let Some(conf) = sw.zram_conf(self.a.filesystem) {
            actions.push(write(self.t("/etc/systemd/zram-generator.conf"), conf));
        }
        if mode == SwapMode::ZswapFile && self.a.filesystem == Filesystem::Btrfs {
            // A btrfs swap file must be NOCOW and uncompressed: btrfs makes it so.
            actions.push(chroot(vec![
                "btrfs".into(),
                "filesystem".into(),
                "mkswapfile".into(),
                "--size".into(),
                format!("{}M", sw.size_mib),
                system::BTRFS_SWAP_FILE.into(),
            ]));
        } else if mode == SwapMode::ZswapFile {
            actions.push(chroot(vec![
                "mkswap".into(),
                "--file".into(),
                system::SWAP_FILE.into(),
                "--size".into(),
                format!("{}M", sw.size_mib),
            ]));
        }
        Step {
            title: format!("Set up swap ({})", mode.name()),
            actions,
        }
    }

    /// Marks the packages of the items picked "as dependencies" (`D` on the Packages
    /// page), once everything is built; ones that failed to build are skipped.
    fn asdeps(&self) -> Option<Step> {
        let pkgs = &self.r.asdeps;
        if pkgs.is_empty() {
            return None;
        }
        let mut argv = vec![
            "sh".into(),
            "-c".into(),
            "pacman -Qq \"$@\" 2>/dev/null | xargs -r pacman -D --asdeps".into(),
            "sh".into(),
        ];
        argv.extend(pkgs.iter().cloned());
        Some(Step {
            title: "Mark packages as dependencies".into(),
            actions: vec![chroot(argv)],
        })
    }

    fn packages(&self) -> Option<Step> {
        let mut pkgs: Vec<String> = self.r.packages.iter().cloned().collect();
        for p in &self.a.packages.extra {
            if !pkgs.contains(p) {
                pkgs.push(p.clone());
            }
        }
        let clones = !self.r.pkgbuilds.is_empty()
            || !self.r.aur_helper_pkgbuilds.is_empty()
            || !self.r.dotfiles.is_empty()
            || (self.r.aur_helper == Some(AurHelper::Paru) && !self.r.paru_repos.is_empty());
        if clones && !pkgs.iter().any(|p| p == "git") {
            pkgs.push("git".into());
        }
        if pkgs.is_empty() {
            return None;
        }
        let mut argv = s(&["pacman", "-Syu", "--noconfirm", "--needed"]);
        argv.extend(pkgs);
        Some(Step {
            title: "Install selected packages".into(),
            actions: vec![retry(chroot(argv), 2)],
        })
    }

    fn user(&self) -> Step {
        let u = &self.a.user;
        let shell = self
            .r
            .login_shell
            .clone()
            .unwrap_or_else(|| "/bin/bash".into());
        let mut actions = Vec::new();
        if self.r.packages.contains(XDG_USER_DIRS) {
            // Replaces the package's own file: it's installed by now.
            actions.push(write(
                self.t("/etc/xdg/user-dirs.defaults"),
                self.a.home_dirs.defaults_file(),
            ));
        }
        if shell != "/bin/bash" {
            // Packages don't all register their shell; chsh and some logins need it.
            actions.push(chroot(vec![
                "sh".into(),
                "-c".into(),
                r#"grep -qxF "$1" /etc/shells || echo "$1" >> /etc/shells"#.into(),
                "sh".into(),
                shell.clone(),
            ]));
        }
        actions.push(chroot(vec![
            "useradd".into(),
            "--create-home".into(),
            "--groups".into(),
            system::USER_GROUPS.join(","),
            "--shell".into(),
            shell,
            "--comment".into(),
            u.full_name.clone(),
            u.name.clone(),
        ]));
        let (pw, hashed) = match &u.password_hash {
            Some(h) => (h.clone(), true),
            None => (u.password.expose().to_owned(), false),
        };
        actions.push(chpasswd(&u.name, &pw, hashed));
        match u.root {
            RootLogin::Locked => actions.push(chroot(s(&["passwd", "--lock", "root"]))),
            RootLogin::Same => actions.push(chpasswd("root", &pw, hashed)),
            RootLogin::Separate => match &u.root_password_hash {
                Some(h) => actions.push(chpasswd("root", h, true)),
                None => actions.push(chpasswd("root", u.root_password.expose(), false)),
            },
        }
        if self.r.packages.contains(XDG_USER_DIRS) {
            // Its unit only runs in graphical sessions: create the folders now.
            actions.push(as_user(chroot(s(&["xdg-user-dirs-update"])), &u.name));
        }
        // What Calamares' users module writes.
        actions.push(Action::Write {
            path: self.t("/etc/sudoers.d/10-installer"),
            content: Content::Text("%wheel ALL=(ALL) ALL\n".into()),
            mode: 0o440,
        });
        Step {
            title: format!("Create user {}", u.name),
            actions,
        }
    }

    fn fstab(&self) -> Step {
        let plan = disk::plan(self.a);
        Step {
            title: "Write the filesystem table".into(),
            actions: vec![Action::Fstab {
                dest: self.t("/etc/fstab"),
                root: system::root_entries(
                    self.a.filesystem,
                    &self.ctx.root_uuid,
                    plan.root.len(),
                    self.a.swap.mode(self.a.filesystem) == SwapMode::ZswapFile,
                    &self.a.btrfs.mount_options(),
                ),
                esp: plan.esp,
                swap: plan.swap.or_else(|| {
                    (self.a.swap.mode(self.a.filesystem) == SwapMode::ZswapFile)
                        .then(|| system::swap_file(self.a.filesystem).into())
                }),
            }],
        }
    }

    fn initramfs(&self) -> Step {
        Step {
            title: "Build the initramfs".into(),
            actions: vec![
                write(
                    self.t("/etc/mkinitcpio.conf.d/20-cachyinstall.conf"),
                    system::mkinitcpio_conf(self.a.filesystem, self.plymouth(), self.bootvine()),
                ),
                chroot(s(&["mkinitcpio", "-P"])),
            ],
        }
    }

    fn bootloader(&self) -> Step {
        let params = system::kernel_params(self.a, self.hw.cpu, self.plymouth());
        let loader = self.a.boot.loader;
        let actions = match loader {
            Bootloader::SystemdBoot => vec![
                chroot(s(&["bootctl", "install"])),
                Action::SetVar {
                    path: self.t("/etc/sdboot-manage.conf"),
                    key: "LINUX_OPTIONS".into(),
                    value: params,
                },
                chroot(s(&["sdboot-manage", "gen"])),
            ],
            Bootloader::Limine => vec![
                write(
                    self.t("/boot/limine.conf"),
                    system::limine_conf(&self.ctx.machine_id),
                ),
                write(
                    self.t("/etc/default/limine"),
                    system::limine_default(
                        &system::root_param(self.a.filesystem, &self.ctx.root_uuid),
                        &params,
                        &self.a.boot.kernels,
                    ),
                ),
                chroot(s(&["limine-install"])),
                chroot(s(&["limine-update"])),
            ],
            Bootloader::Grub => vec![
                Action::SetVar {
                    path: self.t("/etc/default/grub"),
                    key: "GRUB_CMDLINE_LINUX_DEFAULT".into(),
                    value: params,
                },
                chroot(s(&[
                    "grub-install",
                    "--target=x86_64-efi",
                    "--efi-directory=/boot",
                    "--bootloader-id=cachyos",
                    "--recheck",
                ])),
                // The removable path (EFI/BOOT/BOOTX64.EFI) too, as Calamares'
                // installEFIFallback: firmware that forgets the NVRAM entry still boots.
                // bootctl and limine-install already install their fallback.
                chroot(s(&[
                    "grub-install",
                    "--target=x86_64-efi",
                    "--efi-directory=/boot",
                    "--removable",
                ])),
                chroot(s(&["grub-mkconfig", "-o", "/boot/grub/grub.cfg"])),
            ],
        };
        Step {
            title: format!("Install {}", loader.name()),
            actions,
        }
    }

    fn services(&self) -> Step {
        let mut units: Vec<String> = system::BASE_SERVICES
            .iter()
            .map(|u| (*u).to_owned())
            .collect();
        for u in &self.r.services {
            if !units.contains(u) {
                units.push(u.clone());
            }
        }
        let mut argv = s(&["systemctl", "enable"]);
        argv.extend(units);
        let mut actions = vec![chroot(argv)];
        if !self.r.user_services.is_empty() {
            let mut argv = s(&["systemctl", "--global", "enable"]);
            argv.extend(self.r.user_services.iter().cloned());
            actions.push(chroot(argv));
        }
        Step {
            title: "Enable services".into(),
            actions,
        }
    }

    /// Builds PKGBUILDs that provide the AUR helper itself (e.g. a paru fork) using
    /// `makepkg --syncdeps --install` before `paru_repos` and AUR packages run.
    fn aur_helper_pkgbuilds(&self) -> Option<Step> {
        let r = self.r;
        if r.aur_helper_pkgbuilds.is_empty() {
            return None;
        }
        let user = &self.a.user.name;
        let sudoers = self.t("/etc/sudoers.d/99-cachyinstall-build");
        let mut actions = vec![Action::Write {
            path: sudoers.clone(),
            content: Content::Text(format!("{user} ALL=(ALL) NOPASSWD: ALL\n")),
            mode: 0o440,
        }];
        let mut cloned: Vec<&str> = Vec::new();
        for p in &r.aur_helper_pkgbuilds {
            let dir = self.clone_dir(&p.repo);
            if !cloned.contains(&p.repo.as_str()) {
                cloned.push(&p.repo);
                actions.push(optional(retry(
                    as_user(
                        chroot(vec![
                            "git".into(),
                            "clone".into(),
                            "--depth".into(),
                            "1".into(),
                            p.repo.clone(),
                            dir.clone(),
                        ]),
                        user,
                    ),
                    2,
                )));
            }
            let pkgdir = format!("{dir}/{}", p.path);
            let argv = vec![
                "env".into(),
                "-C".into(),
                pkgdir,
                "makepkg".into(),
                "--syncdeps".into(),
                "--install".into(),
                "--noconfirm".into(),
            ];
            actions.push(optional(as_user(chroot(argv), user)));
        }
        actions.push(Action::Remove { path: sudoers });
        Some(Step {
            title: "Build AUR helper".into(),
            actions,
        })
    }

    fn aur(&self) -> Option<Step> {
        let r = self.r;
        if r.aur.is_empty() && r.pkgbuilds.is_empty() {
            return None;
        }
        let user = &self.a.user.name;
        let sudoers = self.t("/etc/sudoers.d/99-cachyinstall-build");
        let mut actions = vec![Action::Write {
            path: sudoers.clone(),
            content: Content::Text(format!("{user} ALL=(ALL) NOPASSWD: ALL\n")),
            mode: 0o440,
        }];
        let helper = r.aur_helper;
        if !r.aur.is_empty()
            && let Some(h) = helper
        {
            let mut argv: Vec<String> = match h {
                AurHelper::Paru => s(&["paru", "-S", "--noconfirm", "--needed", "--skipreview"]),
                AurHelper::Yay => s(&[
                    "yay",
                    "-S",
                    "--noconfirm",
                    "--needed",
                    "--answerdiff",
                    "None",
                    "--answerclean",
                    "None",
                ]),
                AurHelper::Aura => s(&["aura", "-A", "--noconfirm", "--needed"]),
            };
            argv.extend(r.aur.iter().cloned());
            actions.push(optional(retry(as_user(chroot(argv), user), 1)));
        }
        let mut cloned: Vec<&str> = r
            .aur_helper_pkgbuilds
            .iter()
            .map(|p| p.repo.as_str())
            .collect();
        for p in &r.pkgbuilds {
            let dir = self.clone_dir(&p.repo);
            if !cloned.contains(&p.repo.as_str()) {
                cloned.push(&p.repo);
                actions.push(optional(retry(
                    as_user(
                        chroot(vec![
                            "git".into(),
                            "clone".into(),
                            "--depth".into(),
                            "1".into(),
                            p.repo.clone(),
                            dir.clone(),
                        ]),
                        user,
                    ),
                    2,
                )));
            }
            let pkgdir = format!("{dir}/{}", p.path);
            let argv = match helper {
                Some(h) if h.builds_pkgbuilds() => {
                    let mut v = vec![h.command().to_owned(), "-Bi".into(), "--noconfirm".into()];
                    if h == AurHelper::Paru {
                        // --useask: paru answers pacman's conflict question itself
                        // (paru-git replacing paru); --noconfirm alone answers "no".
                        v.push("--skipreview".into());
                        v.push("--useask".into());
                    }
                    v.push(pkgdir);
                    v
                }
                _ => vec![
                    "env".into(),
                    "-C".into(),
                    pkgdir,
                    "makepkg".into(),
                    "--syncdeps".into(),
                    "--install".into(),
                    "--noconfirm".into(),
                ],
            };
            actions.push(optional(as_user(chroot(argv), user)));
        }
        // Builds are optional: the system is complete without them, and a broken AUR
        // package must not stop the install before the build sudoers is removed.
        actions.push(Action::Remove { path: sudoers });
        Some(Step {
            title: "Build AUR packages and PKGBUILDs".into(),
            actions,
        })
    }

    /// Copies the picked configs from the dotfiles repository: `HOME/...` into the
    /// user's home as the user, the rest into `/` as root. A failed copy is a warning.
    fn dotfiles(&self) -> Option<Step> {
        let r = self.r;
        let (repo, root) = r.dotfiles_source.as_ref()?;
        if r.dotfiles.is_empty() {
            return None;
        }
        let user = &self.a.user.name;
        let dir = self.clone_dir(repo);
        let mut actions = Vec::new();
        // The AUR step already cloned it when PKGBUILDs come from the same repository.
        if !r.pkgbuilds.iter().any(|p| p.repo == *repo)
            && !r.aur_helper_pkgbuilds.iter().any(|p| p.repo == *repo)
        {
            actions.push(optional(retry(
                as_user(
                    chroot(vec![
                        "git".into(),
                        "clone".into(),
                        "--depth".into(),
                        "1".into(),
                        repo.clone(),
                        dir.clone(),
                    ]),
                    user,
                ),
                2,
            )));
        }
        let base = if root.is_empty() {
            dir
        } else {
            format!("{dir}/{root}")
        };
        // Edited copies wait on the live system; the chroot can't see it (and its
        // /tmp is a fresh tmpfs), so they pass through /var/tmp.
        let hand_over = "/var/tmp/cachyinstall-configs";
        for d in &r.dotfiles {
            let staged = self.ctx.staged.contains(d);
            let src = if staged {
                actions.push(Action::Run {
                    argv: vec![
                        "sh".into(),
                        "-c".into(),
                        r#"mkdir -p "$(dirname "$2")" && cp -rPT "$1" "$2""#.into(),
                        "sh".into(),
                        format!("{}/{d}", staged_dir(&self.ctx.run_dir)),
                        self.t(&format!("{hand_over}/{d}")),
                    ],
                    stdin: None,
                    optional: true,
                    retries: 0,
                });
                format!("{hand_over}/{d}")
            } else {
                format!("{base}/{d}")
            };
            let (dest, as_owner) = dotfile_dest(d, user);
            let copy = chroot(vec![
                "sh".into(),
                "-c".into(),
                r#"mkdir -p "$(dirname "$2")" && cp -rPT "$1" "$2""#.into(),
                "sh".into(),
                src,
                dest,
            ]);
            actions.push(optional(if as_owner { as_user(copy, user) } else { copy }));
            if staged {
                continue;
            }
            for (file, pairs) in dotfile_rewrites(self.a, self.hw, r, d) {
                actions.push(Action::Replace {
                    path: self.t(&dotfile_dest(&file, user).0),
                    pairs,
                });
            }
        }
        if !self.ctx.staged.is_empty() {
            actions.push(chroot(s(&["rm", "-rf", hand_over])));
        }
        Some(Step {
            title: "Copy configs".into(),
            actions,
        })
    }

    /// Where a git repository is cloned: a checkout in the user's repositories folder,
    /// kept for `git pull`.
    fn clone_dir(&self, repo: &str) -> String {
        format!(
            "/home/{}/{}/{}",
            self.a.user.name,
            self.a.repos_dir(),
            repo_dir(repo)
        )
    }

    /// Registers remote PKGBUILD repositories in `/etc/paru.conf` and syncs them via
    /// `paru -Sy --noconfirm --pkgbuilds` before AUR packages are built.
    fn paru_repos(&self) -> Option<Step> {
        if self.r.aur_helper != Some(AurHelper::Paru) || self.r.paru_repos.is_empty() {
            return None;
        }
        let user = &self.a.user.name;
        let sudoers = self.t("/etc/sudoers.d/99-cachyinstall-build");
        let mut actions = Vec::new();
        for pr in &self.r.paru_repos {
            actions.push(optional(append_paru_repo("/etc/paru.conf", pr)));
        }
        actions.push(Action::Write {
            path: sudoers.clone(),
            content: Content::Text(format!("{user} ALL=(ALL) NOPASSWD: ALL\n")),
            mode: 0o440,
        });
        actions.push(optional(retry(
            as_user(
                chroot(s(&["paru", "-Sy", "--noconfirm", "--pkgbuilds"])),
                user,
            ),
            2,
        )));
        actions.push(Action::Remove { path: sudoers });
        Some(Step {
            title: "Initialize paru PKGBUILD repositories".into(),
            actions,
        })
    }

    /// When the user's own `paru.conf` is copied by `dotfiles`, paru reads it instead of
    /// `/etc/paru.conf`, so also ensure the selected PKGBUILD repositories are listed there.
    fn user_paru_repos(&self) -> Option<Step> {
        if self.r.aur_helper != Some(AurHelper::Paru) || self.r.paru_repos.is_empty() {
            return None;
        }
        let own = self
            .r
            .dotfiles
            .iter()
            .any(|d| d.starts_with("HOME/.config/paru"));
        if !own {
            return None;
        }
        let user = &self.a.user.name;
        let conf = format!("/home/{user}/.config/paru/paru.conf");
        let actions = self
            .r
            .paru_repos
            .iter()
            .map(|pr| optional(as_user(append_paru_repo(&conf, pr), user)))
            .collect();
        Some(Step {
            title: "Add PKGBUILD repositories to user paru.conf".into(),
            actions,
        })
    }

    fn commands(&self) -> Option<Step> {
        let mut actions: Vec<Action> = self.r.commands.iter().map(|c| chroot(c.clone())).collect();
        for c in &self.r.user_commands {
            actions.push(as_user(chroot(c.clone()), &self.a.user.name));
        }
        (!actions.is_empty()).then(|| Step {
            title: "Run package setup commands".into(),
            actions,
        })
    }

    fn finish(&self) -> Step {
        let mut actions = vec![
            Action::SaveLog {
                dest: self.t("/var/log/cachyinstall.log"),
            },
            run(s(&["sync"])),
            optional(run(vec![
                "umount".into(),
                "--recursive".into(),
                self.ctx.target.clone(),
            ])),
        ];
        // An imported pool is still in use: export it so the new system imports it clean.
        if self.a.filesystem == Filesystem::Zfs {
            actions.push(optional(run(s(&["zpool", "export", system::ZFS_POOL]))));
        }
        Step {
            title: "Finish".into(),
            actions,
        }
    }
}

fn chpasswd(user: &str, password: &str, hashed: bool) -> Action {
    let mut argv = vec!["chpasswd".to_owned()];
    if hashed {
        argv.push("--encrypted".into());
    }
    Action::Chroot {
        argv,
        user: None,
        stdin: Some(Secret::new(format!("{user}:{password}\n"))),
        optional: false,
        retries: 0,
    }
}

/// A directory name for a git URL: its last path segment without `.git`.
pub fn repo_dir(url: &str) -> String {
    let last = url
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("repo");
    let name = last.strip_suffix(".git").unwrap_or(last);
    let clean: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        .collect();
    if clean.is_empty() || clean.starts_with('.') {
        "repo".into()
    } else {
        clean
    }
}

/// Quotes a word for a POSIX shell.
pub fn shell_quote(w: &str) -> String {
    if !w.is_empty()
        && w.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_./:=+,@%".contains(&b))
    {
        w.to_owned()
    } else {
        format!("'{}'", w.replace('\'', r"'\''"))
    }
}

/// A command line, quoted for a POSIX shell.
pub fn shell_quote_all(argv: &[String]) -> String {
    argv.iter()
        .map(|w| shell_quote(w))
        .collect::<Vec<_>>()
        .join(" ")
}

fn join(argv: &[String]) -> String {
    shell_quote_all(argv)
}

impl Action {
    /// The command line this action runs (for chroot actions: the full `arch-chroot`
    /// line). `None` for actions the installer performs itself.
    pub fn command(&self, target: &str) -> Option<Vec<String>> {
        match self {
            Self::Run { argv, .. } => Some(argv.clone()),
            Self::Chroot { argv, user, .. } => {
                let mut v = vec!["arch-chroot".to_owned()];
                if let Some(u) = user {
                    v.extend(["-u".into(), u.clone(), target.into()]);
                    v.extend([
                        "env".into(),
                        "-C".into(),
                        format!("/home/{u}"),
                        format!("HOME=/home/{u}"),
                        format!("USER={u}"),
                        format!("LOGNAME={u}"),
                    ]);
                } else {
                    v.push(target.into());
                }
                v.extend(argv.iter().cloned());
                Some(v)
            }
            _ => None,
        }
    }

    /// One line for logs and the progress screen. Secrets are hidden.
    pub fn describe(&self, target: &str) -> String {
        if let Some(cmd) = self.command(target) {
            return join(&cmd);
        }
        match self {
            Self::Write { path, mode, .. } => format!("write {path} ({mode:o})"),
            Self::Append { path, .. } => format!("append to {path}"),
            Self::SetVar { path, key, value } => format!("set {key}=\"{value}\" in {path}"),
            Self::Replace { path, pairs } => format!(
                "in {path}: {}",
                pairs
                    .iter()
                    .map(|(f, t)| format!("{f:?} -> {t:?}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Self::PacmanConf {
                source,
                dest,
                isa,
                multilib,
            } => format!(
                "{source} -> {dest} with {} repositories, multilib {}",
                isa.name(),
                if *multilib { "on" } else { "off" }
            ),
            Self::Fstab { dest, .. } => format!("write {dest}"),
            Self::Remove { path } => format!("rm -f {path}"),
            Self::SaveLog { dest } => format!("save log to {dest}"),
            Self::Run { .. } | Self::Chroot { .. } => unreachable!("handled above"),
        }
    }
}

impl Plan {
    /// Number of actions.
    pub fn len(&self) -> usize {
        self.steps.iter().map(|s| s.actions.len()).sum()
    }

    /// Whether there is nothing to do.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The plan as a readable bash script. Secrets show as `<hidden>`; actions the
    /// installer performs itself are shown as their shell equivalent.
    pub fn to_script(&self, target: &str) -> String {
        let mut out = String::from(
            "#!/usr/bin/env bash\n# Install plan written by cachyinstall. Secrets are shown as <hidden>.\nset -euo pipefail\n",
        );
        for step in &self.steps {
            let _ = write!(out, "\n# === {} ===\n", step.title);
            for a in &step.actions {
                out.push_str(&script_line(a, target));
                out.push('\n');
            }
        }
        out
    }
}

fn script_line(a: &Action, target: &str) -> String {
    match a {
        Action::Run {
            stdin,
            optional,
            retries,
            ..
        }
        | Action::Chroot {
            stdin,
            optional,
            retries,
            ..
        } => {
            let mut line = join(&a.command(target).unwrap_or_default());
            if stdin.is_some() {
                line = format!("printf '%s\\n' '<hidden>' | {line}");
            }
            if *retries > 0 {
                line = format!("{line}  # retried {retries}x");
            }
            if *optional {
                line = format!("{line} || true");
            }
            line
        }
        Action::Write {
            path,
            content,
            mode,
        } => match content {
            Content::Text(t) => format!(
                "install -Dm{mode:o} /dev/stdin {} <<'EOF'\n{}EOF",
                shell_quote(path),
                if t.ends_with('\n') {
                    t.clone()
                } else {
                    format!("{t}\n")
                }
            ),
            Content::Secret(_) => format!(
                "install -Dm{mode:o} /dev/stdin {} <<< '<hidden>'",
                shell_quote(path)
            ),
        },
        Action::Append { path, text } => format!("cat >> {} <<'EOF'\n{text}EOF", shell_quote(path)),
        Action::Replace { path, pairs } => {
            let exprs: Vec<String> = pairs
                .iter()
                .map(|(f, t)| {
                    let esc = |s: &str| {
                        s.replace('\\', "\\\\")
                            .replace('|', "\\|")
                            .replace('&', "\\&")
                            .replace('\n', "\\n")
                    };
                    format!("-e {}", shell_quote(&format!("s|{}|{}|g", esc(f), esc(t))))
                })
                .collect();
            format!(
                "find {} -type f -exec sed -i {} {{}} +  # all pairs in one pass",
                shell_quote(path),
                exprs.join(" ")
            )
        }
        Action::SetVar { path, key, value } => format!(
            "sed -i 's|^#\\?{key}=.*|{key}=\"{value}\"|' {}",
            shell_quote(path)
        ),
        Action::PacmanConf {
            source,
            dest,
            isa,
            multilib,
        } => format!(
            "cp {source} {}  # plus [{}] repositories in front of [cachyos], [multilib] {}",
            shell_quote(dest),
            isa.name(),
            if *multilib { "on" } else { "commented out" }
        ),
        Action::Fstab {
            dest,
            root,
            esp,
            swap,
        } => {
            let swap = match swap {
                Some(d) if d.starts_with("/dev/") => {
                    format!("UUID=$(blkid -s UUID -o value {d}) none swap defaults 0 0\n")
                }
                Some(f) => format!("{f} none swap defaults 0 0\n"),
                None => String::new(),
            };
            let root: String = root
                .iter()
                .map(|r| {
                    format!(
                        "{} {} {} {} 0 {}\n",
                        r.source, r.target, r.fstype, r.options, r.pass
                    )
                })
                .collect();
            format!(
                "cat > {} <<EOF\n{root}UUID=$(blkid -s UUID -o value {esp}) /boot vfat defaults,umask=0077 0 2\n{swap}tmpfs /tmp tmpfs defaults,noatime,mode=1777 0 0\nEOF",
                shell_quote(dest),
            )
        }
        Action::Remove { path } => format!("rm -f {}", shell_quote(path)),
        Action::SaveLog { dest } => format!("cp /var/log/cachyinstall.log {}", shell_quote(dest)),
    }
}

fn paru_repo_section(pr: &ParuRepo) -> String {
    let mut out = format!("\n[{}]\nUrl = {}\n", pr.name, pr.url);
    if !pr.path.is_empty() {
        let _ = writeln!(out, "Path = {}", pr.path);
    }
    if pr.skip_review {
        out.push_str("SkipReview\n");
    }
    out
}

fn append_paru_repo(conf: &str, pr: &ParuRepo) -> Action {
    chroot(vec![
        "sh".into(),
        "-c".into(),
        r#"grep -qxF "[$2]" "$1" 2>/dev/null || printf '%s' "$3" >> "$1""#.into(),
        "sh".into(),
        conf.into(),
        pr.name.clone(),
        paru_repo_section(pr),
    ])
}

#[cfg(test)]
mod tests;
