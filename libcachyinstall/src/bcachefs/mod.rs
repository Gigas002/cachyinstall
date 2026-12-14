//! bcachefs format options and the `bcachefs format` command line.

use serde::{Deserialize, Serialize};

use crate::answers::{Member, Secret};

/// Compression algorithms `bcachefs format` accepts (a level may follow: `zstd:3`).
pub const COMPRESSION: &[&str] = &["none", "lz4", "gzip", "zstd"];
/// Checksum algorithms.
pub const CHECKSUM: &[&str] = &["none", "crc32c", "crc64", "xxhash"];
/// Block sizes offered.
pub const BLOCK_SIZE: &[&str] = &["512", "1k", "2k", "4k", "8k", "16k", "32k", "64k"];
/// String hash functions.
pub const STR_HASH: &[&str] = &["crc32c", "crc64", "siphash"];

/// Filesystem-wide options. `None` leaves bcachefs's own default.
///
/// The defaults are the ones the software-and-services guide formats with:
/// 4k blocks, zstd foreground compression and zstd level 15 in the background (data is
/// recompressed harder when it's moved, off the write path), crc64 checksums, siphash
/// for directory entries (keyed, so crafted names can't force hash collisions).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields, default)]
pub struct BcachefsOptions {
    /// Filesystem label (`--fs_label`).
    pub fs_label: String,
    /// `--block_size`.
    pub block_size: Option<String>,
    /// `--compression`.
    pub compression: Option<String>,
    /// `--background_compression`.
    pub background_compression: Option<String>,
    /// `--data_checksum`.
    pub data_checksum: Option<String>,
    /// `--metadata_checksum`.
    pub metadata_checksum: Option<String>,
    /// `--str_hash`.
    pub str_hash: Option<String>,
    /// `--data_replicas`.
    pub data_replicas: Option<u8>,
    /// `--metadata_replicas`.
    pub metadata_replicas: Option<u8>,
    /// `--journal_replicas` (bcachefs 1.40); `None` follows `metadata_replicas`.
    pub journal_replicas: Option<u8>,
    /// `--foreground_target` (a device label or label prefix).
    pub foreground_target: Option<String>,
    /// `--background_target`.
    pub background_target: Option<String>,
    /// `--promote_target`.
    pub promote_target: Option<String>,
    /// `--metadata_target`.
    pub metadata_target: Option<String>,
    /// `--erasure_code`.
    pub erasure_code: bool,
    /// `--discard` on every member (TRIM).
    pub discard: bool,
    /// Whole-filesystem encryption (`--encrypted`); the passphrase is asked at boot.
    pub encrypted: bool,
    /// The passphrase, typed in the TUI. Never serialized.
    #[serde(skip)]
    pub passphrase: Secret,
    /// More `--option=value` arguments, passed as they are.
    pub extra_args: Vec<String>,
}

impl Default for BcachefsOptions {
    fn default() -> Self {
        Self {
            fs_label: "cachyos".into(),
            block_size: Some("4k".into()),
            compression: Some("zstd".into()),
            background_compression: Some("zstd:15".into()),
            data_checksum: Some("crc64".into()),
            metadata_checksum: Some("crc64".into()),
            str_hash: Some("siphash".into()),
            data_replicas: None,
            metadata_replicas: None,
            journal_replicas: None,
            foreground_target: None,
            background_target: None,
            promote_target: None,
            metadata_target: None,
            erasure_code: false,
            discard: true,
            encrypted: false,
            passphrase: Secret::default(),
            extra_args: Vec::new(),
        }
    }
}

