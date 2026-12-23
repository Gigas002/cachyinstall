# Plan: cachyinstall

## Goal

A terminal-only (ratatui) installer for a minimal CachyOS: everything CachyOS's own online
installer (Calamares) sets up on a desktop install (base packages, CachyOS repos with
the right x86-64 level, keyrings, chwd drivers, mkinitcpio, bootloader, services, hooks),
minus every graphical package, plus bcachefs as a first-class root filesystem with its
format options chosen at install time. Extra software comes from a category picker; only
pacman is installed by default, and the AUR helper and login shell are choices in it.
`--demo` runs every screen on fake hardware without executing anything. Done = installs
boot in a VM for each supported bootloader, from the minimal ISO built by
cachyos-bcachefs-iso.

## Decisions

Asked: Rust + ratatui (user: "must be able to run in demo mode"); GPL-3.0-only; name
`cachyinstall`; stock `linux-cachyos*` kernels + `bcachefs-dkms`; the ISO is a second
flavour of the existing cachyos-bcachefs-iso repo, with this repo as a submodule.

Chosen (details in [DECISIONS.md](DECISIONS.md)):

- The installer computes a complete **install plan** (a list of typed actions) from the
  answers and detected hardware, as a pure function. Real mode executes it, `--dry-run`
  and `plan` print it as a shell script, `--demo` walks it with a fake runner. One code
  path, fully unit-tested.
- Behaviour follows Calamares' online sequence (`settings_online.conf` of
  CachyOS/cachyos-calamares): same base package list (minus filesystem tools for
  filesystems not chosen), same keyring/mirror/arch-detection steps, `chwd
  --autoconfigure`, same initcpio hook rules (udev hooks for bcachefs), same services,
  `sdboot-manage gen` for systemd-boot.
- Packages come from a **catalog** (TOML, built in, replaceable with `--catalog`).
  CachyOS's netinstall groups minus GUI become categories with per-package items; the
  user's own packages (software-and-services) are extra categories, off by default.
  Single-choice categories: AUR helper (none/paru/yay/aura), login shell.
