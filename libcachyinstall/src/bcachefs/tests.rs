use super::*;

fn member(dev: &str, label: Option<&str>) -> Member {
    Member {
        device: dev.into(),
        label: label.map(Into::into),
        ..Member::default()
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
    has("erasure coding with data_replicas = 2 needs 3 devices");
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

#[test]
fn journal_replicas_and_failure_domains_reach_the_arguments() {
    let o = BcachefsOptions {
        journal_replicas: Some(2),
        discard: false,
        ..BcachefsOptions::default()
    };
    let a_dev = Member {
        failure_domain: Some("shelf1".into()),
        ..member("/dev/sda", Some("hdd.a"))
    };
    let b_dev = Member {
        failure_domain: Some("shelf2".into()),
        ..member("/dev/sdb", Some("hdd.b"))
    };
    let a = o.format_args(&[("/dev/sda", &a_dev), ("/dev/sdb", &b_dev)], "u", "/run/k");
    assert!(a.contains(&"--journal_replicas=2".to_owned()), "{a:?}");
    let tail: Vec<&str> = a
        .iter()
        .map(String::as_str)
        .skip_while(|s| !s.starts_with("--label"))
        .collect();
    assert_eq!(
        tail,
        [
            "--label=hdd.a",
            "--failure_domain=shelf1",
            "/dev/sda",
            "--label=hdd.b",
            "--failure_domain=shelf2",
            "/dev/sdb",
        ]
    );
    assert!(o.problems(&[&a_dev, &b_dev]).is_empty());
    // Unset, it's left to bcachefs: the 1.39 tools don't know the option.
    let plain = BcachefsOptions::default().format_args(&[("/dev/sda", &a_dev)], "u", "/run/k");
    assert!(!plain.iter().any(|s| s.starts_with("--journal_replicas")));
}

#[test]
fn journal_replicas_need_that_many_devices() {
    let o = |r| BcachefsOptions {
        journal_replicas: Some(r),
        ..BcachefsOptions::default()
    };
    let (x, y) = (member("/dev/x", None), member("/dev/y", None));
    assert!(o(2).problems(&[&x, &y]).is_empty());
    for (r, devs) in [(0, 2), (3, 2), (5, 5)] {
        let ms: Vec<Member> = (0..devs)
            .map(|i| member(&format!("/dev/d{i}"), None))
            .collect();
        let refs: Vec<&Member> = ms.iter().collect();
        let p = o(r).problems(&refs);
        assert!(
            p.iter()
                .any(|s| s.contains(&format!("journal_replicas = {r}"))),
            "{r} on {devs}: {p:?}"
        );
    }
}

#[test]
fn erasure_coding_follows_bcachefs_1_40() {
    let devs = |n: usize, domains: &[&str]| -> Vec<Member> {
        (0..n)
            .map(|i| Member {
                failure_domain: domains.get(i).map(|d| (*d).to_owned()),
                ..member(&format!("/dev/d{i}"), None)
            })
            .collect()
    };
    let check = |replicas: Option<u8>, ms: &[Member]| {
        let o = BcachefsOptions {
            erasure_code: true,
            data_replicas: replicas,
            ..BcachefsOptions::default()
        };
        o.problems(&ms.iter().collect::<Vec<_>>())
    };
    // Three parity blocks: data_replicas = 4 on five devices.
    assert!(check(Some(4), &devs(5, &[])).is_empty());
    assert!(check(Some(2), &devs(3, &[])).is_empty());
    // A stripe needs parity + 2 devices: data_replicas + 1.
    let p = check(Some(4), &devs(4, &[]));
    assert!(
        p.iter()
            .any(|s| s.contains("data_replicas = 4 needs 5 devices")),
        "{p:?}"
    );
    // Without a second replica there's no parity: erasure coding would do nothing.
    let p = check(None, &devs(3, &[]));
    assert!(
        p.iter().any(|s| s.contains("needs data_replicas 2-4")),
        "{p:?}"
    );
    // Devices in one failure domain count once; devices without one count each.
    let p = check(Some(2), &devs(3, &["a", "a"]));
    assert!(
        p.iter()
            .any(|s| s.contains("needs 3 devices in distinct failure domains; there are 2")),
        "{p:?}"
    );
    assert!(check(Some(2), &devs(3, &["a", "b"])).is_empty());
}

#[test]
fn failure_domains_are_short_names() {
    let o = BcachefsOptions::default();
    for bad in ["", "a b", "rack/1", &"x".repeat(33)] {
        let m = Member {
            failure_domain: Some(bad.to_owned()),
            ..member("/dev/x", None)
        };
        let p = o.problems(&[&m]);
        assert!(
            p.iter().any(|s| s.contains("failure domain")),
            "{bad:?}: {p:?}"
        );
    }
    let m = Member {
        failure_domain: Some("rack-1.shelf_2".into()),
        ..member("/dev/x", None)
    };
    assert!(o.problems(&[&m]).is_empty());
}
