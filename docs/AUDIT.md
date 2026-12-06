# Audit

A whole-application audit of cachyinstall (2026-11-28, from `ef14f74`) in five parts:
bugs (§2), performance (§3), security and robustness (§4), usability (§5), and code quality,
tests and project hygiene (§6). §7 lists what was left open, and §8 is the checklist to
re-run the audit.

Each finding says what was found, how serious it is, and what was done: **fixed** (with
the commit), **accepted** (with the reason), or **OK** (checked, nothing to do). Every fix
is its own commit, with a regression test that fails without it where one can be written.

Severity: **high** (a crash in normal use, data loss, a broken state, a security hole
reachable by normal input), **medium** (wrong behavior in a reachable case, an ignored
setting, a large waste of time or memory), **low** (hardening, polish, or needs an unusual
setup).

## 1. Method

The audit came after real installs in QEMU/KVM (docs/PLAN.md, 5.2–5.3). Those runs used
the cachyos-bcachefs-iso desktop ISO of 2026-11-23, booted with OVMF and a serial
console, with the release binary and answer files on a second disk. Each install was
booted afterwards and checked: root filesystem, failed units, sudo, network, shell and
packages. The VM runs found the first three bugs in §2; they were fixed before the
audit and are listed here with their commits.

For the audit itself:

- read every module of both crates, the docs and examples;
- reproduced findings with probe tests (`zz_probe_*`, never committed: each became a
  regression test) and the release binary with a scratch `HOME`;
- ran the gates at all three feature levels (fmt, typos, cargo deny, clippy, tests,
  docs), `scripts/stress.sh 20` and coverage (`scripts/coverage.sh` with the system's
  `llvm-cov`/`llvm-profdata`, since `llvm-tools-preview` isn't installed);
- proved each regression test by stashing the fix and watching the test fail.

No real disk, user configuration or live service was touched: installs ran only on VM
disk images.

## 2. Bugs

| Area | Finding | Status |
| ---- | ------- | ------ |
| bcachefs module (VM) | `bcachefs-dkms` 1.39.7 builds for neither stock kernel: 6.18.65 LTS has the inode_state helpers backported, and 7.3.6 renamed the Rust `workqueue::system_unbound()` to `system_dfl()`. A DKMS failure doesn't fail pacman, so the install went on and stopped only at mkinitcpio, five steps later. Worse, every later kernel update would have left a bcachefs root unbootable. Now a check runs right after pacstrap, rebuilding with signature-matched fixes and restoring the source, and it is installed as the pacman hook `71-bcachefs-dkms-check.hook`. Verified in the VM: the install passes, and an LTS kernel added afterwards gets its module from the hook before mkinitcpio. | Fixed, high (`2c03bec`; the ISO's own copy of the fix is in cachyos-bcachefs-iso `5a93c83`) |
| Limine default kernel (VM) | With two kernels, limine booted the LTS one: limine-entry-tool's `BOOT_ORDER="*"` keeps insertion order. `/etc/default/limine` now lists the kernels in the order they were picked. Verified with `limine-update` in the VM. | Fixed, medium (`47176b4`) |
| GRUB fallback (VM) | GRUB was installed only under `EFI/cachyos` with an NVRAM entry. Firmware without that entry (here OVMF; on real machines after some firmware updates) found nothing to boot. systemd-boot and limine install `EFI/BOOT/BOOTX64.EFI` themselves; GRUB now does too (`--removable`, as Calamares' `installEFIFallback`). Verified: the encrypted GRUB install boots to the passphrase prompt. | Fixed, high (`b940e0a`) |
| ESP size overflow | `(esp_size_mib + 8 GiB) * 1 MiB` on a user-entered number: an overflow panic in debug builds. In release builds it wrapped, validation passed, and sgdisk failed after the disk was wiped. Checked arithmetic now. | Fixed, medium (`479f9d5`) |
| Device minimum sizes | Only the main disk's size was checked. A 4 KiB device (QEMU's `fd0` shows up as a disk) as an extra bcachefs disk, root partitions of a few GiB, or a 100 MB Windows ESP reused for `/boot` were all accepted, and failed mid-install after other disks were erased. Now: 1 GiB per extra device, 8 GiB of root partitions in total, 256 MiB for a reused ESP. | Fixed, medium (`f102d48`) |
| Confirm popup (TUI walkthrough) | Typing `yes` in the install confirmation went nowhere: popup keys were handled before the text field. Found in the tmux demo walkthrough and fixed in the TUI's own commit, with tests. | Fixed, high (`9ec8840`) |
| In-use disks in multi-selects (TUI walkthrough) | The extra-disk picker accepted the live USB. It's now dropped there, as in the single-disk cycle, and validation reports it too. | Fixed, low (`9ec8840`) |
| Atomic writes | Every file written into the target goes through a temporary file, `fsync` and a rename, with its mode set after the umask. | OK |
| Retries and optional actions | Keyring updates and pacstrap/pacman have retries; optional actions (hwclock, partprobe) only warn. | OK |

