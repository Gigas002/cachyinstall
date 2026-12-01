use super::*;

const LSBLK_LIVE: &str = r#"{
 "blockdevices": [
  {"path":"/dev/loop0","type":"loop","size":2000000000,"model":null,"rota":false,"rm":false,"tran":null,"fstype":"squashfs","label":null,"mountpoints":["/run/archiso/airootfs"]},
  {"path":"/dev/zram0","type":"disk","size":8000000000,"model":null,"rota":false,"rm":false,"tran":null,"fstype":"swap","label":"zram0","mountpoints":["[SWAP]"]},
  {"path":"/dev/sr0","type":"rom","size":3000000000,"model":"QEMU DVD-ROM","rota":true,"rm":true,"tran":"ata","fstype":"iso9660","label":"COS_202611","mountpoints":["/run/archiso/bootmnt"]},
  {"path":"/dev/sda","type":"disk","size":32000000000,"model":"USB Stick  ","rota":false,"rm":true,"tran":"usb","fstype":"iso9660","label":"COS","mountpoints":[null],
   "children":[{"path":"/dev/sda1","type":"part","size":3000000000,"model":null,"rota":false,"rm":true,"tran":"usb","fstype":"iso9660","label":"COS","mountpoints":[null]}]},
  {"path":"/dev/nvme0n1","type":"disk","size":1000204886016,"model":"WDS100T1X0E\u001b[31m","rota":false,"rm":false,"tran":"nvme","fstype":null,"label":null,"mountpoints":[],
   "children":[
    {"path":"/dev/nvme0n1p1","type":"part","size":2147483648,"model":null,"rota":false,"rm":false,"tran":"nvme","fstype":"vfat","label":null,"mountpoints":[]},
    {"path":"/dev/nvme0n1p2","type":"part","size":998055608320,"model":null,"rota":false,"rm":false,"tran":"nvme","fstype":"bcachefs","label":"root","mountpoints":[]}
   ]},
  {"path":"/dev/vdb","type":"disk","size":0,"model":null,"rota":true,"rm":false,"tran":null,"fstype":null,"label":null,"mountpoints":[]}
 ]
}"#;

#[test]
fn lsblk_keeps_real_disks_and_marks_live_media() {
    let disks = parse_lsblk(LSBLK_LIVE).unwrap();
    let paths: Vec<&str> = disks.iter().map(|d| d.path.as_str()).collect();
    assert_eq!(paths, ["/dev/sda", "/dev/nvme0n1"]);
    assert!(disks[0].in_use, "the iso9660 stick is in use");
    assert!(disks[0].removable);
    let nvme = &disks[1];
    assert!(!nvme.in_use);
    assert_eq!(nvme.transport, "nvme");
    assert_eq!(nvme.partitions.len(), 2);
    assert_eq!(nvme.partitions[1].fstype.as_deref(), Some("bcachefs"));
    assert!(
        !nvme.model.contains('\u{1b}'),
        "escape sequences are cleaned"
    );
}

#[test]
fn lsblk_garbage_is_an_error() {
    let e = parse_lsblk("not json").unwrap_err().to_string();
    assert!(e.starts_with("cannot understand lsblk output"), "{e}");
}

#[test]
fn mounted_partition_marks_its_disk() {
    let json = r#"{"blockdevices":[{"path":"/dev/sda","type":"disk","size":10,"mountpoints":[],
      "children":[{"path":"/dev/sda1","type":"part","size":10,"mountpoints":["/mnt"]}]}]}"#;
    let d = parse_lsblk(json).unwrap();
    assert!(d[0].in_use);
    assert!(d[0].partitions[0].mounted);
}

const LD_V3: &str = "Subdirectories of glibc-hwcaps directories, in priority order:\n  x86-64-v4\n  x86-64-v3 (supported, searched)\n  x86-64-v2 (supported, searched)\n";
const LD_V4: &str = "  x86-64-v4 (supported, searched)\n  x86-64-v3 (supported, searched)\n";