- UEFI only. Filesystems: bcachefs (default), ext4, xfs. Bootloaders: systemd-boot
  (default), limine, GRUB. The ESP is always mounted at `/boot` (GRUB can't read bcachefs).
- Passwords never go on a command line, into logs, or into saved answer files; they are
  fed to `chpasswd` / `bcachefs` through stdin or a 0600 file on tmpfs.
- Linux VT friendly: 16 colours, ASCII markers (`[x]`, `( )`), box drawing only.

## Interface

**Commands**

```text
cachyinstall [OPTIONS]                 interactive installer (root, live ISO)
cachyinstall --demo                    every screen on fake disks/hardware; nothing runs
cachyinstall --dry-run                 real detection, but print the plan instead of running it
cachyinstall --answers FILE [--yes]    preload answers; --yes installs without the TUI
cachyinstall plan --answers FILE [--demo]   print the install script to stdout
cachyinstall catalog show              print the catalog in use (TOML)
cachyinstall catalog check             check every repo package of the catalog exists (pacman -Si)
```

Options: `--catalog FILE`, `--target DIR` (mount point, default `/mnt`), `--log FILE`
(default `/var/log/cachyinstall.log`, written only by real installs), `--config FILE`,
`--no-config`, `-v` (more log detail).

In the TUI, `F2` saves the current answers (without passwords) to a TOML file.

**Config** (`~/.config/cachyinstall/config.toml`, all optional; `examples/config.toml`)

| Key | Default | Meaning | Flag |
| --- | ------- | ------- | ---- |
| `catalog` | built in | catalog file | `--catalog` |
| `target` | `/mnt` | where the new system is mounted | `--target` |
| `log` | `/var/log/cachyinstall.log` | log file | `--log` |
| `log_level` | `info` | log level | `-v` |

**Answers** (`examples/answers.toml`): locale, keymap, timezone, hostname, user, disk
layout, filesystem and bcachefs options, bootloader, kernels, cmdline, selected catalog
items, extra packages. Password fields are `*_hash` (crypt(3) strings) only.

**Output**: TUI on the terminal; `plan` and `catalog show` print to stdout. **Exit
codes**: 0 success, 1 install or check failed, 2 bad usage, config, answers or catalog.

**Files**: reads the config, the answers and the catalog; real mode writes the log, then
copies it to `<target>/var/log/cachyinstall.log`.

## Architecture

| Crate | Module | Responsibility |
| ----- | ------ | -------------- |
| libcachyinstall | `catalog/` | catalog model, built-in catalog, parse + validate |
| libcachyinstall | `answers/` | answers model (serde), defaults, validation against catalog + hardware |
| libcachyinstall | `hardware/` | detected facts (`Hardware`): disks, UEFI, CPU vendor, x86 level; parsers for lsblk JSON, /proc/cpuinfo, ld.so output; a demo fixture |
| libcachyinstall | `disk/` | partition naming, layout from answers (wipe / manual), mkfs argument builders |
| libcachyinstall | `bcachefs/` | bcachefs format options model → `bcachefs format` args |
| libcachyinstall | `pacman/` | base package list, pacman.conf repo insertion per x86 level |
| libcachyinstall | `system/` | fstab, mkinitcpio hooks, locale/vconsole/hosts files, bootloader config |
| libcachyinstall | `plan/` | answers + catalog + hardware → `Plan` (steps of `Action`s); shell rendering |
| libcachyinstall | `runner/` | `Runner` trait; real runner (processes, files) and demo runner |
| cachyinstall | `cli/ config/ settings/ logger/` | template layers |
| cachyinstall | `app/` | modes (tui, unattended, plan, catalog), probing, wiring |
| cachyinstall | `ui/` | wizard screens, widgets (lists, checklist, form, text input), progress |

**Features**: `default = ["tui"]`; `tui`: the interactive installer (ratatui). Minimal
builds keep `plan`, `catalog` and `--answers --yes`.

**Dependencies**

| Crate | For | Instead of |
| ----- | --- | ---------- |
| `ratatui` | TUI (feature `tui`) | cursive (heavier, less used now) |
| `clap` | CLI | hand-rolled parsing |
| `serde`, `toml` | config, answers, catalog | — |
| `serde_json` | `lsblk --json` | parsing lsblk's text output |
| `thiserror` | errors (lib and bin) | anyhow (dropped: `AppError` carries the exit code) |
| `tracing`, `tracing-subscriber` | logging to file | log + simplelog |
| `dirs` | config dir | hardcoding `~/.config` |
| `tempfile` (dev) | tests | — |

## Risks and unknowns

| Risk | Spike / step | Decides |
| ---- | ------------ | ------- |
| bcachefs root boot (hooks, `root=` for multi-device, encryption prompt) | 5.2 VM install | hooks list, cmdline, fstab form |
| `sdboot-manage`/`limine-entry-tool`/GRUB with bcachefs root | 5.2 VM install per loader | which loaders stay offered |
| `ufw enable` inside a chroot | 5.2 | whether ufw is enabled offline (`ENABLED=yes`) instead |
| AUR builds as the new user inside arch-chroot | 5.3 | sudoers drop-in, HOME handling |
| ratatui on the Linux VT (glyphs, colours) | 3.x, 5.2 | palette, markers |

## Milestones and steps

Each step is one commit that leaves `scripts/gates.sh` green.

### 1. Core model and plan (library, no UI)

- [x] 1.1 Workspace deps, drop template placeholders; `catalog/` model + built-in catalog + validation
- [x] 1.2 `answers/` model, defaults, TOML round trip, validation
- [x] 1.3 `hardware/` parsers (lsblk JSON, cpuinfo, ld.so levels) + demo fixture
- [x] 1.4 `disk/`, `bcachefs/`: layouts, partition names, mkfs args
- [x] 1.5 `pacman/`, `system/`: base list, repo insertion, fstab, hooks, config files, bootloader
- [x] 1.6 `plan/`: full action sequence; shell rendering; `runner/` (real + demo)

### 2. Non-interactive binary

- [x] 2.1 cli/config/settings/logger; `plan`, `catalog show|check`; `--answers --yes`; integration tests

### 3. TUI

- [x] 3.1 app state machine + widgets (list, checklist, form, input) with tests
- [x] 3.2 screens: welcome, locale, disk, filesystem, boot, packages, user, summary
- [x] 3.3 install screen (progress, log), demo runner wiring, save answers (F2)

### 4. ISO flavour (cachyos-bcachefs-iso, branch `feature/minimal`)

- [x] 4.1 submodule, `build.sh` flavours (desktop/minimal/all), package-list filter, live autostart
- [x] 4.2 release.sh publishes both ISOs; README

### 5. Verification

- [x] 5.1 demo walkthrough of every screen (tmux capture)
- [x] 5.2 real installs in QEMU (live ISO + binary): bcachefs single/multi-device/encrypted × systemd-boot/limine/grub; boot the result
- [x] 5.3 AUR helper + AUR item + PKGBUILD item install in the VM

### 6. Hardening, docs, audit

- [x] 6.1 Error paths and ARCHITECTURE.md §8 checklist
- [x] 6.2 README and examples match the program
- [x] 6.3 Audit (docs/agents/AUDIT.md) → docs/AUDIT.md

### 7. The layered architecture

Bring cachyinstall onto the layers of [ARCHITECTURE.md](ARCHITECTURE.md) (§0, "Migration
pending") without changing anything a user sees: the same commands, exit codes, keys,
screens cell for cell and style for style, and the same requests to the run loop. Asked
(the user, 2026-12-05, QA selector): the full migration; dependencies to their latest
versions, majors included; dependabot groups all updates into one pull request.

| Crate | Module | Responsibility |
| ----- | ------ | -------------- |
| libcachyinstall | all | As today |
| cachyinstall-tui-ui | `tokens/` | The 16-colour theme: accent, warning, bad, good, dim, the highlight |
| cachyinstall-tui-ui | `atoms/` | A titled block, a centred popup area, truncation and word wrapping, a step marker |
| cachyinstall-tui-ui | `molecules/` | A popup frame, a scrolling text view, a grid picker, a key-hint line |
| cachyinstall | `cli/`, `config/`, `settings/`, `logger/`, `app/` | As today; `app/` also starts the TUI with the real ports |
| cachyinstall | `ui/` | The loop over the terminal, key, install-work and system ports (feature `tui`) |
| cachyinstall | `screens/wizard/` | State and keys (the requests they raise); `fields/`; `view_model/`; `view/` |
| cachyinstall | `widgets/` | The sidebar, a form, the packages panes, the summary, the progress page, the bottom line, the popups |

| Risk | Check | Decides |
| ---- | ----- | ------- |
| The split changes what is drawn or asked for | 9 states (blank, the example answers, the summary, a dry run, the install at 4 points, a failure) × 1155 key scripts over every page and popup × 5 terminal sizes: 11550 captures of each key's request, the answers, the page, the status, and the last frame with its styles, taken before (2289 distinct frames at 120×40) | Nothing ships until identical |

- [x] 7.1 Dependencies updated, dependabot grouped (2154248).
- [x] 7.2 Workspace lints (`missing_docs`); crate READMEs.
- [x] 7.3 `cachyinstall-tui-ui`: tokens, atoms, molecules, each tested on its own; the views
      draw with it. Done when the captures are identical.
- [x] 7.4 The loop with its ports in `ui/`, `screens/wizard` as state + view model + view,
      `widgets/`, the fakes. Done when the captures are identical.
- [x] 7.5 The template's scripts and the `crates` gate in CI; AGENTS.md's commands; §0's
      Migration pending emptied.

### 8. bcachefs 1.40 and a catalog refresh

Asked (the user, 2026-12-15, QA selector): every 1.40 format option (journal replicas,
failure domains, 1.40's erasure-coding rules); the Gigas002 paru fork as an add-on under
paru; the way-family (wayshot-ng, waysip-ng, waypicker, wayfreeze, waycast, every variant)
replacing wayshot, waysip and the -experimental forks, each requiring the gigas-aur repos;
xdg-desktop-portal-gigas config replacing termfilechooser; an AI category (coding agents
and local models, claude-code on); gigas-aur-only packages require the gigas-aur repos;
moved gigas-aur packages installed by name through paru; ladybird, ladybird-git and
ladybird-bin; thorium-browser-bin added next to the AUR builds. Never built here: ladybird.

| Crate | Module | Change |
| ----- | ------ | ------ |
| libcachyinstall | `bcachefs/`, `answers/` | `journal_replicas`, `Member::failure_domain`, EC rules |
| cachyinstall | `screens/wizard/fields/` | Journal replicas, a failure domain per device |
| libcachyinstall | `catalog/default.toml` | Everything else (data only) |

- [x] 8.1 bcachefs 1.40 format options.
- [x] 8.2 way-family replaces wayshot/waysip and the -experimental forks.
- [x] 8.3 xdg-desktop-portal-gigas config; termfilechooser removed.
- [x] 8.4 AI category.
- [x] 8.5 paru fork add-on.
- [x] 8.6 Moved and new gigas-aur packages, gigas-aur requirements, ladybird, thorium.
- [x] 8.7 Verify: release binary in a scratch HOME (`catalog show`, `plan --demo`, the TUI).

## Verification

| Milestone | Checked by hand | Measured |
| --------- | --------------- | -------- |
| 2 | `plan --answers examples/answers.toml --demo` reads as a correct install script | — |
| 3 | `--demo` in tmux: every screen, every selector, both disk modes | — |
| 5 | VM installs boot to a login prompt; services, shell, packages as chosen | — |

## Progress

<!-- One line per landed step: `- [x] 1.1 <step> (<commit>): <note for later steps>`. -->
- [x] 1.1-1.6 library (one commit: the modules depend on each other): catalog gained
  `replaces` (sudo-rs vs sudo; replacing items' packages go into pacstrap); the app must
  generate `Context.root_uuid` and `machine_id`; the fstab's ESP UUID is read with blkid
  at run time.
- [x] 2.1 binary: the default log is written only by real installs (plan/catalog/demo/dry-run
  log only with --log); `catalog check` passes against the repos (200 packages).
- [x] 3.1-3.3 TUI (one commit: state machine, screens and progress share the Wizard):
  tmux demo walkthrough found the confirm popup swallowing typed input (fixed, tested);
  in-use disks are dropped from multi-selects too.
- [x] 4.1-4.2 ISO flavour (cachyos-bcachefs-iso b7c0e00 on feature/minimal): one `-p desktop`
  build with 43 GUI packages removed, display manager unlinked in customize_airootfs,
  autostart via /etc/profile.d on tty1; release.sh publishes both ISOs in one release.
  Untested: an actual mkarchiso build (needs sudo; the user builds).
- [x] 5.2 first VM install (desktop ISO 261123 + binary on a payload disk, serial console):
  bcachefs-dkms 1.39.7 builds for neither stock kernel → module check + pacman hook
  (DECISIONS.md). Then bcachefs single + systemd-boot installed, booted to login, root
  bcachefs rw, no failed units, sudo, network; LTS kernel added later stays bootable via
  the hook.
- [x] 5.2-5.3 matrix (47176b4, b940e0a): multi-device (ssd+hdd labels and targets) + limine +
  both kernels + paru, fish, AUR carapace-bin, PKGBUILD steam-nolib32: boots (root from both
  devices by UUID even after renumbering), fish login shell; limine booted LTS by default
  → BOOT_ORDER fix. Encrypted + GRUB through the TUI over a serial console: installs, but
  firmware without the NVRAM entry found nothing → `grub-install --removable` fix; then
  passphrase prompt, boots. Not run: multi-device + GRUB (grub-mkconfig writes
  root=PARTUUID of one device), ext4/xfs roots, manual partitioning on real disks.
- [x] 6.1-6.3 README (ef14f74); audit on chore/audit (479f9d5..f7836af): 6 fixes (ESP
  overflow, minimum device sizes, no-terminal message, build sudoers after failed AUR
  builds, control characters, stale docs); open items in docs/AUDIT.md §7.
- [x] ext4/XFS extra mkfs arguments (feature/mkfs-args): bcachefs already had every
  format option plus `extra_args`; ext4/XFS had none. Passed as they are, before the
  device; verified with mkfs.ext4 and mkfs.xfs on image files.
- [x] Default packages reviewed one by one with the user (feature/default-packages):
  leaner base, one kernel, sudo-rs, coreutils-uutils, home folders. VM-verified from the
  minimal ISO 261128: install exit 0; boots; `ls` is uutils, `sudo` is sudo-rs; Desktop,
  Documents, Downloads, Pictures created; no failed units. Adding the LTS kernel afterwards
  under uutils + sudo-rs: DKMS fails (inode_state), the hook rebuilds the module, mkinitcpio
  builds the image, pacman exits 0.
- [x] Second test round (feature/todos): btrfs and ZFS roots, scheduler/ananicy/GPU
  choices, required packages listed with reasons, every item explains its default,
  dependency lookup and repository/AUR search, configs fitted to the machine and editable
  before the install. VM-verified 2026-12-01 from the minimal ISO 261128 with the new
  binary: btrfs + Limine + snapper + zswap file + Hyprland/git/paru configs: exit 0,
  boots, no failed units, CachyOS subvolumes, scx_lavd active, monitors rewritten to the
  VM's `Virtual-1`, git identity replaced, one paru repository; ZFS + systemd-boot: exit
  0, boots from `zpcachyos/ROOT/cos/root`, zfs module added for the kernel, no failed
  units (found: the pool wasn't exported at the end, fixed in 856b2ae). Not run: the `c`
  editor and `f`/`i` lookups in the TUI on the live ISO (tested in unit tests and against
  this machine's pacman and the AUR).
- [x] iwd instead of wpa_supplicant (feature/iwd): iwd ticked, wpa_supplicant under it
  unticked, NetworkManager's `wifi.backend=iwd` as a ticked catalog item. Checked with a
  unit test and the dry-run plan; not run in a VM with Wi-Fi hardware.
- [x] 7.1 (2154248): lockfile only; every direct dependency was on its latest major.
- [x] 7.2 916006f: `missing_docs` warns; no item was undocumented. A README per crate.
- [x] 7.3 bf082e7: `cachyinstall-tui-ui` with tokens (`Tone`, the bars), atoms (titled block,
  centred and overlay areas, truncate and wrap, markers, one-line messages) and molecules
  (title bar, menu, form row, dialog, text view, list popup, grid), 24 tests; the views
  draw with it; the grid's column count moved there. The 11550 captures are identical.
- [x] f64d2b7 (found while planning 7.4): after a real install Enter did nothing and q
  rebooted; fixed with a regression test.
- [x] 7.4 ec57e61: `screens/wizard` (state; `keys/`; `fields/`; `view_model/`; `view/`), 8 widgets
  as `Props` + `props` + `render`, `ui::run` over the `Terminal` and `System` ports,
  `app/tui` with the real ones, `testing.rs` with the fakes. New tests: loop 11, widgets
  15, view model 1, view 2. The 11550 captures are identical; in a pty, the old and new
  release binaries draw the same 45 screens (two demo walks, one through the whole
  install; the generated UUIDs masked) and exit 0.
- [x] 7.5: the template's gates.sh (with the `crates` gate) and check_crates.py; the crates
  job in CI; release binaries stripped; §0's Migration pending emptied; AGENTS.md's
  commands.
- [x] 8 (feat/catalog-refresh-bcachefs-1.40): 9c3a620 bcachefs 1.40 options, 0a9f8c7
  way-family, 9a6cd7c xdg-desktop-portal-gigas config, c9775f6 AI category, 87baa56 paru
  fork, df2c037 moved and new gigas-aur packages. Verified: the release binary in a scratch
  HOME; `catalog check` (480 repository packages, 0 missing); `plan --demo` with three
  members in failure domains, EC at data_replicas 2, journal_replicas 2 and the new items
  (format line, `paru -S` by name, `paru -Bi --useask` for paru-git and steam-frozen,
  ollama.service, the portal config copied and fitted); bcachefs-tools 1.39.7 formats the
  EC + failure-domain layout on image files and refuses `--journal_replicas` (1.40 only);
  every `pkgbuilds` path checked against a gigas-aur checkout; the TUI starts and quits in
  a pty. Not run: an install in a VM; bcachefs-tools 1.40 itself; any package build
  (ladybird included, by request).
- [x] 9 (feat/catalog-and-ux-fixes): 79f7f06 LC_ALL default label (`none`), 733866b Summary
  problems pinned at top + scrollable facts + popup on Install/View plan, 55d0edc catalog
  `conflicts` and `requires_any` + PKGBUILD AUR helper bootstrap, 4383d83 peer `paru-fork`
  (dropped `paru-fork-git`), git/non-git conflicts across catalog, `alacritty-kitty` as peer,
  moved `makepkg-config` to Package management, f6685f6 `mitos-config`, `waysip-config`,
  separate `yazi-plugins` (`ya pkg install`), per-component Hyprland configs (`hyprpaper`,
  `hyprlock`, `hypridle`, `hyprland-qt-support`, `xdg-desktop-portal-hyprland`), 2c70608 AI
  category refresh (removed `gemini-cli`, `codex (openai-codex)` display name, added
  `comfyui`, `airi-bin`, `whisper-cpp`, `piper-tts`, `espeak-ng`). Verified: all gates
  (`fmt`, `typos`, `crates`, `deny`, `clippy` x3, `test` x3, `doc`), `scripts/stress.sh 20`,
  and `cachyinstall catalog check` (480 repo packages, 0 missing). Not run: VM install or
  live AUR/dotfile fetch (note: `HOME/.config/waysip` is not yet in `software-and-services`
  and will copy once added there).
- [x] 10 (master): 2bfbaa1 `chore: bump deps` (`rustix` 1.1.7, `thiserror` 2.0.24),
  53aeb2c remove `ai/comfyui` (vaur unsafe) and update AI category description, baac0db
  remove `gaming/fuzzylite-git` (keep `gaming/vcmi`), 333cc66 add `gaming/gameconqueror-rs`
  and `gaming/gameconqueror-rs-git` (both requiring `aur-helper/gigas-aur`), update
  `gaming/scanmem-rs`/`-git` descriptions to CLI-only, and declare conflicts with official
  `gaming/scanmem`.
