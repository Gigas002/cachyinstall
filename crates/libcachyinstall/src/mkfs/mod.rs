//! Format options of the root filesystems besides bcachefs (which has its own module):
//! ext4, XFS and btrfs `mkfs` options, btrfs mount options and ZFS pool properties.
//! `None` (or the default) leaves the tool's own choice; `extra_args` pass anything else.

use serde::{Deserialize, Serialize};

use crate::answers::Filesystem;

/// ext4 block sizes.
pub const EXT4_BLOCK_SIZE: &[&str] = &["1024", "2048", "4096"];
/// ext4 inode sizes.
pub const EXT4_INODE_SIZE: &[&str] = &["128", "256", "512", "1024"];
/// XFS block sizes.
pub const XFS_BLOCK_SIZE: &[&str] = &["1024", "2048", "4096"];
/// btrfs checksums (`--csum`).
pub const BTRFS_CSUM: &[&str] = &["crc32c", "xxhash", "sha256", "blake2"];
/// btrfs single-device profiles (`-d` / `-m`).
pub const BTRFS_PROFILE: &[&str] = &["single", "dup"];
/// btrfs node sizes (`-n`).
pub const BTRFS_NODE_SIZE: &[&str] = &["16k", "32k", "64k"];
/// btrfs `compress=` mount options; `none` mounts without compression.
pub const BTRFS_COMPRESS: &[&str] = &[
    "none", "zstd", "zstd:1", "zstd:3", "zstd:6", "zstd:9", "zstd:15", "lzo", "zlib",
];
/// ZFS `ashift`: 2^n byte sectors.
pub const ZFS_ASHIFT: &[&str] = &["9", "12", "13", "14"];
/// ZFS `compression`.
pub const ZFS_COMPRESSION: &[&str] = &[
    "off", "lz4", "zstd", "zstd-1", "zstd-3", "zstd-9", "zstd-19", "gzip",
];
/// ZFS `recordsize`.
pub const ZFS_RECORDSIZE: &[&str] = &["16K", "64K", "128K", "1M"];
/// ZFS access time updates: `relatime` (on, relaxed), `on` (every read), `off`.
pub const ZFS_ATIME: &[&str] = &["relatime", "on", "off"];

/// `mkfs.ext4` options.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields, default)]
pub struct Ext4Options {
    /// `-b`, from [`EXT4_BLOCK_SIZE`].
    pub block_size: Option<String>,
    /// `-I`, from [`EXT4_INODE_SIZE`].
    pub inode_size: Option<String>,
    /// `-m`: percent of blocks reserved for root (0-50).
    pub reserved_percent: Option<u8>,
    /// The journal; off is `-O ^has_journal` (faster, no crash safety).
    pub journal: bool,
    /// `-O fast_commit`: lighter journal commits for fsync-heavy work.
    pub fast_commit: bool,
    /// More arguments, before the device.
    pub extra_args: Vec<String>,
}

impl Default for Ext4Options {
    fn default() -> Self {
        Self {
            block_size: None,
            inode_size: None,
            reserved_percent: None,
            journal: true,
            fast_commit: false,
            extra_args: Vec::new(),
        }
    }
}

impl Ext4Options {
    /// Arguments before the device (after label and UUID).
    pub fn args(&self) -> Vec<String> {
        let mut v = Vec::new();
        push_opt(&mut v, "-b", self.block_size.as_ref());
        push_opt(&mut v, "-I", self.inode_size.as_ref());
        if let Some(m) = self.reserved_percent {
            v.extend(["-m".into(), m.to_string()]);
        }
        let mut features = Vec::new();
        if !self.journal {
            features.push("^has_journal");
        }
        if self.fast_commit {
            features.push("fast_commit");
        }
        if !features.is_empty() {
            v.extend(["-O".into(), features.join(",")]);
        }
        v.extend(self.extra_args.iter().cloned());
        v
    }

    /// What's wrong with these options.
    pub fn problems(&self) -> Vec<String> {
        let mut p = Vec::new();
        check(
            &mut p,
            "ext4 block size",
            self.block_size.as_ref(),
            EXT4_BLOCK_SIZE,
        );
        check(
            &mut p,
            "ext4 inode size",
            self.inode_size.as_ref(),
            EXT4_INODE_SIZE,
        );
        if self.reserved_percent.is_some_and(|m| m > 50) {
            p.push("ext4 reserved blocks must be 0 to 50 percent".into());
        }
        if self.fast_commit && !self.journal {
            p.push("ext4 fast_commit needs the journal".into());
        }
        extra_problems(Filesystem::Ext4, &self.extra_args, &mut p);
        p
    }
}

