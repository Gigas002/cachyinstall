# cachyinstall

A terminal (TUI) installer for CachyOS: everything CachyOS's own installer sets
up on an online install, with bcachefs as a first-class root filesystem and a
per-package catalog picker.

- **CachyOS underneath.** The same sequence as CachyOS's Calamares online install: keyrings,
  `cachyos-rate-mirrors`, the repositories for your CPU (x86-64-v3, v4 or Zen 4), the base
  package list, `cachyos-settings` and hooks, `chwd --autoconfigure` for drivers (or
  drivers picked by hand),
  mkinitcpio, services.
- **bcachefs, configured at install time**: label, block size, compression and background
  compression, checksums, string hash, data/metadata/journal replicas, erasure coding (up
  to 3 parity blocks, bcachefs 1.40), discard, encryption,
  extra `bcachefs format` arguments; several disks in one filesystem with per-device
  labels, durability and failure domains, and foreground/background/promote/metadata targets. btrfs (CachyOS's
  subvolumes, zstd compressed), ZFS (CachyOS's `zpcachyos` pool and datasets), ext4 and
  XFS are offered too, each with its own format menu: ext4 block and inode size, reserved
  blocks, journal, fast commit; XFS block size, reflink, big timestamps, reverse mapping;
  btrfs compression, checksum, data and metadata profiles, node size; ZFS ashift,
  compression, record size, access times; plus extra `mkfs` arguments.
- **Swap**: zswap in front of a swap file (the default) or a swap partition (the default
  on bcachefs and ZFS, which hold no swap files), with its compressor, pool size,
  shrinker and accept threshold editable; zram (CachyOS's default, size and compression
  editable); a plain swap partition; or none.
- **Bootloaders**: systemd-boot (default), Limine or GRUB. UEFI only.
- **Kernels**: any number of the packaged CachyOS kernels, with prebuilt nvidia-open or
  ZFS module packages for each, and linux-cachyos-bcachefs (bcachefs built in) built
  from its PKGBUILD.
- **64-bit and Wayland only by default**: the `[multilib]` repository is off (picking a
  package that needs it asks to turn it on), and the X.Org drivers chwd installs are
  taken out again, X server included; Xwayland comes with the compositors that need it.
- **Only pacman by default.** A category picker adds the rest, one item at a time: the
  AUR helper (paru, yay, aura), shells, networking, firewall, bluetooth, audio, printing,
  a category per desktop (Hyprland, Sway, niri, Plasma, COSMIC, GNOME), login screens,
  and one category per kind of program (editors, terminals, bars, launchers, browsers,
  gaming...), with the author's own tools, PKGBUILDs from
  [gigas-aur](https://github.com/Gigas002/gigas-aur) (registered in `paru` by default) and
  configs from [software-and-services](https://github.com/Gigas002/software-and-services)
  among them, each config right under its program.
- **`--demo`** runs every screen on a fake machine and walks the install without running
  anything.

It is the installer of the minimal ISO built by
[cachyos-bcachefs-iso](https://github.com/Gigas002/cachyos-bcachefs-iso), where it starts on
tty1. It needs a network connection (the welcome page opens `nmtui`).

## Usage

```text
sudo cachyinstall                         interactive install
cachyinstall --demo                       look around: fake disks, nothing runs
sudo cachyinstall --dry-run               real machine, print the plan instead of running it
sudo cachyinstall --answers a.toml        start the TUI from saved answers (F2 saves them)
sudo cachyinstall --answers a.toml --yes  install without the TUI
cachyinstall plan --answers a.toml        print the install as a bash script
cachyinstall catalog show                 print the package catalog (TOML)
cachyinstall catalog check                check every repository package of the catalog exists
```

Other options: `--catalog FILE` (your own catalog, see [docs/CATALOG.md](docs/CATALOG.md)),
`--target DIR` (mount point, default `/mnt`), `--log FILE` (default
`/var/log/cachyinstall.log`, copied into the new system), `--config FILE` / `--no-config`,
`-v`. The config file `~/.config/cachyinstall/config.toml` takes the same settings
([examples/config.toml](examples/config.toml)).

In the TUI: Tab / Shift-Tab move between pages, arrows and Enter edit, Space toggles, F2
saves the answers, F1 lists every key. On the packages page `/` searches every category,
`f` finds any package in the repositories and the AUR (picks become extra packages), `i`
shows what the highlighted package depends on, and `c` opens a config item's files,
already fitted to the machine (monitors, home, name), in an editor before the install;
`D` installs the highlighted item as a dependency (`pacman -D --asdeps`) instead of
explicitly.
Installing asks you to type `yes`; erasing a disk in use (the live USB) is refused. With
"use existing partitions", the Disks page runs cfdisk on a disk and reads the partitions
again afterwards.

**Answers files** ([examples/answers.toml](examples/answers.toml)) hold everything the TUI
asks, except secrets: passwords are crypt(3) hashes (`openssl passwd -6`), and an encrypted
bcachefs passphrase can only be typed in the TUI. Passwords reach the new system only
through `chpasswd`'s standard input, and the passphrase only through a 0600 file in
`/run/cachyinstall` that is removed after mounting.

**Exit codes**: 0 success, 1 install or check failed, 2 bad usage, config, answers or
catalog.

## bcachefs and kernel updates

The kernels are the stock `linux-cachyos` / `linux-cachyos-lts`, with the bcachefs module
built by `bcachefs-dkms`. A released bcachefs doesn't always build against a newer
kernel. As of 2026-11-28, `bcachefs-dkms` 1.39.7 builds for neither stock kernel without
help: the 6.18 LTS kernel has the inode_state helpers backported, and 7.3.6 renamed a Rust
workqueue function. A DKMS failure doesn't stop pacman, and a bcachefs root without its
module doesn't boot. So for a bcachefs root the installer:

- installs `/usr/local/lib/cachyinstall/bcachefs-dkms-check`. For each kernel without
  the module, it rebuilds bcachefs with the known fixes whose signature matches,
  restores the source, and fails loudly if the module is still missing;
- runs it right after the base system, so the install stops there (not five steps
  later at mkinitcpio);
- installs it as the pacman hook `/etc/pacman.d/hooks/71-bcachefs-dkms-check.hook`,
  between DKMS and mkinitcpio, so kernel updates keep the system bootable. Delete the
  hook to turn it off.

If the check reports a kernel without the module, don't reboot into that kernel: boot
another one, or wait for a `bcachefs-dkms` update.

## Building

```sh
cargo build --release          # target/release/cachyinstall
cargo build --release --no-default-features   # without the TUI: plan, catalog, --answers --yes
```

## Development

```sh
scripts/gates.sh      # every check CI runs: fmt, typos, deny, clippy and tests x3, docs
scripts/gates.sh quick # fmt, clippy and tests at the default level only
scripts/stress.sh 20  # every test binary 20 times in parallel
```

The install is computed up front as a plan of typed actions (`cachyinstall_core::plan`)
from the answers, the catalog and the detected hardware, as a pure function; the real
runner executes it, `plan` and `--dry-run` print it, `--demo` walks it with a runner that
does nothing. [docs/PLAN.md](docs/PLAN.md) has the design and what was verified in VMs,
[docs/DECISIONS.md](docs/DECISIONS.md) the reasons,
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) the code rules.

## License

GPL-3.0-only, see [LICENSE](LICENSE).
