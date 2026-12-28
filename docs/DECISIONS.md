# Decisions

Why the project is the way it is. One entry per decision: dependencies above all
(ARCHITECTURE.md §10.2), but also layouts, formats and trade-offs a newcomer would
question. Newest last. When a decision is reversed, add a new entry and point the old one
to it; don't delete history.

Format:

```markdown
## <YYYY-MM-DD> <short title>

**Decision**: <what>. **Why**: <the reason, the constraint>. **Alternatives**: <what else
was considered, and why not>. **Cost**: <weight, binary size, lock-in>, if any.
```

---

## Template defaults

These came with the template; revisit any that doesn't fit the project.

### Workspace: a library and a binary

**Decision**: domain logic in `lib<name>`, the program in `<name>`. **Why**: the library
can be tested without a process, reused, and published on its own; the boundary keeps
CLI and config concerns out of the logic (ARCHITECTURE.md §14). **Alternatives**: a single
binary crate; fine for a small tool, but splitting later is harder than starting split.

### Quality gates in one script

**Decision**: `scripts/gates.sh` runs locally the commands the lint, typos, deny, test and
doc workflows run in CI. **Why**: one command before committing instead of nine, with a
PASS/FAIL summary. When a workflow's command changes, change the script too.
**Alternatives**: `just` or `cargo xtask` (one more tool, or a crate to build first).

### Python for measurements

**Decision**: `scripts/measure.py` (Python 3 standard library). **Why**: peak memory needs
`wait4`, which a shell can't reach portably and `/usr/bin/time` isn't always installed.
**Alternatives**: `hyperfine` (no memory numbers; not always installed).

---

## Project decisions

## 2026-11-28 The install is a plan computed up front

**Decision**: `plan::build` turns answers + catalog + hardware into a list of typed
actions with no side effects; runners execute it. **Why**: one code path serves real
installs, `--dry-run`/`plan` (printed as a bash script) and `--demo` (a runner that does
nothing), and the whole install sequence is unit-tested without root. **Alternatives**:
running commands as the UI walks through steps (untestable, no preview).

## 2026-11-28 Follow CachyOS Calamares' online install