## 3. Performance

| Area | Finding | Status |
| ---- | ------- | ------ |
| `plan` | `plan --demo --answers examples/answers.toml`: **13.39 / 13.19 ms** median, 8.7 MB peak RSS, base / final (30 interleaved runs, `scripts/measure.py`). Most of it is reading the locale, keymap and timezone lists. Unchanged. | OK |
| `catalog show` | **1.77 / 1.74 ms**, 4.7 / 4.8 MB. Unchanged. | OK |
| Progress log | The TUI keeps the last 2000 log lines; the log file has everything. A pacstrap of about 3000 output lines doesn't grow memory without bound. | OK |

Not measured: install duration, which is dominated by downloads and DKMS builds (about
8–10 minutes per VM install here).

## 4. Security and robustness

| Area | Finding | Status |
| ---- | ------- | ------ |
| Build sudoers | AUR and PKGBUILD builds run as the new user with a temporary `NOPASSWD: ALL` sudoers file, removed at the end of the step. A failed build (a broken AUR package is common) stopped the install before the removal. Since the bootloader is installed earlier, the result was a bootable system with passwordless sudo. Builds are now optional (a failed build is a warning), so the removal always runs. | Fixed, medium (`c46fbe7`) |
| Terminal escapes | Catalog names and descriptions (from `--catalog`) and the full name went to the TUI as-is, so an escape sequence reached the terminal. Control characters are now refused. Command output and lsblk models were already stripped. | Fixed, low (`2aa5abe`) |
| Secrets | Passwords go only to `chpasswd` through stdin. The bcachefs passphrase goes only through a 0600 file in `/run/cachyinstall`, removed after mounting. `Secret`'s `Debug` prints nothing, plan scripts and logs show `<hidden>`, and saved answers carry crypt(3) hashes only (validated to start with `$` and have no `:`). | OK |
| Root check | Real installs need root; `--demo`, `--dry-run` and `plan` don't. | OK |
| Dependencies | `cargo deny check`: no advisories, licenses OK. | OK |

## 5. Usability

| Area | Finding | Status |
| ---- | ------- | ------ |
| No terminal | `cachyinstall` without a terminal (a pipe, a service) failed with "terminal: No such device or address (os error 6)", exit 1. It now says to use `--answers FILE --yes` or `plan`, exit 2. | Fixed, low (`a6372b4`, `163a9cd`) |
| Unknown keys | Config, answers and catalog files reject unknown keys with the file and key named. | OK |
| Ctrl-C / Esc | Asks before quitting. Refused while the install runs, since it can't be stopped safely. Esc in a text field cancels the edit. | OK |
| Serial console / VT | The TUI ran over a QEMU serial console (`TERM=linux`) for the encrypted GRUB install; 16 colors and ASCII markers render correctly. | OK |
| Stale docs | docs/PLAN.md still described the log default as "not written in demo" and listed `anyhow`. | Fixed, low (`6df8b27`) |

## 6. Code quality, tests and hygiene

| Area | Finding | Status |
| ---- | ------- | ------ |
| Coverage | **79.55 % → 79.71 %** of lines (`scripts/coverage.sh`). Uncovered: the terminal loop (`ui/mod.rs`), `main`, `logger`, and the app wiring, which integration tests exercise in subprocesses that coverage doesn't count. Also the runner's real-process paths, which the VM installs exercised. | OK |
| Gates | Green at the base and after every commit except `a6372b4`, whose new test failed in the build without the TUI (the commit went in by mistake despite the failed gate); `163a9cd` fixed it the next commit. | Fixed |
| Flaky tests | `scripts/stress.sh 20`: 0 failures at the base and at the end. | OK |