/// `mkfs.xfs` options. The metadata features are on in current xfsprogs; they are passed
/// explicitly so the result doesn't depend on its version.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields, default)]
pub struct XfsOptions {
    /// `-b size=`, from [`XFS_BLOCK_SIZE`].
    pub block_size: Option<String>,
    /// `-m reflink=`: shared extents (`cp --reflink`).
    pub reflink: bool,
    /// `-m bigtime=`: timestamps past 2038.
    pub bigtime: bool,
    /// `-m rmapbt=`: the reverse mapping btree, for online repair (`xfs_scrub`).
    pub rmapbt: bool,
    /// More arguments, before the device.
    pub extra_args: Vec<String>,
}

impl Default for XfsOptions {
    fn default() -> Self {
        Self {
            block_size: None,
            reflink: true,
            bigtime: true,
            rmapbt: true,
            extra_args: Vec::new(),
        }
    }
}

impl XfsOptions {
    /// The `-m` suboptions besides the UUID: `reflink=1,bigtime=1,rmapbt=1`.
    pub fn meta(&self) -> String {
        let b = |on: bool| u8::from(on);
        format!(
            "reflink={},bigtime={},rmapbt={}",
            b(self.reflink),
            b(self.bigtime),
            b(self.rmapbt)
        )
    }

    /// Arguments before the device, besides `-m` (see [`XfsOptions::meta`]).
    pub fn args(&self) -> Vec<String> {
        let mut v = Vec::new();
        if let Some(b) = &self.block_size {
            v.extend(["-b".into(), format!("size={b}")]);
        }
        v.extend(self.extra_args.iter().cloned());
        v
    }

    /// What's wrong with these options.
    pub fn problems(&self) -> Vec<String> {
        let mut p = Vec::new();
        check(
            &mut p,
            "XFS block size",
            self.block_size.as_ref(),
            XFS_BLOCK_SIZE,
        );
        extra_problems(Filesystem::Xfs, &self.extra_args, &mut p);
        p
    }
}

/// `mkfs.btrfs` options and the compression the subvolumes are mounted with.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields, default)]
pub struct BtrfsOptions {
    /// `--csum`, from [`BTRFS_CSUM`].
    pub checksum: Option<String>,
    /// `-d`, from [`BTRFS_PROFILE`].
    pub data_profile: Option<String>,
    /// `-m`, from [`BTRFS_PROFILE`].
    pub metadata_profile: Option<String>,
    /// `-n`, from [`BTRFS_NODE_SIZE`].
    pub node_size: Option<String>,
    /// `compress=` mount option, from [`BTRFS_COMPRESS`] (`none`: no compression).
    pub compression: String,
    /// More arguments, before the device.
    pub extra_args: Vec<String>,
}

impl Default for BtrfsOptions {
    fn default() -> Self {
        Self {
            checksum: None,
            data_profile: None,
            metadata_profile: None,
            node_size: None,
            compression: "zstd".into(),
            extra_args: Vec::new(),
        }
    }
}

impl BtrfsOptions {
    /// Arguments before the device (after label and UUID).
    pub fn args(&self) -> Vec<String> {
        let mut v = Vec::new();
        push_opt(&mut v, "--csum", self.checksum.as_ref());
        push_opt(&mut v, "-d", self.data_profile.as_ref());
        push_opt(&mut v, "-m", self.metadata_profile.as_ref());
        push_opt(&mut v, "-n", self.node_size.as_ref());
        v.extend(self.extra_args.iter().cloned());
        v
    }

    /// Mount options of every subvolume: `noatime` and the compression.
    pub fn mount_options(&self) -> String {
        if self.compression == "none" {
            "noatime".into()
        } else {
            format!("noatime,compress={}", self.compression)
        }
    }

