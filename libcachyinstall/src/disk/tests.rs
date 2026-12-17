use super::*;

#[test]
fn partition_paths() {
    assert_eq!(partition_path("/dev/sda", 1), "/dev/sda1");
    assert_eq!(partition_path("/dev/vda", 2), "/dev/vda2");
    assert_eq!(partition_path("/dev/nvme0n1", 2), "/dev/nvme0n1p2");
    assert_eq!(partition_path("/dev/mmcblk0", 1), "/dev/mmcblk0p1");
}

#[test]
fn wipe_layout_with_extra_disks() {
    let a = Answers {
        disk: Layout::Wipe {
            disk: Member {
                label: Some("ssd".into()),
                ..Member::new("/dev/nvme0n1")
            },
            esp_size_mib: 2048,
            extra: vec![Member {
                label: Some("hdd".into()),
                ..Member::new("/dev/sda")
            }],
        },
        ..Answers::default()
    };
    let p = plan(&a);
    assert_eq!(p.esp, "/dev/nvme0n1p1");
    assert!(p.format_esp);
    assert_eq!(p.wipe.len(), 2);
    let roots: Vec<(&str, Option<&str>)> = p
        .root
        .iter()
        .map(|(d, m)| (d.as_str(), m.label.as_deref()))
        .collect();
    assert_eq!(
        roots,
        [("/dev/nvme0n1p2", Some("ssd")), ("/dev/sda1", Some("hdd"))]
    );
    assert_eq!(
        sgdisk_args(&p.wipe[0]),
        [
            "sgdisk",
            "--new=1:0:+2048M",
            "--typecode=1:ef00",
            "--change-name=1:EFI",
            "--new=2:0:-8192M",
            "--typecode=2:8304",
            "--change-name=2:cachyos",
            // The default swap on bcachefs: zswap + swap partition.
            "--new=3:0:0",
            "--typecode=3:8200",
            "--change-name=3:swap",
            "/dev/nvme0n1",
        ]
    );
    assert_eq!(
        sgdisk_args(&p.wipe[1]),
        [
            "sgdisk",
            "--new=1:0:0",
            "--typecode=1:8300",
            "--change-name=1:cachyos",
            "/dev/sda"
        ]
    );
}

#[test]
fn manual_layout_keeps_partitions() {
    let a = Answers {
        disk: Layout::Manual {
            esp: "/dev/nvme0n1p1".into(),
            format_esp: false,
            root: vec![Member::new("/dev/nvme0n1p4")],
        },
        ..Answers::default()
    };
    let p = plan(&a);
    assert!(p.wipe.is_empty());
    assert!(!p.format_esp);
    assert_eq!(p.root[0].0, "/dev/nvme0n1p4");
}

#[test]
fn mkfs_commands() {
    assert_eq!(
        mkfs_esp_args("/dev/x1"),
        ["mkfs.fat", "-F", "32", "-n", "EFI", "/dev/x1"]
    );
    assert_eq!(
        mkfs_args(Filesystem::Ext4, "/dev/x2", "u", "", &[]),
        ["mkfs.ext4", "-F", "-L", "cachyos", "-U", "u", "/dev/x2"]
    );
    assert_eq!(
        mkfs_args(Filesystem::Xfs, "/dev/x2", "u", "", &[]),
        ["mkfs.xfs", "-f", "-L", "cachyos", "-m", "uuid=u", "/dev/x2"]
    );
    assert_eq!(
        mkfs_args(Filesystem::Xfs, "/dev/x2", "u", "reflink=1", &[]),
        [
            "mkfs.xfs",
            "-f",
            "-L",
            "cachyos",
            "-m",
            "uuid=u,reflink=1",
            "/dev/x2"
        ]
    );
    let extra = ["-O".to_owned(), "^has_journal".to_owned()];
    assert_eq!(
        mkfs_args(Filesystem::Ext4, "/dev/x2", "u", "", &extra),
        [
            "mkfs.ext4",
            "-F",
            "-L",
            "cachyos",
            "-U",
            "u",
            "-O",
            "^has_journal",
            "/dev/x2"
        ]
    );
}
