use super::*;

fn member(dev: &str, label: Option<&str>) -> Member {
    Member {
        device: dev.into(),
        label: label.map(Into::into),
        durability: None,
    }
}

#[test]
fn defaults_are_the_guide_s_options() {
    let m = member("/dev/vda2", None);
    let a = BcachefsOptions::default().format_args(&[("/dev/vda2", &m)], "u", "/run/k");
    assert_eq!(
        a,
        [
            "bcachefs",
            "format",
            "--force",
            "--uuid=u",
            "--fs_label=cachyos",
            "--block_size=4k",
            "--compression=zstd",
            "--background_compression=zstd:15",
            "--data_checksum=crc64",
            "--metadata_checksum=crc64",
            "--str_hash=siphash",
            "--discard",
            "/dev/vda2",
        ]
    );
}

#[test]
fn device_options_precede_their_device() {
    let o = BcachefsOptions {
        foreground_target: Some("ssd".into()),
        background_target: Some("hdd".into()),
        promote_target: Some("ssd".into()),
        data_replicas: Some(2),
        discard: false,
        encrypted: true,
        passphrase: Secret::new("x"),
        extra_args: vec!["--casefold".into()],
        ..BcachefsOptions::default()
    };
    let ssd = Member {
        durability: Some(1),
        ..member("/dev/nvme0n1p2", Some("ssd.fast"))
    };
    let hdd = member("/dev/sda1", Some("hdd"));
    let a = o.format_args(
        &[("/dev/nvme0n1p2", &ssd), ("/dev/sda1", &hdd)],
        "u",
        "/run/k",
    );
    let tail: Vec<&str> = a
        .iter()
        .map(String::as_str)
        .skip_while(|s| *s != "--encrypted")
        .collect();
    assert_eq!(
        tail,
        [
            "--encrypted",
            "--passphrase_file=/run/k",
            "--casefold",
            "--label=ssd.fast",
            "--durability=1",
            "/dev/nvme0n1p2",
            "--label=hdd",
            "/dev/sda1",
        ]
    );
    assert!(a.contains(&"--data_replicas=2".to_owned()));
    assert!(
        o.problems(&[&ssd, &hdd]).is_empty(),
        "{:?}",
        o.problems(&[&ssd, &hdd])
    );
}

#[test]
fn passphrase_never_reaches_the_arguments() {
    let o = BcachefsOptions {
        encrypted: true,
        passphrase: Secret::new("hunter2"),
        ..BcachefsOptions::default()
    };
    let m = member("/dev/vda2", None);
    let a = o.format_args(&[("/dev/vda2", &m)], "u", "/run/k");
    assert!(!a.iter().any(|s| s.contains("hunter2")));
    assert!(!format!("{o:?}").contains("hunter2"));
}

#[test]
fn problems_are_reported() {
    let o = BcachefsOptions {
        compression: Some("brotli".into()),
        background_compression: Some("zstd:30".into()),
        data_checksum: Some("md5".into()),
        block_size: Some("3k".into()),
        data_replicas: Some(2),
        erasure_code: true,
        foreground_target: Some("nvme".into()),
        encrypted: true,
        extra_args: vec!["-x".into(), "--encrypted".into()],
        ..BcachefsOptions::default()
    };
    let m = Member {
        durability: Some(9),
        ..member("/dev/vda2", Some(".bad"))
    };
    let p = o.problems(&[&m]);
    let has = |s: &str| assert!(p.iter().any(|x| x.contains(s)), "missing `{s}` in {p:#?}");
    has("compression `brotli`");
    has("background_compression `zstd:30`");
    has("data_checksum `md5`");
    has("block_size `3k`");
    has("data_replicas = 2 needs that many devices");
    has("erasure coding needs at least 3 devices");
    has("foreground_target `nvme` matches no device label");
    has("needs a passphrase");
    has("`-x` must look like");
    has("not `--encrypted`");
    has("device label `.bad`");
    has("durability of `/dev/vda2`");
}

#[test]
fn compression_levels() {
    let ok = |c: &str| {
        BcachefsOptions {
            compression: Some(c.into()),
            ..BcachefsOptions::default()
        }
        .problems(&[&member("/dev/x", None)])
        .is_empty()
    };
    assert!(ok("zstd:3"));
    assert!(ok("lz4"));
    assert!(ok("none"));
    assert!(!ok("none:3"));
    assert!(!ok("zstd:"));
    assert!(!ok("zstd:0"));
}

#[test]
fn target_matches_label_prefix() {
    let o = BcachefsOptions {
        foreground_target: Some("ssd".into()),
        ..BcachefsOptions::default()
    };
    assert!(
        o.problems(&[&member("/dev/x", Some("ssd.fast"))])
            .is_empty()
    );
    assert!(!o.problems(&[&member("/dev/x", Some("ssdx"))]).is_empty());
}

#[test]
fn labels() {
    for ok in ["ssd", "ssd.fast", "hdd_1", "a-b"] {
        assert!(is_label(ok), "{ok}");
    }
    for bad in ["", ".x", "x.", "-x", "a b", "a/b"] {
        assert!(!is_label(bad), "{bad}");
    }
}
