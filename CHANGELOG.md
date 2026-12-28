# Changelog

All notable changes to this project will be documented in this file.

## [Unreleased]

### Added

- Boot splash: `plymouth/bootvine` (live tree of systemd jobs at boot and shutdown), which enables its units, adds the `sd-bootvine` initramfs hook on ext4, XFS and btrfs, and conflicts with `plymouth/plymouth`

## [0.3.0] - 2026-12-24

### Added

- Gaming: `gaming/gameconqueror-rs` and `gaming/gameconqueror-rs-git` (requiring `aur-helper/gigas-aur`) as separate TUI packages alongside `scanmem-rs`
- Gaming: `gaming/rrmj`, `gaming/rrmj-bevy`, and `gaming/rrmj-git` (requiring `aur-helper/gigas-aur`)
- Gaming: `gaming/cheevo` and `gaming/cheevo-git` (requiring `aur-helper/gigas-aur`), plus `gaming/gaki-config` and `gaming/sruman-config` from `software-and-services`
- Polkit agents: `polkit-agents/askr`, `polkit-agents/askr-git` (requiring `aur-helper/gigas-aur`), and `polkit-agents/askr-config` (`hyprland-session.target.wants/` user units)
- Social: `social/tgrs-egui`, `social/tgrs-gpui`, `social/tgrs-rune`, and `social/tgrs-xilem` alongside `tgrs` and `tgrs-git`, with `social/tgrs-config` accepting any variant
- Media: `media/isocast` and `media/isocast-bin` alongside `obs-studio` (requiring `aur-helper/gigas-aur`)
- Search: `search/jaq` (Rust `jq` clone)

### Changed

- Gaming: `gaming/scanmem-rs` and `gaming/scanmem-rs-git` are now described as CLI-only, and official `gaming/scanmem` conflicts with `scanmem-rs`, `scanmem-rs-git`, `gameconqueror-rs`, and `gameconqueror-rs-git`
- Hyprland & user units: dropped the removed `HOME/.config/systemd/user/hyprland-session.target` from `hyprland/hyprland-config` (shipped by Hyprland 0.57+), wired `hyprland-session.target.wants/` symlinks into `askr-config`, `hypridle-config`, `hyprpaper-config`, `notred-config`, `poshanka-config`, and `trayd-config`, and dropped the stale local-path rewrite from `aur-helper/paru-config`

### Fixed

- Dotfile copying and staging now preserve symlinks (`cp -rPT` and `symlink_metadata`) instead of dereferencing or failing on systemd `.wants/` symlinks targeting not-yet-installed `/usr/lib/systemd/user/` units

### Removed

- AI: removed `ai/comfyui` (flagged unsafe by Verified AUR)
- Gaming: removed `gaming/fuzzylite-git` (`gaming/vcmi` stays)

## [0.2.0] - 2026-12-22

### Added

- AI category: removed obsolete `gemini-cli`, displayed `openai-codex` as `codex (openai-codex)`, and added `comfyui` (AUR), `airi` (`airi-bin`, AUR), and local STT/TTS items (`whisper-cpp`, `piper-tts`, `espeak-ng`)
- Per-program configs: `editors/mitos-config`, `desktop-utils/waysip-config`, separate `file-managers/yazi-plugins` (`package.toml` + `ya pkg install`) alongside `file-managers/yazi-config`, and per-component Hyprland configs (`hyprpaper-config`, `hyprlock-config`, `hypridle-config`, `hyprland-qt-support-config`, `xdg-desktop-portal-hyprland-config`)
- Catalog items now support symmetric `conflicts` (mutually exclusive peers; the TUI swaps them on toggle and shows conflicts in details, while answer validation rejects selecting both) and `requires_any` (alternative requirement groups, so a config item works with either the release or `-git` variant); PKGBUILD-based AUR helpers build via `makepkg` before `paru_repos` and AUR packages