    /// What's wrong with these options.
    pub fn problems(&self) -> Vec<String> {
        let mut p = Vec::new();
        check(&mut p, "btrfs checksum", self.checksum.as_ref(), BTRFS_CSUM);
        check(
            &mut p,
            "btrfs data profile",
            self.data_profile.as_ref(),
            BTRFS_PROFILE,
        );
        check(
            &mut p,
            "btrfs metadata profile",
            self.metadata_profile.as_ref(),
            BTRFS_PROFILE,
        );
        check(
            &mut p,
            "btrfs node size",
            self.node_size.as_ref(),
            BTRFS_NODE_SIZE,
        );
        check(
            &mut p,
            "btrfs compression",
            Some(&self.compression),
            BTRFS_COMPRESS,
        );
        extra_problems(Filesystem::Btrfs, &self.extra_args, &mut p);
        p
    }
}

/// ZFS pool properties (CachyOS's layout otherwise: pool `zpcachyos`, its datasets).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields, default)]
pub struct ZfsOptions {
    /// `ashift`, from [`ZFS_ASHIFT`]: 12 for 4K-sector disks (most).
    pub ashift: String,
    /// `compression`, from [`ZFS_COMPRESSION`].
    pub compression: String,
    /// `recordsize`, from [`ZFS_RECORDSIZE`]; `None`: ZFS's 128K.
    pub recordsize: Option<String>,
    /// Access times, from [`ZFS_ATIME`].
    pub atime: String,
}

impl Default for ZfsOptions {
    fn default() -> Self {
        Self {
            ashift: "12".into(),
            compression: "zstd".into(),
            recordsize: None,
            atime: "relatime".into(),
        }
    }
}

impl ZfsOptions {
    /// `zpool create` arguments for these properties: `-o ashift=..` and `-O ...`.
    pub fn args(&self) -> Vec<String> {
        let mut v = vec!["-o".into(), format!("ashift={}", self.ashift)];
        let mut fs = vec![format!("compression={}", self.compression)];
        match self.atime.as_str() {
            "relatime" => fs.push("relatime=on".into()),
            a => fs.push(format!("atime={a}")),
        }
        if let Some(r) = &self.recordsize {
            fs.push(format!("recordsize={r}"));
        }
        for o in fs {
            v.extend(["-O".into(), o]);
        }
        v
    }

    /// What's wrong with these options.
    pub fn problems(&self) -> Vec<String> {
        let mut p = Vec::new();
        check(&mut p, "ZFS ashift", Some(&self.ashift), ZFS_ASHIFT);
        check(
            &mut p,
            "ZFS compression",
            Some(&self.compression),
            ZFS_COMPRESSION,
        );
        check(
            &mut p,
            "ZFS recordsize",
            self.recordsize.as_ref(),
            ZFS_RECORDSIZE,
        );
        check(&mut p, "ZFS atime", Some(&self.atime), ZFS_ATIME);
        p
    }
}

fn push_opt(v: &mut Vec<String>, flag: &str, value: Option<&String>) {
    if let Some(x) = value {
        v.extend([flag.to_owned(), x.clone()]);
    }
}

fn check(p: &mut Vec<String>, what: &str, value: Option<&String>, ok: &[&str]) {
    if let Some(v) = value
        && !ok.contains(&v.as_str())
    {
        p.push(format!(
            "{what} `{}` must be one of {}",
            v.escape_debug(),
            ok.join(", ")
        ));
    }
}

/// Problems with extra `mkfs` arguments: no empty or spaced ones, no device, no label or
/// UUID (the installer sets them).
fn extra_problems(fs: Filesystem, args: &[String], p: &mut Vec<String>) {
    let tool = format!("mkfs.{}", fs.name());
    for a in args {
        if a.is_empty() || a.chars().any(|c| c.is_whitespace() || c.is_control()) {
            p.push(format!(
                "extra {tool} argument `{}` can't be empty or contain spaces",
                a.escape_debug()
            ));
        } else if a.starts_with("/dev/") {
            // mkfs takes the first non-option argument as the device to format.
            p.push(format!("extra {tool} argument `{a}` looks like a device"));
        } else if a.starts_with("-L")
            || a.starts_with("--label")
            || (matches!(fs, Filesystem::Ext4 | Filesystem::Btrfs) && a.starts_with("-U"))
            || (fs == Filesystem::Btrfs && a.starts_with("--uuid"))
            || (fs == Filesystem::Xfs && a.contains("uuid="))
        {
            p.push(format!(
                "extra {tool} argument `{a}`: the installer sets the label and UUID itself"
            ));
        }
    }
}

#[cfg(test)]
mod tests;