fn cpuinfo(vendor: &str, family: u32, model: u32, flags: &str) -> String {
    format!(
        "processor\t: 0\nvendor_id\t: {vendor}\ncpu family\t: {family}\nmodel\t\t: {model}\nflags\t\t: fpu sse {flags}\n"
    )
}

#[test]
fn isa_levels() {
    let intel = cpuinfo("GenuineIntel", 6, 151, "avx2");
    assert_eq!(parse_cpu_vendor(&intel), CpuVendor::Intel);
    assert_eq!(parse_isa_level(&intel, LD_V3), IsaLevel::V3);
    assert_eq!(parse_isa_level(&intel, LD_V4), IsaLevel::V4);
    assert_eq!(parse_isa_level(&intel, ""), IsaLevel::Generic);
    // Zen 4 (family 0x19, model 0x61) with AVX-512.
    let zen4 = cpuinfo("AuthenticAMD", 25, 97, "avx512f avx2");
    assert_eq!(parse_cpu_vendor(&zen4), CpuVendor::Amd);
    assert_eq!(parse_isa_level(&zen4, LD_V4), IsaLevel::Znver4);
    // Zen 3 (model 0x21) is not Zen 4 even when the family matches.
    let zen3 = cpuinfo("AuthenticAMD", 25, 33, "avx2");
    assert_eq!(parse_isa_level(&zen3, LD_V3), IsaLevel::V3);
    // Zen 5 is family 0x1a.
    let zen5 = cpuinfo("AuthenticAMD", 26, 68, "avx512f");
    assert_eq!(parse_isa_level(&zen5, LD_V4), IsaLevel::Znver4);
    // Zen 4 family without AVX-512 (disabled) falls back to ld.so.
    let no512 = cpuinfo("AuthenticAMD", 25, 97, "avx2");
    assert_eq!(parse_isa_level(&no512, LD_V3), IsaLevel::V3);
}

#[test]
fn locales_keep_utf8_only() {
    let t = "en_US.UTF-8 UTF-8\nen_US ISO-8859-1\nde_DE.UTF-8 UTF-8\nde_DE@euro ISO-8859-15\n\n";
    assert_eq!(parse_supported_locales(t), ["de_DE.UTF-8", "en_US.UTF-8"]);
}

#[test]
fn lines_skip_blank_and_control() {
    assert_eq!(parse_lines("us\n\n de \nbad\u{1b}x\n"), ["us", "de"]);
}

#[test]
fn demo_machine_is_consistent() {
    let hw = Hardware::demo();
    assert!(hw.uefi);
    assert!(hw.disk("/dev/sdc").unwrap().in_use);
    let (d, p) = hw.partition("/dev/nvme0n1p1").unwrap();
    assert_eq!(d.path, "/dev/nvme0n1");
    assert_eq!(p.fstype.as_deref(), Some("vfat"));
    assert!(hw.partition("/dev/nope").is_none());
}

#[test]
fn drm_connectors_laptop_panel_first() {
    let e = |n: &str, s: &str, m: &str| (n.to_owned(), s.to_owned(), m.to_owned());
    let v = parse_drm(&[
        e("card1-HDMI-A-1", "connected\n", "2560x1440\n1920x1080\n"),
        e("card1-DP-3", "disconnected\n", ""),
        e("card2-eDP-1", "connected\n", "1920x1080\n"),
        e("card0-Virtual-1", "connected\n", ""),
        e("renderD128", "connected", ""),
        e("version", "", ""),
    ]);
    let names: Vec<(&str, &str)> = v
        .iter()
        .map(|m| (m.name.as_str(), m.mode.as_str()))
        .collect();
    assert_eq!(
        names,
        [
            ("eDP-1", "1920x1080"),
            ("HDMI-A-1", "2560x1440"),
            ("Virtual-1", "")
        ]
    );
}
