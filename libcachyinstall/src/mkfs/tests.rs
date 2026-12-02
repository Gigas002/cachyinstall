use super::*;

#[test]
fn defaults_leave_the_tools_choices() {
    assert!(Ext4Options::default().args().is_empty());
    assert!(XfsOptions::default().args().is_empty());
    assert_eq!(XfsOptions::default().meta(), "reflink=1,bigtime=1,rmapbt=1");
    assert!(BtrfsOptions::default().args().is_empty());
    assert_eq!(
        BtrfsOptions::default().mount_options(),
        "noatime,compress=zstd"
    );
    assert_eq!(
        ZfsOptions::default().args(),
        [
            "-o",
            "ashift=12",
            "-O",
            "compression=zstd",
            "-O",
            "relatime=on"
        ]
    );
    for p in [
        Ext4Options::default().problems(),
        XfsOptions::default().problems(),
        BtrfsOptions::default().problems(),
        ZfsOptions::default().problems(),
    ] {
        assert!(p.is_empty(), "{p:?}");
    }
}

#[test]
fn options_become_arguments() {
    let e = Ext4Options {
        block_size: Some("4096".into()),
        inode_size: Some("256".into()),
        reserved_percent: Some(1),
        journal: true,
        fast_commit: true,
        extra_args: vec!["-E".into(), "lazy_itable_init=0".into()],
    };
    assert_eq!(
        e.args(),
        [
            "-b",
            "4096",
            "-I",
            "256",
            "-m",
            "1",
            "-O",
            "fast_commit",
            "-E",
            "lazy_itable_init=0"
        ]
    );
    let e = Ext4Options {
        journal: false,
        ..Ext4Options::default()
    };
    assert_eq!(e.args(), ["-O", "^has_journal"]);
    let x = XfsOptions {
        block_size: Some("4096".into()),
        reflink: false,
        ..XfsOptions::default()
    };
    assert_eq!(x.args(), ["-b", "size=4096"]);
    assert_eq!(x.meta(), "reflink=0,bigtime=1,rmapbt=1");
    let b = BtrfsOptions {
        checksum: Some("xxhash".into()),
        data_profile: Some("single".into()),
        metadata_profile: Some("dup".into()),
        node_size: Some("32k".into()),
        compression: "none".into(),
        extra_args: Vec::new(),
    };
    assert_eq!(
        b.args(),
        ["--csum", "xxhash", "-d", "single", "-m", "dup", "-n", "32k"]
    );
    assert_eq!(b.mount_options(), "noatime");
    let z = ZfsOptions {
        ashift: "13".into(),
        compression: "lz4".into(),
        recordsize: Some("1M".into()),
        atime: "off".into(),
    };
    assert_eq!(
        z.args(),
        [
            "-o",
            "ashift=13",
            "-O",
            "compression=lz4",
            "-O",
            "atime=off",
            "-O",
            "recordsize=1M"
        ]
    );
}

#[test]
fn bad_options_are_problems_that_name_them() {
    let e = Ext4Options {
        block_size: Some("3000".into()),
        reserved_percent: Some(60),
        journal: false,
        fast_commit: true,
        extra_args: vec!["-Lroot".into(), "/dev/sda".into(), "a b".into()],
        ..Ext4Options::default()
    };
    let p = e.problems();
    for m in [
        "ext4 block size `3000` must be one of 1024, 2048, 4096",
        "reserved blocks must be 0 to 50",
        "fast_commit needs the journal",
        "`-Lroot`: the installer sets the label",
        "`/dev/sda` looks like a device",
        "`a b` can't be empty or contain spaces",
    ] {
        assert!(p.iter().any(|x| x.contains(m)), "{m}: {p:?}");
    }
    let x = XfsOptions {
        extra_args: vec!["-m".into(), "uuid=x".into()],
        ..XfsOptions::default()
    };
    assert!(x.problems()[0].contains("sets the label and UUID"));
    let b = BtrfsOptions {
        compression: "zstd:99".into(),
        extra_args: vec!["--uuid".into()],
        ..BtrfsOptions::default()
    };
    assert_eq!(b.problems().len(), 2);
    let z = ZfsOptions {
        ashift: "7".into(),
        ..ZfsOptions::default()
    };
    assert!(z.problems()[0].contains("ZFS ashift `7`"));
}