**Decision**: the plan mirrors `settings_online.conf` of CachyOS/cachyos-calamares:
keyring init (`create-pacman-keyring`), `cachyos-rate-mirrors`, mirror lists and gnupg
copied into the target, `pacman-more.conf` plus the optimized repos chosen like
`detect-architecture` (v3/v4/znver4), pacstrap of `pacstrap.conf`'s base list, `chwd
--autoconfigure`, the users module's groups and sudoers line, initcpio rules (udev hooks
and no systemd hook for bcachefs, no `kms`), `sdboot-manage gen`, limine's config files,
`services-systemd.conf`'s base units, `enable-ufw`. **Why**: the user wants "everything
CachyOS ships for desktop" minus GUI. **Differences**: the base list drops btrfs-progs,
f2fs-tools, jfsutils, xfsprogs (added back when XFS is chosen), mdadm, netctl and
os-prober (GRUB adds it); pacstrap uses the target's package cache, not the live one
(`-c`), so downloads don't fill the live system's RAM overlay; the ESP is always
`/boot`, because GRUB can't read kernels from bcachefs; mkinitcpio's hooks go in a
drop-in (`20-cachyinstall.conf`) instead of editing `mkinitcpio.conf`; the bcachefs
mount helper is added to the initramfs (`BINARIES+=(mount.bcachefs)`) for multi-device
roots.

## 2026-11-28 Filesystem UUID and machine-id are chosen by the installer

**Decision**: the app generates the root filesystem's UUID (passed to `--uuid`/`-U`/`-m
uuid=`) and `/etc/machine-id`. **Why**: `root=UUID=` for limine and the fstab root line
are then known when the plan is built. The ESP's UUID is read with `blkid` when the fstab
is written, because a reused ESP isn't formatted.

## 2026-11-28 Package catalog in TOML

**Decision**: optional software is a TOML catalog (`libcachyinstall/src/catalog/default.toml`,
format in [CATALOG.md](CATALOG.md)), replaceable with `--catalog`. Items install repo
packages, AUR packages (need the AUR-helper category's choice), or PKGBUILDs from git
(built with `paru`/`yay -Bi`, else `makepkg -si`), enable units, run commands, set the
login shell or the AUR helper, and may `replace` base packages (sudo-rs). **Why**: the
user's own packages live in software-and-services and change often; a data file keeps
them out of the code. The built-in catalog was generated from a spec with descriptions
from `pacman -Si` and the AUR RPC. **Defaults**: CachyOS's netinstall defaults minus
graphical packages, the "some applications" group (off: minimal), plymouth (off: no
graphical boot on a text system); the user's categories are all off.

## 2026-11-28 bcachefs defaults from the software-and-services guide

**Decision**: 4k blocks, zstd foreground and background compression, crc64 data and
metadata checksums, discard. **Why**: that's what the user's install guide formats with.

## 2026-11-28 Secrets

**Decision**: passwords and the bcachefs passphrase live in `Secret` (Debug prints
`<hidden>`, serde skips it). They reach processes only through stdin (`chpasswd`) or a
0600 file on tmpfs (`bcachefs format --passphrase_file`, removed after mounting). Answer
files carry crypt(3) hashes only. **Why**: ARCHITECTURE.md §8.4.

## 2026-11-28 serde_json

**Decision**: `serde_json` parses `lsblk --json`. **Why**: lsblk's text output is
ambiguous with spaces in models and labels. **Alternatives**: none worth it; serde_json
is already the de-facto JSON crate.

## ratatui without default features

Only `crossterm` and `layout-cache`: the UI uses the core widgets (List, Paragraph, Block),
so the extra widgets, the other backends and palette are left out. Rendering is tested with
ratatui's `TestBackend`; input handling lives in a terminal-free `Wizard` driven by key
events, so every screen interaction is a unit test.

## bcachefs module check and pacman hook

Found in the first VM install (2026-11-28): the released `bcachefs-dkms` 1.39.7 builds
for neither stock kernel (6.18.65 LTS: duplicate inode_state helpers; 7.3.6: Rust
`workqueue::system_unbound()` renamed to `system_dfl()`). DKMS failures don't fail
pacman, so the install only stopped at mkinitcpio, and any later kernel update would
leave a bcachefs root unbootable. The installer writes
`/usr/local/lib/cachyinstall/bcachefs-dkms-check` (`system/bcachefs-dkms-check.sh`)
and `71-bcachefs-dkms-check.hook` (after DKMS's 70-, before mkinitcpio's 90-) into the
new system and runs the check right after pacstrap. For a kernel without the module
it applies only fixes whose signature matches, rebuilds, restores the source, and
fails loudly if the module is still missing. The same two fixes are in
cachyos-bcachefs-iso's `customize_airootfs.sh`; new breakages are added to both. The
alternative, a kernel with bcachefs built in, isn't in the repositories.

2026-12-01, third breakage (VM install with linux-cachyos 7.3.6-3): when the target's rustc
doesn't match the kernel's, bcachefs builds its vendored Rust stack (a patched 7.1
`rust/`), whose `helpers/task.c` calls `task_euid()`, removed in 7.3. The check now
rewrites that call to `task_cred_xxx(task, euid)` (what the macro expanded to) when the
kernel's `cred.h` has no `task_euid`. Not yet in cachyos-bcachefs-iso.

## 2026-11-28 Default packages: reviewed one by one

**Context**: the base list and pre-selected items came from CachyOS's Calamares online
install, which targets desktops. **Decision**: the user reviewed every default package
(96) and kept what a console system uses; everything removed from the defaults stays a
catalog item. Removing a package from the base list doesn't keep it off the system when
something depends on it: systemd pulls cryptsetup, base-devel pulls sudo (satisfied by
sudo-rs, which CachyOS packages to provide and conflict with sudo) and texinfo. One
kernel by default: the LTS kernel is a fallback when bcachefs-dkms breaks on the main
one, and is one tick away on the Boot page. **Rejected**: keeping CachyOS's desktop list,
which installs GUI libraries (networkmanager-openvpn) and services for hardware most
machines lack (modemmanager, dmraid).

## 2026-11-28 uutils by default, through coreutils-uutils

**Context**: the user wants uutils as the system's coreutils by default. **Decision**: a
one-choice category with CachyOS's `coreutils-uutils` (provides and conflicts with
`coreutils`, depends on `uutils-coreutils`) pre-selected, installed by pacstrap with the
base (`replaces = ["coreutils"]`) so it satisfies `base`. Picking GNU installs nothing
from uutils. CachyOS marks the package experimental; the user's own bcachefs machine runs
on it. **Rejected**: links in /usr/local/bin to Arch's `uu-*` commands, which would
shadow GNU without replacing it and need a hook to stay in sync.


## 2026-12-01 Per-program configs are catalog items

**Context**: the user wants their software-and-services configs installed per program, only
when picked, legacy ones left out. **Decision** (user, from three layouts): each config is
its own item right under its program (`helix` then `└ helix config`), requiring it; the
catalog names one dotfiles repository, and items list paths in it. The old item that
copied the whole `dotfiles/HOME` tree is gone. Configs replace what's there (the user
picked them); they're copied as the user into the home and as root elsewhere, all from
one clone. Not offered: `legacy/` and `experimental/` (gaki, sruman: not where the
programs read them), `user-dirs.dirs` (the installer names the home folders),
`electron-flags.conf`, `mimeapps.list`, `gtk-*`, `xsettingsd`, `wireplumber` until their
programs are in the catalog. **Rejected**: a second checkbox per row (a new key and a new
answers field) and one separate "configs" category (far from the program).

## 2026-12-01 Kernel module packages and source-built kernels

**Context**: the user wants kernels as checkboxes, with nvidia, zfs and bcachefs kernels.
**Decision** (user): nvidia-open and zfs are module add-ons (`[boot] modules`) installed
as `<kernel>-<module>` for every picked kernel that has one (rt-bore has no zfs package).
The user's linux-cachyos-bcachefs (bcachefs built in) is a PKGBUILD in the catalog
category `kernel-source`, shown on the Boot page too; it builds after the base install,
so a packaged kernel stays required to boot when the build fails. The closed `nvidia`
modules exist only for `-rc` and aren't offered. **Rejected**: listing module packages
as kernels (they aren't), and building the bcachefs kernel before the bootloader (an
hour inside pacstrap with nothing to fall back on).

## 2026-12-01 Swap choices (default changed 2026-12-17)

**Context**: the user wants swap configurable (zram, zswap...). **Decision** (user): one
choice of zram (default), zswap + swap partition, zswap + swap file, swap partition, none.
zram keeps cachyos-settings' `zram-generator.conf` untouched unless its size or algorithm
change; any other mode writes an empty `/etc/systemd/zram-generator.conf` (zram off),
which also keeps CachyOS's udev rule from turning zswap off. zswap is
`zswap.enabled=1 zswap.compressor=zstd` on the kernel command line; a plain partition gets
`zswap.enabled=0`. On an erased disk the swap partition is the last one, so the root
stays partition 2. The fstab entry uses the swap's UUID, read with blkid like the ESP's.
Swap files only on btrfs/ext4/XFS: bcachefs has none (btrfs: `/swap/swapfile` in an
`@swap` subvolume, made with `btrfs filesystem mkswapfile`, so snapshots of `@` work). **Not done**: hibernation (resume=),
which the user didn't pick.

## 2026-12-01 Environment variables in environment.d (superseded 2026-12-02)

**Context**: the user wants system-wide variables such as `~/.local/bin` on `PATH`.
**Decision** (user, over pam_env and profile.d): `/etc/environment.d/50-cachyinstall.conf`,
which systemd's user manager reads, so greetd sessions and compositors get it, and `$HOME`
expands per user. Known gap the user accepted: a shell on a text console started by
`login` doesn't read environment.d. `PATH=$HOME/.local/bin:$PATH` is the default line.

## 2026-12-01 No multilib, no X11 by default

**Context**: the user wants multilib off by default, a warning before packages that need
it, and nothing X11-related except Xwayland. **Decision**: `[multilib]` is commented out
in the new pacman.conf unless turned on; catalog items carry `multilib = true` and picking
one asks to turn it on; answers files must set `multilib = true` themselves. chwd drops
`lib32-*` from its profiles when multilib is off (its own check), but still installs
xf86-video-amdgpu/-vesa, xf86-input-vmmouse and the X11 virtualbox-guest-utils: right after
chwd they are removed (with the X server they pulled) and the VirtualBox tools swapped for
`-nox`. X11 client libraries (libx11) stay: Wayland programs link them. **Rejected**:
`IgnorePkg` (pacman --noconfirm installs ignored targets anyway) and leaving chwd off.

## 2026-12-01 Private PKGBUILDs as a paru repository

**Context**: picking the user's private PKGBUILDs should leave paru with a local
repository of them (the todo's default path: `XDG_DOCUMENTS/repos/pkgbuilds/private`).
**Decision** (user): clone software-and-services itself, as a real checkout, to
`~/<documents>/repos/software-and-services` and point a `[private]` paru.conf section
(`Path`, `Depth = 2` as in the user's own paru.conf) at its `PKGBUILDs/private`. All
PKGBUILD and config clones moved there from `~/.cache/cachyinstall`, so there's one
checkout to `git pull`. The folder is an answer (`repos_dir`), following the documents
folder's name by default. The TUI asks once before the first private item. The section
goes to the user's paru.conf when their paru config is picked (paru reads only one file).
**Rejected**: copying `PKGBUILDs/private` out of the clone (no git history to pull) and a
separate pkgbuilds repository (doesn't exist).

## 2026-12-01 Strictly typed catalog categories

**Context**: the catalog had generic categories (`apps`, and the user's `g-*` groups by
origin) that mixed editors, bars and games. **Decision**: every item sits in a category
naming what it is (editors, bars, terminals, launchers, polkit agents...), one per
desktop for desktop-specific pieces, with shared Wayland pieces and graphics drivers
apart. The user's own programs and PKGBUILDs go where they belong (abar in Bars, tgrs
in Social), each config right under its program; configs of one-choice categories
(greeters) sit in a `<category>-config` category after it, since a one-choice category
can't hold a second pick. Picks are per category, so answers files that name old ids
(`g-cli/helix`) fail validation and say which item is unknown. **Rejected**: aliases
for the old ids: answers files from older versions need their `selected` ids updated.

## 2026-12-01 btrfs root

The user picked CachyOS Calamares' layout: subvolumes `@` `/`, `@home`, `@root`, `@srv`,
`@cache` (/var/cache), `@log` (/var/log), mounted `noatime,compress=zstd`, with every
bootloader. No `@tmp`: /tmp is a tmpfs here. The kernel gets `rootflags=subvol=/@`
(GRUB's own detection adds the same). Single device only; multi-device stays bcachefs's.
Initramfs: the systemd hooks, as for ext4/XFS.

## 2026-12-01 ZFS root

The user picked CachyOS Calamares' layout: pool `zpcachyos` (ashift=12, autotrim,
posixacl, xattr=sa, relatime, zstd), `ROOT` and `ROOT/cos` unmounted, `ROOT/cos/root` as
/ (canmount=noauto, the pool's bootfs), `home`, `varcache`, `varlog`. The zfs module
package is installed for every kernel (kernels without one are refused), with the
udev-based `zfs` hook (no fsck). Boots with systemd-boot (sdboot-manage writes `zfs=`
itself) or Limine (`zfs=` written by the installer); GRUB is refused, its ZFS support
lags OpenZFS's pool features. No ZFS encryption and no swap file (swap on a zvol can
deadlock). The live system's host id is generated before the pool is made and copied
with zpool.cache, so the new system imports the pool as its own; the pool is exported at
the end.

## 2026-12-01 Package lookups

`i` (dependencies) and `f` (find any package) run `pacman -Si` / `pacman -Ss` and the
AUR's RPC v5 through `curl`, which the live ISO has: no HTTP crate for two GET requests.
Runs block the TUI for the second they take (a status line says so). The live system
has no sync databases until something syncs them, so the first lookup runs `pacman -Sy`.
AUR searches show the 100 most popular results. Picks go to `packages.extra` and the new
`packages.extra_aur` (which needs an AUR helper item).

## 2026-12-01 Fitting copied configs

Configs from software-and-services name the author's monitors, home and identity. Rules
in the catalog (literal `from` -> `to` with placeholders) rather than a templating step in
the dotfiles repository: the repository stays usable as-is on the author's machine, and
the catalog knows which files it copies. All rules of a file apply in one pass so swapped
monitor names don't collide. Monitors come from `/sys/class/drm` (connected connectors,
first listed mode is the preferred one); a rule needing a monitor that isn't there is
skipped, leaving a rule for a missing output, which compositors ignore. Identity rules
only apply to another user: the owner keeps their name and e-mail. Whatever rules can't
fit, the user edits before the install (`c` on the packages page).

## 2026-12-02 Environment variables in pam_env too

**Context**: with nushell as the default login shell and tuigreet starting a shell, the
environment.d-only setup left logins without `~/.local/bin` on `PATH` (only systemd user
units read environment.d); nushell doesn't read `/etc/profile.d` either.
**Decision** (user, replacing the environment.d-only decision): each variable is also
appended to `/etc/security/pam_env.conf` as `KEY DEFAULT="value"`, which every PAM login
applies whatever the shell. `$HOME` becomes `@{HOME}`; `$PATH` becomes Arch's default path,
since the login's own PATH isn't set when pam_env runs (expanding it would leave PATH
without `/usr/bin`). environment.d keeps the same lines for systemd user units. Arch's
`/etc/profile` only appends missing paths, so bash and zsh login shells keep `~/.local/bin`
(verified in a VM, as was nushell through tuigreet). Defaults add `GDK_DEBUG=portals` (GTK 4) and
`GTK_USE_PORTAL=1` (GTK 3, Firefox); legacy ones that are defaults now (MOZ_ENABLE_WAYLAND,
QT_QPA_PLATFORM, ELECTRON_OZONE_PLATFORM_HINT, SDL_VIDEODRIVER) are not set.

## 2026-12-02 Format menus for every filesystem

**Context**: ext4, XFS and btrfs only took free-form `mkfs` arguments; ZFS took nothing.
**Decision** (user: menus for all four, like bcachefs's): a `mkfs` module with typed
options per filesystem, each offered value checked against a list the real tools accept
(verified with `mkfs.*` on an image file). Unset options keep the tool's default; extra
arguments stay for anything else. XFS's `reflink`, `bigtime` and `rmapbt` are passed
explicitly (on), so the result doesn't depend on the xfsprogs version. btrfs compression
is a mount option, so it lives with the format options; ZFS keeps CachyOS's pool layout
and only its properties (ashift, compression, recordsize, atime) are editable.

## 2026-12-03 iwd as the Wi-Fi backend

**Context**: wpa_supplicant was ticked as NetworkManager's Wi-Fi backend and iwd was an
unticked alternative.
**Decision** (user: prefer iwd): iwd is ticked and wpa_supplicant is drawn under it,
unticked. Arch's networkmanager depends on wpa_supplicant, so it stays installed; it just
isn't used. NetworkManager only talks to iwd with `wifi.backend=iwd`, so a package-less
`networkmanager-iwd` item (requires networkmanager and iwd, ticked) writes
`/etc/NetworkManager/conf.d/wifi_backend.conf`, as the Arch wiki describes. iwd.service is
not enabled: NetworkManager starts iwd through D-Bus activation, and an enabled iwd
next to it would only matter for iwd without NetworkManager. iwd's own network
configuration stays off (its default), so NetworkManager keeps DHCP and DNS.

---

## 2026-12-05 The target architecture, from the rust template

### Layers and crate rules

**Decision** (the user, through the QA selector): cachyinstall follows the rust template's
layers (ARCHITECTURE.md §1.1): `libcachyinstall` holds the domain and the use cases
together (one frontend shares them, so a separate use-case crate would add nothing yet);
the look is the design system `cachyinstall-tui-ui`. The crate rules are
[CRATES.md](../crates/README.md), checked by the template's `scripts/check_crates.py`; the crates
stay at the repository root and keep their names. **Why**: the frontends only read input
and draw, so behaviour is the same everywhere and tested without a UI; the compiler
enforces the boundaries. **Alternatives**: moving every crate into `crates/` (path churn
for CI and packaging), a use-case crate in every repository (busywork for one frontend).
**Cost**: the refactor in ARCHITECTURE.md §0.

### UI: design system, screens as state + view model + view

**Decision** (the user): the UI's look lives in its own design system crate (tokens, atoms,
molecules; plain values, no domain), and each screen is state, a pure view model and a pure
view; widgets are props and render (ARCHITECTURE.md §4.1). **Why**: what a screen says is
tested without a terminal, its layout from a view model built by hand; the look is set in
one place. **Alternatives**: a design-system module inside the frontend (nothing stops
domain types leaking in), draw functions reading state directly (every test through the
screen).

### Fakes at ports, no mock library

**Decision**: what tests can't use for real (time, input, a terminal, a service) sits behind
a port with a hand-written fake (ARCHITECTURE.md §7.7). **Why**: mocks pin how code works
inside and break on every refactor; fakes are asserted on results.

### Questions through the QA selector, up front

**Decision** (the user): agents ask every open question before a job, in the question
selector, each option with its pros and cons, the recommended one first (AGENTS.md rule
9); a point enters the docs only once agreed there (rule 12). **Why**: the user decides
what matters once, with the trade-offs in view, instead of finding a guess in the code.

### Dependabot: one grouped pull request

**Decision** (the user): dependabot groups every Cargo update, majors included, into one
weekly pull request, and every GitHub Actions update into another. **Why**: one pull
request a week to review, and the lockfile moves as a whole. **Alternatives**: majors in
pull requests of their own (more pull requests). **Cost**: a major that breaks the build
holds the whole group until it's fixed in that pull request.

### The design system: what it holds

**Decision** (2026-12-06): `cachyinstall-tui-ui` holds the theme (five colours as `Tone`s,
the highlight and the three bars), the atoms every page shares (the titled block, centred
and overlay areas, truncation and word wrapping, the `[x]`/`(*)`/step markers, the
one-line hint, status, prompt, key bar and key–value row) and the molecules built from
them (title bar, menu, form row, dialog, text view, list popup, grid, with the grid's
column count). What the rows say (catalog tags, the summary's facts, log line colours by
their prefix) stays in the binary: it reads installer types. **Why**: the template's
design-system layer (ARCHITECTURE.md §4.1), with nothing of the installer in it.
**Alternatives**: a molecule per page (the packages panes, the progress page): they would
take the catalog's or the runner's types, or a copy of them.

### The TUI's loop over two ports

**Decision** (2026-12-06): `ui::run` drives the wizard through two ports. `Terminal`:
its width, drawing, a key within a timeout, and handing the plain terminal to a program.
`System`: the network's state, a foreground program (nmtui, cfdisk then `udevadm
settle`, an editor), the disks, package lookups, staging a config, the editor to use,
the install in the background and its reports. The loop keeps the old order (width, draw,
install reports, key, request) and the demo's choices (no nmtui, no cfdisk); printing the
plan and rebooting happen after the terminal is restored, in `app/tui`. The wizard keeps
crossterm's `KeyEvent` as its input: it is the frontend's toolkit, and a key type of its
own would only copy it. **Why**: the template's TUI architecture (ARCHITECTURE.md §4.1,
§7.7): the loop is tested with fakes, without a terminal, processes or waiting.
**Alternatives**: a port per outside program (seven traits for one loop); the demo's
canned lookups behind the port instead of in `Session` (they are what the demo is).


---

## 2026-12-08 Default `gigas-aur` PKGBUILD repositories in paru

**Decision** (the user, through the QA selector): replace top-level `[private_repo]`
(local `software-and-services/PKGBUILDs/private` checkout + `ConfirmPrivate` TUI popup)
with item-level `paru_repos` (`name`, `url`, optional `path`, `skip_review`) and a
default-on `aur-helper/gigas-aur` item requiring `aur-helper/paru`. It registers
`[gigas-aur]` (`Path = aur`) and `[gigas-private]` (`Path = private`) pointing at
`https://github.com/Gigas002/gigas-aur.git` with `SkipReview` in `/etc/paru.conf` (and in
`~/.config/paru/paru.conf` after dotfiles if `aur-helper/paru-config` is picked), syncs
with `paru -Sy --noconfirm --pkgbuilds` before AUR builds, and keeps the public AUR
enabled as a fallback (no `Mode = rp`). The 9 private PKGBUILD items in `default.toml`
now point at `Gigas002/gigas-aur` (`private/...`). **Why**: PKGBUILDs moved out of
`software-and-services` into `gigas-aur`; paru manages remote `Url =` repos directly via
`-Sy --pkgbuilds` without cluttering `~/<repos>`, and making it a toggleable default-on
catalog item under `paru` keeps it visible and opt-out in the TUI and answers files.
**Alternatives**: local checkout under `~/<repos>/gigas-aur`, setting `Mode = rp` (breaks
catalog/extra AUR packages absent from `gigas-aur`), or an untoggleable automatic hook on
`paru`.