impl BcachefsOptions {
    /// Problems with these options for the given members.
    pub fn problems(&self, members: &[&Member]) -> Vec<String> {
        let mut p = Vec::new();
        let check =
            |p: &mut Vec<String>, name: &str, v: &Option<String>, ok: &dyn Fn(&str) -> bool| {
                if let Some(v) = v
                    && !ok(v)
                {
                    p.push(format!("bcachefs {name} `{v}` is not valid"));
                }
            };
        let compression = |v: &str| match v.split_once(':') {
            None => COMPRESSION.contains(&v),
            Some((alg, level)) => {
                COMPRESSION.contains(&alg)
                    && alg != "none"
                    && level.parse::<u8>().is_ok_and(|l| (1..=22).contains(&l))
            }
        };
        check(&mut p, "compression", &self.compression, &compression);
        check(
            &mut p,
            "background_compression",
            &self.background_compression,
            &compression,
        );
        check(&mut p, "data_checksum", &self.data_checksum, &|v| {
            CHECKSUM.contains(&v)
        });
        check(&mut p, "metadata_checksum", &self.metadata_checksum, &|v| {
            CHECKSUM.contains(&v)
        });
        check(&mut p, "block_size", &self.block_size, &|v| {
            BLOCK_SIZE.contains(&v)
        });
        check(&mut p, "str_hash", &self.str_hash, &|v| {
            STR_HASH.contains(&v)
        });
        for t in [
            &self.foreground_target,
            &self.background_target,
            &self.promote_target,
            &self.metadata_target,
        ] {
            check(&mut p, "target", t, &is_label);
        }
        if !self.fs_label.is_empty() && !is_label(&self.fs_label) {
            p.push(format!(
                "bcachefs filesystem label `{}` may only have letters, digits, `.`, `-` and `_`",
                self.fs_label
            ));
        }
        let n = members.len();
        for (name, r) in [
            ("data_replicas", self.data_replicas),
            ("metadata_replicas", self.metadata_replicas),
            ("journal_replicas", self.journal_replicas),
        ] {
            if let Some(r) = r
                && (r == 0 || r > 4 || usize::from(r) > n)
            {
                p.push(format!(
                    "bcachefs {name} = {r} needs that many devices (1-4); there are {n}"
                ));
            }
        }
        if self.erasure_code {
            // bcachefs 1.40: data_replicas - 1 parity blocks (up to 3), and a stripe needs
            // at least two data blocks besides them, each in its own failure domain.
            match self.data_replicas {
                Some(r @ 2..=4) => {
                    let need = usize::from(r) + 1;
                    let domains = failure_domains(members);
                    if n < need {
                        p.push(format!(
                            "bcachefs erasure coding with data_replicas = {r} needs {need} devices; there are {n}"
                        ));
                    } else if domains < need {
                        p.push(format!(
                            "bcachefs erasure coding with data_replicas = {r} needs {need} devices in distinct failure domains; there are {domains}"
                        ));
                    }
                }
                _ => p.push(
                    "bcachefs erasure coding needs data_replicas 2-4 (1-3 parity blocks)".into(),
                ),
            }
        }
        for m in members {
            if let Some(l) = &m.label
                && !is_label(l)
            {
                p.push(format!(
                    "bcachefs device label `{l}` may only have letters, digits, `.`, `-` and `_`"
                ));
            }
            if let Some(d) = &m.failure_domain
                && !is_failure_domain(d)
            {
                p.push(format!(
                    "bcachefs failure domain `{d}` of `{}` must be 1-32 letters, digits, `.`, `-` or `_`",
                    m.device
                ));
            }
            if m.durability.is_some_and(|d| d > 4) {
                p.push(format!("bcachefs durability of `{}` must be 0-4", m.device));
            }
        }
        // Targets must name a label (or label prefix) some member has.
        let labels: Vec<&str> = members.iter().filter_map(|m| m.label.as_deref()).collect();
        for (name, t) in [
            ("foreground_target", &self.foreground_target),
            ("background_target", &self.background_target),
            ("promote_target", &self.promote_target),
            ("metadata_target", &self.metadata_target),
        ] {
            if let Some(t) = t
                && is_label(t)
                && !labels
                    .iter()
                    .any(|l| *l == t || l.starts_with(&format!("{t}.")))
            {
                p.push(format!("bcachefs {name} `{t}` matches no device label"));
            }
        }
        for a in &self.extra_args {
            if !a.starts_with("--") || a.contains(char::is_whitespace) {
                p.push(format!(
                    "extra bcachefs argument `{a}` must look like `--name=value`"
                ));
            }
            if a.starts_with("--passphrase") || a == "--no_passphrase" || a == "--encrypted" {
                p.push(format!(
                    "set encryption with the encryption option, not `{a}`"
                ));
            }
        }
        if self.encrypted && self.passphrase.is_empty() {
            p.push("bcachefs encryption needs a passphrase".into());
        }
        p
    }

    /// `bcachefs format` arguments for `devices` (member options in the same order), with
    /// filesystem UUID `uuid`. `passphrase_file` is used when encrypted.
    pub fn format_args(
        &self,
        devices: &[(&str, &Member)],
        uuid: &str,
        passphrase_file: &str,
    ) -> Vec<String> {
        let mut a = vec![
            "bcachefs".to_owned(),
            "format".to_owned(),
            "--force".to_owned(),
            format!("--uuid={uuid}"),
        ];
        if !self.fs_label.is_empty() {
            a.push(format!("--fs_label={}", self.fs_label));
        }
        let mut opt = |name: &str, v: &Option<String>| {
            if let Some(v) = v {
                a.push(format!("--{name}={v}"));
            }
        };
        opt("block_size", &self.block_size);
        opt("compression", &self.compression);
        opt("background_compression", &self.background_compression);
        opt("data_checksum", &self.data_checksum);
        opt("metadata_checksum", &self.metadata_checksum);
        opt("str_hash", &self.str_hash);
        opt("foreground_target", &self.foreground_target);
        opt("background_target", &self.background_target);
        opt("promote_target", &self.promote_target);
        opt("metadata_target", &self.metadata_target);
        for (name, r) in [
            ("data_replicas", self.data_replicas),
            ("metadata_replicas", self.metadata_replicas),
            ("journal_replicas", self.journal_replicas),
        ] {
            if let Some(r) = r {
                a.push(format!("--{name}={r}"));
            }
        }
        if self.erasure_code {
            a.push("--erasure_code".into());
        }
        if self.encrypted {
            a.push("--encrypted".into());
            a.push(format!("--passphrase_file={passphrase_file}"));
        }
        a.extend(self.extra_args.iter().cloned());
        // Device options come right before their device.
        for (path, m) in devices {
            if let Some(l) = &m.label {
                a.push(format!("--label={l}"));
            }
            if let Some(d) = m.durability {
                a.push(format!("--durability={d}"));
            }
            if let Some(d) = &m.failure_domain {
                a.push(format!("--failure_domain={d}"));
            }
            if self.discard {
                a.push("--discard".into());
            }
            a.push((*path).to_owned());
        }
        a
    }
}

/// bcachefs failure domains: like a label part, at most 32 bytes (the superblock field).
pub fn is_failure_domain(s: &str) -> bool {
    s.len() <= 32
        && !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

/// How many failure domains `members` span: one per named domain, and one per device
/// without a domain (bcachefs counts each of those on its own).
fn failure_domains(members: &[&Member]) -> usize {
    let mut named: Vec<&str> = members
        .iter()
        .filter_map(|m| m.failure_domain.as_deref())
        .collect();
    let unnamed = members.len() - named.len();
    named.sort_unstable();
    named.dedup();
    unnamed + named.len()
}

/// bcachefs labels: letters, digits, `.`, `-`, `_` (dots nest: `ssd.fast`).
pub fn is_label(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with(['.', '-'])
        && !s.ends_with('.')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

#[cfg(test)]
mod tests;