- The Gigas002 paru fork as an add-on under paru: `aur-helper/paru-fork` and `paru-fork-git`, built from gigas-aur's `private/paru` and `private/paru-git` over CachyOS's paru (off by default); paru now builds PKGBUILDs with `--useask` so a conflicting build (paru-git) replaces the installed package
- An "AI" category: coding agents (claude-code, on by default and moved from Devtools; opencode, openai-codex, gemini-cli, antigravity-cli) and local models (ollama with its service and its CUDA, ROCm and Vulkan backends under it, llama-cpp, python-huggingface-hub)
- Keyring: `keyring/oo7` (oo7-daemon, the Secret Service in Rust; conflicts with gnome-keyring). Picking oo7 or gnome-keyring now also unlocks it at login (its PAM module in `/etc/pam.d/login`, `greetd` and `passwd`) and enables its user unit for every user (`oo7-daemon.service`, `gnome-keyring-daemon.socket`)
- bcachefs 1.40 format options: `journal_replicas` (Filesystem page, `[bcachefs] journal_replicas`) and a failure domain per device (`failure_domain` on disk members), passed to `bcachefs format` only when set

### Changed

- The crates moved into `crates/`, each in the folder of its name.
- **Breaking**: `libcachyinstall` is now `cachyinstall-core` (Rust path
  `cachyinstall_core`); depend on `cachyinstall-core` instead.
- Tags no longer publish to crates.io for now: a release is on GitHub only.
- Swap defaults to zswap + swap file (zswap + swap partition on bcachefs and ZFS, which hold no swap files) instead of zram; zswap's compressor, max pool percent, shrinker and accept threshold are editable on the Filesystem page and in answers files (`zswap_*`)
- Packages page: the `a` hotkey (all / none in a category) is gone
- Theming: `qt6ct-kde` conflicts with `qt6ct` (picking one unpicks the other) instead of sitting under it, and the qt6ct config works with either
- `aur-helper/paru-fork` is now a mutually exclusive peer of `aur-helper/paru` (built with `makepkg` before `paru_repos` and AUR packages); `paru-fork-git` was removed, and `gigas-aur` / `paru-config` work with either
- `-git` and non-`-git` package pairs (and variant families like `alacritty`/`alacritty-kitty`/`alacritty-kitty-git`, `concord*`, `wayshot-ng*`, `ladybird*`, `bald`/`bald-bin`, `libreoffice-*`) now conflict cleanly, `alacritty-kitty` is no longer drawn as a sub-item of `alacritty`, and shared config items accept any variant
- Moved `makepkg-config` from Devtools to Package management (`packaging/makepkg-config`)
- Locale page: `LC_ALL` displays `none` (instead of `same as language`) when unset, since setting `LC_ALL` overrides every other locale category
- Summary page: problems are pinned at the top above the facts (so long package lists never clip them), facts scroll with `PgUp`/`PgDn`/`J`/`K`, and activating Install or View plan while problems exist opens a popup listing them

- gigas-aur packages that aren't on the AUR, or whose AUR namesake is another program (mitos, concord-git, thorium-browser-bin, waycast, wayfreeze), require the gigas-aur PKGBUILD repos: picking one picks them, and unpicking the repos unpicks them, instead of a failed or wrong build
- Packages that moved in gigas-aur go by their current names through paru: mitos, tgrs and tgrs-git (were PKGBUILDs in `private/`), concord (was concord-client), dwproton-bin (was dwproton-slim-bin); the bcachefs kernels build from `aur/`. New: mitos-git, concord-git, concord-streaming(-git), carboxyl, steam-frozen, ladybird and ladybird-git (next to ladybird-bin), and gigas-aur's thorium-browser-bin next to the AUR's Thorium builds
- Portals: an xdg-desktop-portal-gigas config item (its config.toml and portal scripts from software-and-services) replaces xdg-desktop-portal-termfilechooser and its config
- Desktop utilities: the way-family from gigas-aur (wayshot-ng, waysip-ng, waypicker, wayfreeze, waycast, each with -git and, but for waysip-ng, -kwin and -kwin-git) replaces wayshot, waysip and the wayshot/waysip -experimental forks; each requires the gigas-aur PKGBUILD repos, and the wayshot config now sits under wayshot-ng
- Erasure coding is checked the way bcachefs 1.40 does it: `data_replicas` 2-4 (1-3 parity blocks) on at least `data_replicas + 1` devices in distinct failure domains, instead of "3 devices"

## [0.1.0] - 2026-12-08

### Added