---

## 2026-12-08 Pinned Gigas002 packages and `mitos` in the built-in catalog

**Decision** (the user, through the QA selector):
- Add `editors/mitos` (off by default, `helix` stays default) as a `gigas-aur` `private/mitos` PKGBUILD.
- Add `portals/xdg-desktop-portal-gigas` (`+ -git`) and pinned release items alongside `-git` for all Gigas002 packages (`abar`, `alacritty-kitty`, `calendar-tui`, `diskonaut-ng`, `gaki`, `imgvwr`, `lootrs`, `netman`, `notred`, `pavuc`, `poshanka`, `ratgreet`, `scanmem-rs`, `sruman`, `tgrs`, `tofi-rs`, `trayd`, `wau`) plus `desktop-utils/{wayshot,waysip}-experimental{,-git}`.
- Point per-program `*-config` items at the pinned release rather than `-git`, and keep `private/*` items using `pkgbuilds = [{ repo = "https://github.com/Gigas002/gigas-aur.git", path = "private/..." }]` so they work even without `paru`/`gigas-aur`.

---

## 2026-12-15 bcachefs 1.40 format options

**Decision** (the user, through the QA selector): expose all three 1.40-relevant format
options: `journal_replicas` (new in 1.40), a per-device `failure_domain` (in 1.39 already,
not exposed until now) and erasure coding checked by 1.40's rules. **Source**:
bcachefs-tools v1.40.1, `Changelog.mdwn` and `fs/opts.rs`; the stripe rule ("at least
redundancy + 2 domains", redundancy = `data_replicas - 1`) and the domain count (a device
without a domain counts on its own) from `fs/data/ec/head.rs` and
`fs/alloc/disk_groups.rs`. Failure domains are names of at most 32 bytes
(`FailureDomain::SIZE`); the installer limits them to label characters so they never need
quoting. `journal_replicas` is only passed when set, so the 1.39 tools still format with
the defaults. Erasure coding without `data_replicas` of 2-4 is refused: it has no parity
and would do nothing. **Not exposed**: `writeback_bytes_in_flight` and
`writeback_ios_in_flight` (runtime writeback limits, not format choices) and
`ec_max_data_blocks` (reachable through extra arguments).

