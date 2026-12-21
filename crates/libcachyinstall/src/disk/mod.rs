//! Turns the partitioning answers into concrete partitions and commands.

use crate::answers::{Answers, Filesystem, Layout, Member};

/// GPT type code of the EFI system partition.
pub const ESP_TYPE: &str = "ef00";
/// GPT type code of a Linux x86-64 root partition (found by systemd-gpt-auto-generator).
pub const ROOT_TYPE: &str = "8304";
/// GPT type code of a plain Linux partition (extra bcachefs members).
pub const LINUX_TYPE: &str = "8300";
/// GPT type code of Linux swap.
pub const SWAP_TYPE: &str = "8200";

/// A partition to create on a wiped disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPartition {
    /// 1-based number.
    pub number: u8,
    /// Size in MiB; `None` takes the rest of the disk, but `leave_mib`.
    pub size_mib: Option<u64>,
    /// MiB left free after it, for the partition after it (`size_mib` is `None`).
    pub leave_mib: u64,
    /// GPT type code.
    pub typecode: &'static str,
    /// GPT partition name.
    pub name: &'static str,
}

/// A disk that gets a new partition table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WipedDisk {
    /// The disk.
    pub disk: String,
    /// Its new partitions.
    pub partitions: Vec<NewPartition>,
}

/// The concrete disk layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskPlan {
    /// Disks to repartition, in order.
    pub wipe: Vec<WipedDisk>,
    /// The ESP partition.
    pub esp: String,
    /// Whether the ESP is formatted.
    pub format_esp: bool,
    /// Root filesystem devices with their member options; the first one is mounted.
    pub root: Vec<(String, Member)>,
    /// The partition formatted as swap.
    pub swap: Option<String>,
}

/// The path of partition `n` of `disk`: `/dev/sda` → `/dev/sda1`,
/// `/dev/nvme0n1` → `/dev/nvme0n1p1` (a `p` after a trailing digit).
pub fn partition_path(disk: &str, n: u8) -> String {
    if disk.ends_with(|c: char| c.is_ascii_digit()) {
        format!("{disk}p{n}")
    } else {
        format!("{disk}{n}")
    }
}

/// Resolves the layout.
pub fn plan(a: &Answers) -> DiskPlan {
    match &a.disk {
        Layout::Wipe {
            disk,
            esp_size_mib,
            extra,
        } => {
            let swap_mib = a.swap.partition_mib(a.filesystem, &a.disk);
            let mut partitions = vec![
                NewPartition {
                    number: 1,
                    size_mib: Some(*esp_size_mib),
                    leave_mib: 0,
                    typecode: ESP_TYPE,
                    name: "EFI",
                },
                NewPartition {
                    number: 2,
                    size_mib: None,
                    leave_mib: swap_mib,
                    typecode: ROOT_TYPE,
                    name: "cachyos",
                },
            ];
            // Swap at the end, so the root stays partition 2.
            if swap_mib > 0 {
                partitions.push(NewPartition {
                    number: 3,
                    size_mib: None,
                    leave_mib: 0,
                    typecode: SWAP_TYPE,
                    name: "swap",
                });
            }
            let mut wipe = vec![WipedDisk {
                disk: disk.device.clone(),
                partitions,
            }];
            let mut root = vec![(partition_path(&disk.device, 2), disk.clone())];
            for m in extra {
                wipe.push(WipedDisk {
                    disk: m.device.clone(),
                    partitions: vec![NewPartition {
                        number: 1,
                        size_mib: None,
                        leave_mib: 0,
                        typecode: LINUX_TYPE,
                        name: "cachyos",
                    }],
                });
                root.push((partition_path(&m.device, 1), m.clone()));
            }
            DiskPlan {
                wipe,
                esp: partition_path(&disk.device, 1),
                format_esp: true,
                root,
                swap: (swap_mib > 0).then(|| partition_path(&disk.device, 3)),
            }
        }
        Layout::Manual {
            esp,
            format_esp,
            root,
        } => DiskPlan {
            wipe: Vec::new(),
            esp: esp.clone(),
            format_esp: *format_esp,
            root: root.iter().map(|m| (m.device.clone(), m.clone())).collect(),
            swap: a
                .swap
                .mode(a.filesystem)
                .partition()
                .then(|| a.swap.partition.clone()),
        },
    }
}

/// `sgdisk` arguments that write `w`'s new GPT (after `--zap-all`).
pub fn sgdisk_args(w: &WipedDisk) -> Vec<String> {
    let mut a = vec!["sgdisk".to_owned()];
    for p in &w.partitions {
        let end = match (p.size_mib, p.leave_mib) {
            (Some(s), _) => format!("+{s}M"),
            (None, 0) => "0".to_owned(),
            (None, l) => format!("-{l}M"),
        };
        a.push(format!("--new={}:0:{end}", p.number));
        a.push(format!("--typecode={}:{}", p.number, p.typecode));
        a.push(format!("--change-name={}:{}", p.number, p.name));
    }
    a.push(w.disk.clone());
    a
}

/// `mkfs` arguments for an ext4, XFS or btrfs root with filesystem UUID `uuid`; `extra` (the
/// options' arguments) go right before the device, and `xfs_meta` (XFS's `-m` suboptions)
/// after its UUID.
pub fn mkfs_args(
    fs: Filesystem,
    device: &str,
    uuid: &str,
    xfs_meta: &str,
    extra: &[String],
) -> Vec<String> {
    let xfs_uuid = if xfs_meta.is_empty() {
        format!("uuid={uuid}")
    } else {
        format!("uuid={uuid},{xfs_meta}")
    };
    let bcachefs_uuid = format!("--uuid={uuid}");
    let v: Vec<&str> = match fs {
        Filesystem::Ext4 => vec!["mkfs.ext4", "-F", "-L", "cachyos", "-U", uuid],
        Filesystem::Xfs => vec!["mkfs.xfs", "-f", "-L", "cachyos", "-m", &xfs_uuid],
        Filesystem::Btrfs => vec!["mkfs.btrfs", "-f", "-L", "cachyos", "-U", uuid],
        // bcachefs has its own builder: crate::bcachefs::BcachefsOptions::format_args.
        Filesystem::Bcachefs => vec!["bcachefs", "format", "--force", &bcachefs_uuid],
        // ZFS too: the plan's pool and datasets.
        Filesystem::Zfs => vec!["zpool", "create", "-f", "zpcachyos"],
    };
    let mut v: Vec<String> = v.into_iter().map(str::to_owned).collect();
    v.extend(extra.iter().cloned());
    v.push(device.to_owned());
    v
}

/// `mkfs` arguments for the ESP.
pub fn mkfs_esp_args(device: &str) -> Vec<String> {
    ["mkfs.fat", "-F", "32", "-n", "EFI", device]
        .map(str::to_owned)
        .to_vec()
}

#[cfg(test)]
mod tests;