## 7. Left open

- **Patching bcachefs-dkms.** The module check applies small fixes to the released
  bcachefs source when its signature matches. It's the same approach cachyos-bcachefs-iso
  already used for the live ISO. Each new kernel/bcachefs mismatch needs a new entry in
  both repos; until then the hook reports the kernel loudly. The alternative, a kernel
  with bcachefs built in, isn't in the CachyOS repositories. Your call whether to keep
  this or switch kernels when one exists.
- **Multi-device bcachefs + GRUB.** Not run in a VM. `grub-mkconfig` can't probe
  bcachefs and writes `root=PARTUUID=` of one device; systemd-boot and limine get
  `root=UUID=`, which booted multi-device here even after the devices were renumbered.
  Single-device GRUB (encrypted) is verified.
- **Not run in a VM:** ext4 and XFS roots, manual partitioning, yay/aura, the
  no-helper `makepkg` path, and an actual minimal ISO build (mkarchiso needs sudo).
- **Catalog commands after the bootloader.** A failing catalog command (e.g. `ufw`
  setup) still stops the install. The system is then bootable, but the log isn't
  copied into it; it stays in `/var/log/cachyinstall.log` on the live system. Accepted:
  these commands configure what the user picked, and silently skipping them would be
  worse.
- **Version.** Still 0.1.0, not bumped: nothing is released, and a release is your call.

## 8. Re-running the audit

```sh
scripts/gates.sh
scripts/stress.sh 20
LLVM_COV=/usr/bin/llvm-cov LLVM_PROFDATA=/usr/bin/llvm-profdata scripts/coverage.sh
# base = a worktree of the commit to compare against, built with cargo build --release
scripts/measure.py -n 30 --env HOME="$scratch/home" \
  "base-plan=$base/target/release/cachyinstall plan --demo --no-config --answers examples/answers.toml" \
  "final-plan=target/release/cachyinstall plan --demo --no-config --answers examples/answers.toml" \
  "base-catalog=$base/target/release/cachyinstall catalog show --no-config" \
  "final-catalog=target/release/cachyinstall catalog show --no-config"
```

VM installs: boot a cachyos-bcachefs-iso ISO with OVMF, KVM and `console=ttyS0`. Put the
release binary and an answers file on a FAT image attached as a second virtio disk, run
`cachyinstall --answers … --yes`, then boot the installed disk (docs/PLAN.md, 5.2).

## 9. Audit pass after the architecture refactor (2026-12-07)

Covers what the refactor (milestone 7 of [PLAN.md](PLAN.md)) wrote or moved: the
cachyinstall-tui-ui crate, the wizard screen and its widgets, the TUI loop over its ports;
and a second checklist read of how answers reach the commands run as root. Gates green at
the three feature levels (207, 286 and 286 tests); `scripts/stress.sh 20`: 20 × 4 binaries,
0 failures; coverage 85.97 % of lines (79.71 % in §6). A probe (not committed) drew every
page, with Enter and typing on every field and the quit confirmation, at widths 0 to 80 and
heights 0 to 13.

| Finding | Severity | Status |
| ------- | -------- | ------ |
| A picker (kernels, bootloader…) sized itself with `(rows + 3).clamp(6, height - 4)`, which panics when the terminal has under 10 rows. | medium | Fixed (8c797b3) |
| A password holding a line break reached chpasswd, which reads one `user:password` per line, so `x\nroot:y` set root's password to `y`. Validation refuses line breaks. | low | Fixed (bdf9c15) |
| `packages.extra` and `packages.extra_aur` went to pacman and the AUR helper unchecked, so a name starting with `-` was an option to them. They must be package names now. | low | Fixed (de77937) |
| Every `sh -c` in the plan passes answers as positional arguments (`"$1"`), never inside the script; passwords go through chpasswd's stdin, never argv; the hostname, user name and full name were already validated. | — | OK |
| Version: still 0.1.0, as §7 says: nothing is released. | — | Accepted |