---

## 2026-12-15 The paru fork, and `--useask` for PKGBUILD builds

**Decision** (the user, through the QA selector): the Gigas002/paru fork is an add-on
under paru (`paru-fork`, `paru-fork-git`, off), built from gigas-aur's `private/` PKGBUILDs
after the install, while the install still bootstraps with CachyOS's paru. **Chosen**:
`paru -Bi` gets `--useask`. paru-git conflicts with paru, and with `--noconfirm` alone
pacman answers "remove paru?" with its default, no, so the build would fail; `--useask`
makes paru pass pacman `--ask` for conflicts it listed (paru's own install.rs
`set_conflict_ask`). Only the PKGBUILD builds get it: they are what the user picked by
hand. **Alternatives**: no -git variant; installing the fork instead of the repository
paru (no helper to build it with).

---

## 2026-12-15 gigas-aur packages go by name, and need the gigas-aur repos

**Decision** (the user, through the QA selector): packages in gigas-aur's `aur/` are
installed by name (`aur = [...]`) and resolved by paru through the default-on
`aur-helper/gigas-aur` item, like the other Gigas002 packages; only `private/` packages
and the source-built kernels stay `pkgbuilds`. This replaces, for the moved packages, the
2026-12-08 choice to keep them as `private/` PKGBUILDs: they left `private/`, so those
paths were broken. Every item whose package only gigas-aur has (not on the AUR, or the
AUR's package of that name is another program: mitos is a genome annotator there,
concord-git a Discord C library, thorium-browser-bin another upstream, waycast and
wayfreeze other tools) requires `aur-helper/gigas-aur`; a test lists them. **Why**: an
unpicked gigas-aur repo otherwise means a failed build, or a different program under the
same name. **Checked**: names against the AUR RPC on 2026-12-15, and every `pkgbuilds`
path against a gigas-aur checkout.