- Kernel and system tuning on the Boot page: `pcie_aspm=off` in the default parameters, `amd_pstate=guided` on AMD CPUs (`[boot] amd_pstate`), a "No CPU mitigations" toggle (`mitigations_off`, off), `kernel.split_lock_mitigate = 0` by default (`split_lock_mitigate`), and journald's size limit at 500M (`journal_max_use`; cachyos-settings sets 50M). zram now also sets `zswap.enabled=0`
- `D` on the Packages page installs the highlighted item as a dependency (`[packages] asdeps`): its packages are marked with `pacman -D --asdeps` once everything is installed and built
- Locked catalog items (`locked`): always installed, drawn ticked and greyed (`[#] ... always`), and can't be unpicked; bash in Shells is one, as base depends on it
- Install plan library: package catalog (CachyOS netinstall groups without GUI, plus own categories), answers with validation, hardware probing, bcachefs/ext4/xfs layouts, systemd-boot/limine/GRUB, real and demo runners
- `cachyinstall plan` prints the install plan as a bash script; `catalog show|check`; unattended installs with `--answers FILE --yes`; `--demo` and `--dry-run`; config file `~/.config/cachyinstall/config.toml`
- Interactive installer (TUI): welcome/network, locale, disks (erase or existing partitions, multi-device bcachefs), filesystem with every bcachefs format option, boot, package picker by category with search, user, summary with problems and the full plan, typed `yes` confirmation, progress with live log; F2 saves answers; `--demo` walks it all on fake hardware
- bcachefs installs check that every kernel has a bcachefs module right after the base system (a failed DKMS build stops the install there, not at mkinitcpio), rebuild it with fixes for known breakages of the released bcachefs-dkms (backported inode_state helpers on 6.18 LTS, the renamed Rust workqueue API on 7.3.6), and install the check as a pacman hook so kernel updates stay bootable
- Limine boots the first kernel picked (BOOT_ORDER in /etc/default/limine); it booted the LTS kernel by default
- GRUB also installs the removable fallback (EFI/BOOT/BOOTX64.EFI), like Calamares: without it, firmware that loses the NVRAM entry found nothing to boot
- Extra `mkfs.ext4` / `mkfs.xfs` arguments (`[ext4]` / `[xfs]` `extra_args`, and a field on the filesystem page); the label, the UUID and anything that looks like a device are refused
- A one-choice "Core utilities" category: uutils (CachyOS's `coreutils-uutils`, which replaces GNU coreutils system-wide; the default) or GNU coreutils
- Home folders: with xdg-user-dirs selected, the User page (and `[home_dirs]` in answers) picks which folders get created and their names (default desktop, downloads, documents, images and videos, lowercase); they are created at install, since its unit only runs in graphical sessions

- Catalog items can `require` other items: they are picked along with them, unpicking one unpicks what needs it, and an item that requires the one above is drawn under it
- A "Shells" category installs any number of shells (bash, fish, zsh, nushell, brush); the login shell is still one choice and installs its shell, which is added to /etc/shells when missing
- Per-program configs from software-and-services: an item under each program that has one (`└ helix config`), copied only when picked; the catalog gained `dotfiles_repo`, `dotfiles_root` and item `dotfiles`
- Kernels are checkboxes on the Boot page (linux-cachyos-gcc added), with nvidia-open and zfs module packages for every picked kernel (`[boot] modules`), and linux-cachyos-bcachefs / -nvidia built from their PKGBUILDs (catalog category `kernel-source`)
- Swap on the Filesystem page (`[swap]`): zram (default, cachyos-settings' file unless its size or compression change), zswap + a swap partition (at the end of an erased disk, or an existing one) or + /swapfile (ext4/XFS), a plain swap partition, or none; other modes turn zram off and set `zswap.enabled`
- An "NTFS driver" choice next to the filesystem tools: none, ntfs-3g (old, FUSE), ntfs3 (in the kernel since 5.15) or the new experimental in-kernel ntfs driver, each explained; it installs the matching tools and tells udisks which driver to use
- Environment variables for every session (User page, `environment` in answers), written to /etc/environment.d; `~/.local/bin` is on `PATH` by default
- Remote paru PKGBUILD repositories (`paru_repos` on catalog items): `aur-helper/gigas-aur` is on by default under `paru`, registering `[gigas-aur]` (`aur/`) and `[gigas-private]` (`private/`) from `Gigas002/gigas-aur` with `Url =` and `SkipReview` in `paru.conf` and running `paru -Sy --noconfirm --pkgbuilds` before AUR installs (with the public AUR kept as fallback); the 9 private PKGBUILD items now point to `Gigas002/gigas-aur`, replacing `private_repo` and the private-PKGBUILD confirmation popup
- "Use existing partitions" can partition a disk on the spot: a button runs cfdisk on the picked disk (not the one in use), then reads the partitions again and drops picks that are gone
- A category per desktop: Hyprland (only hypr-specific pieces), Sway, niri, KDE Plasma, COSMIC and GNOME, each with its config where there is one; shared pieces in "Portals" (xdg-desktop-portal and every backend, xdg-desktop-portal-gigas, termfilechooser), "Qt 6" (Wayland, SVG, image formats, FFmpeg multimedia, connectivity), "Xwayland" (the only X11 piece, and xwayland-satellite) and "Graphics" (Mesa, Vulkan, OpenCL)
- "Login screen" category: none (default), tuigreet, ratgreet, ReGreet (in cage), Plasma Login Manager, GDM or COSMIC's greeter; greetd greeters get /etc/greetd/config.toml written, with the tuigreet/ratgreet configs as checkboxes under their greeter
- Notifications category: poshanka (with notred, its history), mako, dunst and SwayNC, with the poshanka and notred configs
- Editors: terminal ones (helix with its config, mitos, nano, micro, vim, neovim, kakoune) and visual ones (VS Code's open build, zed with its config)
- Archivers (7zip, zip, unzip, unrar, ouch, unarchiver) and file managers (yazi with its config, its file-chooser portal, lf, nnn, ranger, dolphin, nautilus, thunar)
- Media (mpv with its config and its add-ons, imv, imgvwr, ImageMagick, libvips, libjxl, ffmpeg, OBS) and Codecs (GStreamer plugins, image format libraries)
- Theming (Kvantum, qt6ct with their configs, qt6ct-kde, nwg-look) and the Sweet themes as their own category
- Bars: waybar, ironbar, ashell, abar with its config, and trayd (tray) with its unit
- Terminals: foot, kitty, alacritty, alacritty-kitty (PKGBUILD from gigas-aur) with its config, ghostty, wezterm
- Pinned release items alongside `-git` for all Gigas002 tools (`abar`, `alacritty-kitty`, `calendar-tui`, `diskonaut-ng`, `gaki`, `imgvwr`, `lootrs`, `netman`, `notred`, `pavuc`, `poshanka`, `ratgreet`, `scanmem-rs`, `sruman`, `tgrs`, `tofi-rs`, `trayd`, `wau`, `wayshot-experimental`, `waysip-experimental`, `xdg-desktop-portal-gigas`), with per-program `*-config` items requiring the pinned release
- Process monitors: bottom with its config, htop, btop, glances (top is always there)
- Terminal utilities: prompts (starship with its config, oh-my-posh), multiplexers (zellij with its config, tmux), atuin, carapace, fetch tools, calendar-tui, diskonaut-ng; search and disk-usage tools in their own categories
- Social: Telegram (telegram-desktop, tgrs with its config, TDLib), Discord (discord, concord with its config, acheron, discordo)
- The fonts category is a plain "Fonts" category
- Downloaders: yt-dlp (with its JavaScript helper), gallery-dl with its config, aria2, wget
- Browsers: firefox with its profile settings, Thorium (beta channel only, as upstream ships it: generic, AVX-512, AVX2, AVX and SSE4.1 builds), Ladybird, carboxyl
- Launchers: tofi, tofi-rs with its config, rofi, wofi, fuzzel
- Desktop utilities: screenshots (wayshot with its config, waysip, grim, slurp, swappy), clipboard (wl-clipboard, cliphist), brightnessctl, playerctl, zenity
- netman (a TUI network applet) is in Network
- Languages: bun, Node.js, Deno, Python tools (pip, uv), Go, Rust with its cargo config
- Devtools: git with its config, gitui, github-cli, gitoxide, makepkg config, cargo tools, compilers caches, wild, typos, claude-code
- Keyring: gnome-keyring, KWallet, KeePassXC
- Power menus (wleave, wlogout) and wayout (turns outputs on and off) in Desktop utilities
- Polkit agents: hyprpolkitagent, polkit-gnome, KDE's, LXQt's, MATE's and soteria
- Screen lockers: hyprlock, swaylock, swaylock-effects, gtklock
- Idle daemons: hypridle, swayidle
- Audio: pavuc (TUI mixer), wiremix, pavucontrol
- Gaming: Steam (nolib32 or official), umu (nolib32 or official), CachyOS's gaming meta packages, Proton/Wine builds, gaki, lootrs and sruman, wau, gamemode, gamescope, MangoHud, vcmi with fuzzylite, dualsensectl, scanmem and scanmem-rs, SamRewritten
- No generic categories left: the last items went to Bluetooth (bluetui), Network (netcat, socat, s-nail), Filesystem (udisks2), Hardware (hwinfo), CachyOS (systemd-boot-manager, sysctl manager), Integration (logrotate), Devtools (bpf), Search and text (less) and a new Backup and copy (rsync, pv, fsarchiver)
- Single-choice categories can hold add-ons: an item requiring a choice of its own category is a checkbox under it (the tuigreet and ratgreet configs sit under their greeters; "Login screen configs" is gone)
- GNOME and COSMIC get an "everything" item like Plasma's plasma-meta: the `gnome` and `cosmic` package groups (pacman has no meta packages for them), and `gnome-extra` on top; `catalog check` accepts group names
- Document editors: LibreOffice (fresh or still), ONLYOFFICE, hunspell with US English dictionaries
- Media: VLC with all its plugins
- Devtools: cmake, boost, gdb, lldb, cargo-machete and the mold linker
- curl (Downloaders, ticked), rclone (Backup and copy) and winetricks (Gaming)
- "CPU scheduler" category: the sched_ext scheduler scx_loader starts at boot (scx_lavd by default; bpfland, cosmos, flash, p2dq, rusty, or the kernel's own only), written to /etc/scx_loader/config.toml. scx-scheds and scx-tools left CachyOS extras
- "Process priorities" category: ananicy-cpp (always installed by cachyos-settings) off by default, or enabled with CachyOS's rules
- "Graphics drivers" category: Auto (chwd, the default) or Manual, with AMD, AMD ROCm OpenCL, Intel, Intel before Broadwell, NVIDIA open (Turing+), NVIDIA 580 legacy (Maxwell to Volta), nouveau and Mesa OpenCL; NVIDIA items install their module package for every kernel (catalog `no_chwd`, `kernel_modules`). The Boot page offers the nvidia-580xx modules too. It replaces the Welcome page's chwd toggle (`drivers` in answers is gone) and the old Graphics category
- btrfs root filesystem: CachyOS's subvolumes (@, @home, @root, @srv, @cache, @log), zstd compression, `rootflags=subvol=/@`, extra `mkfs.btrfs` arguments (`[btrfs]`), and a swap file in its own `@swap` subvolume
- snapper on btrfs (Filesystem tools): snapshots of / with snap-pac's pre/post pacman snapshots and the timeline, plus limine-snapper-sync (Limine) or grub-btrfs (GRUB) to boot them; catalog items can be limited to `filesystems` and `bootloaders`, shown as "btrfs only"
- ZFS root filesystem: CachyOS's pool `zpcachyos` with ROOT/cos/{root,home,varcache,varlog}, the zfs module package of every kernel, the zfs initramfs hook; systemd-boot or Limine
- The Packages page starts with "Always installed": every package the installer adds whatever is picked (base system, kernels and headers, module packages, microcode, bootloader, filesystem tools), each with why, base packages a picked item replaces as left out, and catalog items they supersede drawn under them
- Catalog items say why they are on or off by default (`why`), what does their job when off (`superseded_by`, drawn under it) and whether they are worth it with a graphical session (`gui`, a GUI tag)
- Every built-in catalog item says why it is on or off by default; superseded ones sit under what replaces them (hwinfo under chwd, reflector under cachyos-rate-mirrors, iwd under wpa_supplicant, unrar under 7zip, VLC under mpv...), and graphical-session essentials (portals, Qt Wayland, Xwayland, GStreamer, Noto fonts, a polkit agent, gnome-keyring, wl-clipboard, udisks2) carry a GUI tag without being ticked
- Packages page: `i` shows what the highlighted package depends on (pacman, or the AUR for AUR packages), `f` searches the repositories and the AUR and picks results as extra packages (`packages.extra_aur` in answers for the AUR ones)
- Copied configs are fitted to the new machine: catalog `rewrite` rules put in the connected monitors (from `/sys/class/drm`) and the user's name, home and repositories folder, and paths under the catalog's new `dotfiles_home` become the user's home; the built-in rules cover Hyprland, sway, niri, the wallpaper script, paru, git and makepkg. Firefox's config gets a `profiles.ini` pointing at its profile
- Packages page: `c` copies a config item's files to the live system, fitted to the machine, and opens them in an editor; the install copies the edited files (`C` drops the edits)

### Changed

- Release binaries are stripped of debug symbols (smaller).
- The TUI is one screen (state, view model, view), widgets, and a loop over two ports (the terminal, the machine), tested with fakes; nothing on screen changes.
- The TUI's look (colours, frames, popups, markers) is a crate of its own, `cachyinstall-tui-ui`; nothing on screen changes.
- Every public item is documented, and the build warns about one that isn't (`missing_docs`).
- Dependencies updated within their versions; dependabot groups its updates into one
  weekly pull request.
- Wi-Fi goes through iwd by default: iwd is ticked, wpa_supplicant unticked (networkmanager still depends on it), and a new "NetworkManager iwd backend" item under NetworkManager writes `wifi.backend=iwd` to `/etc/NetworkManager/conf.d/wifi_backend.conf`
- ext4, XFS, btrfs and ZFS have format menus like bcachefs's (ext4: block and inode size, reserved blocks, journal, fast commit; XFS: block size, reflink, bigtime, rmapbt; btrfs: compression, checksum, profiles, node size; ZFS: ashift, compression, record size, atime), besides the extra mkfs arguments
- bcachefs defaults: background compression `zstd:15` (data moved in the background is recompressed harder) and `siphash` as the string hash
- Environment variables also go to /etc/security/pam_env.conf, so console and greetd logins and any login shell (nushell too) get them, not only systemd user units; `GDK_DEBUG=portals` and `GTK_USE_PORTAL=1` are set by default (GTK programs and Firefox use the portal's file chooser)
- CPU scheduler and process priorities are not packages: they moved from the Packages page to the Boot page, as choices under "scheduling" (hidden single-choice catalog categories are shown there)
- Items of pick-any categories are sorted by name (meta packages first; configs and other sub-items stay under their item); pick-one categories keep the default first
- Desktop categories list every package: plasma-meta, the gnome and gnome-extra groups and the cosmic group are on top and tick or untick all their packages (catalog item `members`), each package is an item under them (unpicking one unpicks the meta). A picked meta installs its packages as dependencies; without it, the picked packages are installed one by one. Their descriptions no longer say the groups can't be installed
- Media: vlc is its own item, mpv-mpris sits under mpv. Theming: qt5ct is gone, qt6ct-kde (AUR) is the alternative to qt6ct. Browsers: ladybird-bin instead of the source-built ladybird, servo added. Desktop utilities: wayshot and waysip releases instead of their -git builds
- New defaults: paru; nushell, also as the login shell; tuigreet as the login screen; the new in-kernel ntfs driver; helix, yazi, bottom, starship, atuin, zellij, fastfetch, ripgrep, fd, sd, jq; uv, rust, rust-analyzer; git, gitui, sccache, ccache, wild; socat, openssh (sshd not enabled), bluetui, udisks2, pipewire-jack; Caskaydia and Noto nerd fonts and noto-fonts. No longer default: accountsservice, bash-completion, smartmontools
- Only the mirror list of the optimized repositories this CPU uses is installed (cachyos-v3-mirrorlist or cachyos-v4-mirrorlist, none on a plain x86-64 CPU), not both
- bpf (sched_ext schedulers need it) and polkit are always installed
- Catalog ids changed with the new categories (`g-cli/helix` is `editors/helix`): answers files from older versions need their `selected` ids updated (`cachyinstall catalog show` lists them)
- PKGBUILD and config repositories are cloned to `~/documents/repos/<repo>` (`repos_dir`, set on the User page), kept as checkouts, instead of `~/.cache/cachyinstall`
- The `[multilib]` repository is off by default (Welcome page toggle, `multilib` in answers); catalog items marked `multilib` (the official `steam`) ask to turn it on when picked, and answers that pick them without it are refused. chwd's X11 drivers (xf86-video-*, xf86-input-*, the X server they pull, VirtualBox's X11 tools for their -nox build) are removed right after it runs
- Long single-choice lists (language, formats, keymap, timezone) open as a grid filling the screen, filtered as you type, with the number of matches shown
- The "Gigas002: dotfiles" item that copied every config is gone: pick configs per program
- Leaner defaults, reviewed one package at a time: the base list drops cryptsetup, exfatprogs (now only a catalog item), logrotate, lvm2, s-nail, sysfsutils and texinfo; only `linux-cachyos` is picked (add the LTS kernel for a fallback); sudo-rs replaces sudo by default (a new one-choice `sudo` category); unticked by default: iwd, dnsmasq, bind, modemmanager, networkmanager-openvpn, nss-mdns, usb_modeswitch, xl2tpd, bluez-hid2hci, bluez-libs, bluez-obex, reflector, efitools, nfs-utils, nilfs-utils, unrar, alsa-firmware, realtime-privileges, dmraid, hwdetect, lsscsi, mtools, sg3_utils; ticked: cachy-chroot, downgrade, 7zip and the new `zip`
- The user joins only `wheel`: Calamares' rfkill, sys, users, lp, video, network, storage and audio are pre-systemd groups that systemd-logind made obsolete
- AUR helpers are checkboxes: install any of paru, yay and aura (none by default); the installer uses paru, else yay, else aura. paru's config sits under paru
- Source-built kernels are picked only on the Boot page; the Packages page no longer lists them a second time (catalog `hidden` categories)
- Catalog texts name configs for what they are ("Config from software-and-services") instead of "your config": the installer is not for one person; the install step is "Copy configs"

### Fixed

- A password with a line break is refused: chpasswd read the text after it as another
  account's `user:password` line.
- `packages.extra` and `packages.extra_aur` must hold package names: one starting with `-`
  reached pacman or the AUR helper as an option.
- A picker (kernels, bootloader, and the like) no longer crashes the installer in a terminal
  under 10 rows.
- After a real install, Enter ("Enter reboot") did nothing, and q ("quit to the shell") then rebooted the machine; Enter now reboots and q quits without rebooting
- tuigreet starts the user's login shell (`--cmd '$SHELL'`): with no desktop installed it said "No command configured" and nobody could log in; it also remembers the user and their session now
- `c` opens the config in an editor in demo mode too (it only printed what it would open): the demo stages configs under `$XDG_RUNTIME_DIR/cachyinstall-demo`. `$EDITOR` is preferred over `$VISUAL`
- base-devel, less and systemd-boot-manager are no longer also catalog items: base-devel showed twice under Always installed and a third time in Devtools
- ZFS installs export the pool when they finish, so the new system imports it clean (only a former run's pool was exported before)
- A paru config that already lists the private PKGBUILD directory under another name no longer gets it added twice
- nushell scripts are drawn under nushell like its config: an add-on is drawn under the item it requires when the items in between are its add-ons too
- bcachefs-dkms 1.39.7 builds again for linux-cachyos 7.3.6-3 when the new system's rustc doesn't match the kernel's: the module check fixes the vendored Rust helper's call to `task_euid()`, which 7.3 removed (the install stopped at "Check the bcachefs module")
- `catalog check` on a system without multilib skips multilib items (it reported `steam` missing) and says how many it skipped
- The install confirmation shows what you type inside the popup; it was only on the bottom line, easy to miss
- A huge EFI partition size overflowed the disk size check: a panic in debug builds, and in release builds validation passed and the install failed after wiping the disk
- Devices too small to install on are refused up front (extra bcachefs disks under 1 GiB, root partitions under 8 GiB in total, a reused EFI partition under 256 MiB); they used to fail mid-install, after other disks were erased
- Without a terminal, the TUI says to use `--answers FILE --yes` or `plan` (exit 2) instead of "terminal: No such device or address"
- A failed AUR or PKGBUILD build is a warning, not the end of the install: it used to stop the install after the bootloader was in place, leaving the temporary `NOPASSWD: ALL` build sudoers in the new system
- Control characters in catalog names and descriptions and in the full name are refused; the TUI used to pass them to the terminal