---

## 2026-12-17 zswap + swap file by default, and zswap's settings

**Decision** (the user, through the QA selector): the default swap is zswap + swap file;
on a root that can't hold one (bcachefs, ZFS) it is zswap + swap partition. The answers'
`swap.mode` is optional: unset means that default, resolved against the filesystem
(`Swap::mode`), so changing the filesystem moves the default along and an answers file
without a mode stays valid on every filesystem. zswap's compressor, `max_pool_percent`,
`shrinker_enabled` and `accept_threshold_percent` are editable and always written to the
kernel command line, with CachyOS's kernel defaults (zstd, 20, Y, 90). **Chosen** (mine):
the compressors offered are the ones built into CachyOS's kernels (zstd, lz4, lzo-rle,
lzo): zswap starts before modules load, and lz4hc, 842 and deflate are modules there.
**Alternatives**: a fixed default that the Summary flags on bcachefs (an invalid default
install); changing the default filesystem.

## 2026-12-21 Quick gate per commit, all gates before a push

**Decision**: every commit passes `scripts/gates.sh quick` (formatting, clippy and tests at
the default level); the full `scripts/gates.sh` runs once, before a push and before an
agent reports a job done (AGENTS.md rule 1, ARCHITECTURE.md §11). **Why**: the full run
builds clippy and the tests three times, too slow for small commits; the quick gate still
keeps each commit building and passing its tests, so commits can be cherry-picked and
bisected. **Alternatives**: the full gates on every commit (slow, and it pushes towards
bigger commits); only `cargo check` and fmt per commit (a commit with a failing test can
land). **Cost**: a failure at another feature level, in the docs or in `cargo deny` shows
up at the end of a job instead of at the commit that caused it.

## 2026-12-21 `cargo update` at the start of every job

**Decision**: every job starts with `cargo update`; a changed `Cargo.lock` passes the quick
gate and is committed on its own, `chore: bump deps`, before any other change (AGENTS.md
rule 7, WORKFLOW.md phase 0). **Why**: the work is built and tested against current
dependencies, and the bump can be cherry-picked or reverted apart from the work.
**Alternatives**: updating once before a push (the work was tested against stale
dependencies; a break shows up late); folding the lock into the first change (unrelated
churn in that commit). **Cost**: one more commit in most jobs.

## 2026-12-21 Manual upgrades weighed, never silent

**Decision**: after `cargo update`, agents check what it could not apply (new majors) and
new APIs of updated crates; each that would improve the project goes to the user in the QA
selector with its pros, cons and price, and is done only if picked (AGENTS.md rule 7,
WORKFLOW.md phase 0). **Why**: a major upgrade can remove code or speed things up, but it
can also break an interface or raise the MSRV; the user decides with the trade-off in
front of them. **Alternatives**: waiting for dependabot's weekly pull request (no
assessment of what the upgrade buys); upgrading majors without asking (surprise breakage).
**Cost**: one more question in jobs where an upgrade is worth it.

## 2026-12-21 Smallest commits, one changelog commit per job

**Decision**: each commit is the smallest change that stands on its own (builds, passes the
quick gate, carries its tests and the docs it makes true); CHANGELOG lines are written
together in one `docs: update changelog` commit before a push (AGENTS.md rule 2,
WORKFLOW.md § Commits). **Why**: small commits can be cherry-picked onto other branches and
reverted alone; a CHANGELOG line in each commit makes nearly every cherry-pick conflict on
`CHANGELOG.md`. **Alternatives**: the changelog line in each commit (complete commits, but
conflicting cherry-picks); tests, code and docs in separate commits (a fix could be picked
without its regression test, and a test-only commit fails on its own). **Cost**: a
cherry-picked change needs its changelog line picked or written by hand.

## 2026-12-21 The user picks the branch

**Decision**: agents always ask, in the QA selector, which branch a change goes into (a new
branch, the current one, or another), even when nothing else is open (AGENTS.md rule 9).
**Why**: where a change lands (a pull request, a release branch, straight onto the default
branch) is the user's decision, and a wrong guess means moving commits around.
**Alternatives**: always a new `feat/`/`fix/` branch (wrong when the user works on one
branch, or wants the change on an existing one). **Cost**: one question in every job.

## 2026-12-21 Skills in `.agents/skills`, linked for Claude Code

**Decision**: the skills live in `.agents/skills/`, which Codex and Antigravity read; the
symbolic link `.claude/skills` points there for Claude Code, which reads only
`.claude/skills/`. **Why**: one copy of each skill for every agent; the vendor-neutral path
is read by two of the three without help. **Alternatives**: a copy per agent (they drift
apart); `.claude/skills` as the real directory and `.agents/skills` as the link (the same,
with the link on the side of the agents that read the shared path). **Cost**: a Windows
clone without symbolic links enabled (`core.symlinks`) gets a text file instead of the
link, and Claude Code finds no skills there.

## 2026-12-21 One `AGENTS.md` for every coding agent

**Decision**: `AGENTS.md` holds the instructions for every agent, with a table of what
each one reads, where its skills are and which tool is its QA selector (Claude Code
`AskUserQuestion`, Codex `request_user_input`, Antigravity `ask_question`), and how to
ask without one. `CLAUDE.md` only imports it (`@AGENTS.md`), because Claude Code reads
`AGENTS.md` itself only when there is no `CLAUDE.md`. **Why**: Codex, Antigravity and most
other agents read `AGENTS.md`; one file means no two agents follow different rules
(AGENTS.md rule 12). Procedures stay in `docs/agents/` and the skills, so `AGENTS.md`
stays short, well under Codex's 32 KiB and Antigravity's 24 KB per-file limits.
**Alternatives**: a file per agent (`CLAUDE.md`, `GEMINI.md`, ...) with copied rules
(they drift apart); a symbolic link `CLAUDE.md` → `AGENTS.md` (no place for lines only
Claude Code needs, and Claude Code's editing tools refuse to write through it).

## 2026-12-21 Crates in `crates/`

**Decision**: the crates sit in `crates/`, each in the folder of its name, as in the
template; they were at the repository root. **Why**: the user asked for it: the root keeps
the workspace, docs and scripts apart from the crates, and the layout matches the
template's other projects. **Alternatives**: the crates at the root (the old layout).

## 2026-12-21 `libcachyinstall` is `cachyinstall-core`

**Decision**: the domain crate is `cachyinstall-core` (folder `crates/cachyinstall-core`,
Rust path `cachyinstall_core`), the template's name for it, instead of `libcachyinstall`.
**Why**: the user chose the template's names for this project. `libcachyinstall` was never
on crates.io, so nothing is left behind. **Alternatives**: keep `libcachyinstall` (no
rename for dependents, but unlike the template).

## 2026-12-21 crates.io publishing off for now

**Decision**: `deploy.yml`'s crates.io job is commented out; a tag makes the GitHub
release only. **Why**: the user stopped crates.io publishing until they decide what
happens there to the renamed crates. **Alternatives**: keep publishing (it would publish
the new names before that decision).

## 2026-12-21 The crate rules in `crates/README.md`

**Decision**: the crate rules (the graph, what each crate may depend on, who owns what)
moved from `docs/CRATES.md` to `crates/README.md`, where the template keeps them.
**Why**: the user asked for a README at the `crates/` level, as in the way* projects; the
rules are what that README says, so one file holds them. **Alternatives**: keep
`docs/CRATES.md` and add a short `crates/README.md` pointing to it (two files to keep in
step).

## 2026-12-22 Requirements name the major only

**Decision** (the user): dependency requirements in the `Cargo.toml` files name the major
only: `"1.2.3"` and `"1.2"` become `"1"`; before 1.0 the minor (`"0.32"`); `0.0.z`
requirements and those with an operator (`=`, `~`, ranges) are unchanged. **Why**: the
user's choice: an update within a major changes only `Cargo.lock`, which keeps the exact
versions; the manifests change for a new major. **Alternatives**: full `x.y.z`
requirements (every update edits the manifests). **Cost**: the manifests no longer state
the lowest version the code works with; a minimal-versions resolution could pick a release
without an API the code uses.

## 2026-12-22 A picked keyring unlocks at login

**Decision** (the user): a `keyring/oo7` item (off), and picking oo7 or gnome-keyring
adds its PAM module (`pam_oo7.so`, `pam_gnome_keyring.so`) to `/etc/pam.d/login` and
`/etc/pam.d/greetd` (`auth optional`, `session optional … auto_start`, `password
optional`) and to `/etc/pam.d/passwd` (`password optional`), and enables its user unit
globally (`oo7-daemon.service`, `gnome-keyring-daemon.socket`). oo7 conflicts with
gnome-keyring. **Why**: the user's choice: the keyring unlocks with the login password
on the console and greetd greeters, follows `passwd` changes, and runs for every user;
oo7 ships no D-Bus activation file for `org.freedesktop.secrets`, so its unit has to be
enabled; both serve that name, so only one can be picked. The lines go at the ends of
the files (the ends of their stacks, after `pam_systemd` made `XDG_RUNTIME_DIR`); files
that already name the module and missing files are left alone. **Alternatives**: the
item only (the keyring asks for its own password); `system-local-login` (also read by
other services). **Cost**: gdm, Plasma Login Manager and cosmic-greeter keep their own
PAM files (GNOME's and Plasma's already unlock their keyrings).

## 2026-12-23 Catalog cleanup (`comfyui`, `fuzzylite-git`) and `gameconqueror-rs`

**Decision** (the user, through the QA selector):
- Remove `ai/comfyui` (the only diffusion / image-generation AUR package in the catalog,
  flagged unsafe by Verified AUR `https://vaur.butterfly.so/`) and drop "image generation,"
  from the AI category description.
- Remove `gaming/fuzzylite-git` (leaving `gaming/vcmi`).
- Add `gaming/gameconqueror-rs` and `gaming/gameconqueror-rs-git` (off by default), both
  requiring `aur-helper/gigas-aur` (listed in `GIGAS_AUR_ONLY`), matching the
  `gigas-aur` split that separated `gameconqueror-rs` (TUI) from `scanmem-rs` (CLI).
- Update `gaming/scanmem-rs` and `gaming/scanmem-rs-git` descriptions to CLI-only and
  declare conflicts between official `gaming/scanmem` and all four Rust items
  (`scanmem-rs`, `scanmem-rs-git`, `gameconqueror-rs`, `gameconqueror-rs-git`), while
  allowing `scanmem-rs` and `gameconqueror-rs` to coexist.

**Why**: keeps unverified/unsafe AUR packages out of the default catalog, drops a
redundant AUR dependency item, and reflects the split packages in `gigas-aur` without
allowing pacman file conflicts against official `scanmem`. **Alternatives**: auditing
every public AUR item against vaur in the same change; leaving `gameconqueror-rs-git`
without the `gigas-aur` requirement or skipping conflicts with `gaming/scanmem`.

## 2026-12-28 bootvine as a boot splash

**Decision** (the user, through the QA selector): a `plymouth/bootvine` item (off) that
enables `bootvine.service` and `bootvine-shutdown.service`, and adds the package's
`sd-bootvine` hook right after `systemd` in mkinitcpio's `HOOKS`. It conflicts with
`plymouth/plymouth`. **Why**: the package enables nothing itself; the hook shows the boot
from the initramfs on; both programs draw on the boot console. **Alternatives**: the
units only (the initramfs stage never shows); the package only (does nothing until set up
by hand); allowing both (untested). **Cost**: bcachefs and ZFS use the udev initramfs,
which the hook can't work in, so there bootvine starts once the root is mounted.
