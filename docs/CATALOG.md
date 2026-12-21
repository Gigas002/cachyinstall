# Catalog format

The package catalog lists the optional software the installer offers, grouped in
categories. The built-in one is `crates/cachyinstall-core/src/catalog/default.toml`;
replace it with `--catalog FILE` (or `catalog = "..."` in the config).
`cachyinstall catalog show` prints the one in use, `cachyinstall catalog check` checks its
repository packages exist.

Required packages (base system, kernels and headers, microcode, bootloader, filesystem
tools) are not in the catalog: the installer always adds them. The Packages page lists
them first, as "Always installed", each with why, and draws the catalog items one of them
supersedes (`superseded_by`) under it.

```toml
dotfiles_repo = "https://github.com/u/dots.git"   # where items' dotfiles come from
dotfiles_root = "dotfiles"                        # their directory in it
dotfiles_home = "/home/u"                         # the home they were written in

[[category]]
id = "network"                 # lowercase letters, digits, - . _
name = "Network"
description = "Shown above the items."
choice = "many"                # "many" (checkboxes, default) or "one" (radio buttons)
hidden = false                 # true: not on the Packages page; the Boot page lists `kernel-source` and hidden "one" categories (scheduler, ananicy)

[[category.item]]
id = "networkmanager"          # answers refer to items as "<category>/<item>"
name = "NetworkManager"        # optional; the id when absent
description = "One line."      # what it does
why = "Pulled in by pacman anyway; ticked to keep it explicit"   # why on (or off) by default
superseded_by = ["chwd"]       # what does its job instead: items or always-installed packages
packages = ["networkmanager"]  # repo packages or groups; absent means [id] (unless aur/pkgbuilds/paru_repos is set)
aur = ["abar-git"]             # AUR packages; need an item with aur_helper selected
pkgbuilds = [{ repo = "https://github.com/u/repo.git", path = "private/x" }]
paru_repos = [{ name = "my-aur", url = "https://github.com/u/aur.git", path = "aur", skip_review = true }]
replaces = ["sudo"]            # base packages to leave out; this item's packages go into pacstrap
services = ["NetworkManager"]  # systemctl enable
user_services = []             # systemctl --global enable
commands = [["ufw", "default", "deny", "incoming"]]   # as root in the new system
user_commands = [["git", "clone", "..."]]             # as the user, in their home
dotfiles = ["HOME/.config/helix"]   # copied from dotfiles_repo: HOME/x -> ~/x, etc/x -> /etc/x
rewrite = [                    # fits copied dotfiles to the machine (see below)
    { file = "HOME/.config/sway/outputs", from = "eDP-1", to = "{monitor}" },
    { file = "HOME/.config/git/config", from = "name = u", to = "name = {full_name}", others = true },
]
requires = ["shells/fish"]     # items picked along with this one
requires_any = [["terminals/alacritty", "terminals/alacritty-kitty"]]  # any one satisfies the requirement
conflicts = ["terminals/alacritty-kitty"]  # mutually exclusive (symmetric); TUI swaps on toggle
members = ["kwin", "plasma-desktop"]   # a meta package or group: its items in this category
multilib = true                # needs [multilib] (off by default; the TUI asks to turn it on)
selected = true                # picked by default
locked = true                  # always installed (bash, a dependency of base): picked, can't be unpicked
login_shell = "/bin/fish"      # makes this the user's shell (use in a "one" category)
aur_helper = "paru"            # paru | yay | aura: installs it; the installer uses paru > yay > aura
no_chwd = true                 # drivers picked by hand: chwd --autoconfigure doesn't run
kernel_modules = ["nvidia-open"]   # module packages for every kernel (nvidia-open, nvidia-580xx, zfs)
filesystems = ["btrfs"]        # only with these roots (bcachefs, btrfs, ext4, xfs); answers otherwise refused
bootloaders = ["limine"]       # only with these bootloaders (systemd-boot, limine, grub)
```

Rules the installer checks when it loads a catalog: unique ids, no empty categories,
exactly one `selected` choice in a `"one"` category, valid package and unit names,
`https://` PKGBUILD repositories with relative paths inside them, absolute login shells,
no empty commands, `requires`, `requires_any` and `conflicts` that name existing items
(and not themselves), `members` that name other items of the same category, dotfiles only with a
`dotfiles_repo` and as relative paths inside `dotfiles_root`, rewrites inside the item's
dotfiles with a non-empty `from` and known placeholders.

In a `"one"` category, an item that requires another item of the same category is an
add-on, not a choice: a checkbox drawn under its choice (`└ tuigreet config` under
tuigreet). A requirement on a choice makes it the choice (tuigreet's config picks tuigreet
as the login screen), and picking another choice unpicks the old one with its add-ons.

The built-in catalog keeps the items of `"many"` categories sorted by name, meta packages
first (a test checks it); `"one"` categories list the default first.

An item with `members` is a meta package or package group (`plasma-meta`, the `gnome`
group). Its members are drawn under it; picking it picks them all, unpicking it unpicks
them, and unpicking one member unpicks the meta (which would install it anyway). While the
meta is picked only its own packages are installed: the members come as its dependencies.
Without it, the picked members are installed one by one.

`dotfiles` are copied after packages, AUR builds and PKGBUILDs, from one shallow clone of
`dotfiles_repo` in the user's repositories folder (the PKGBUILD clone when it's the same
repository). `HOME/...` goes into the user's home as the user, anything else into `/` as
root, replacing what is there. An item with only `dotfiles` installs no package of its
own; the per-program configs of the built-in catalog are such items, each requiring its
program.

After the copy, dotfiles are fitted to the new machine. First each `rewrite` of the
item replaces literal text in one file: all rules of a file in one pass, so a monitor
swapped in is never swapped again. `to` may use `{user}`, `{home}`, `{full_name}` (the
login when empty), `{repos}` (the repositories folder under home), and the connected
monitors from `/sys/class/drm`, laptop panel first: `{monitor}`, `{mode}` (preferred
mode, `2560x1440`), `{monitor2}`, `{mode2}`; a rule whose placeholder has no value is
skipped, and `{`/`}` are only for placeholders. `others = true` rules (names, e-mail)
apply only when the user isn't the owner of `dotfiles_home`. Then paths under
`dotfiles_home` become the user's home in every text file copied. On the packages page,
`c` on an item with dotfiles opens them, already fitted, in an editor before the install
(`helix`/`hx`, else `$EDITOR`, `$VISUAL`, or neovim, vim, nano, vi); the install copies those edited
files as they are, and `C` drops the edits.

An item that requires an item above it is drawn under it (`└ helix config`), the way
per-program configs are listed, as long as the items in between are drawn under it too
(nushell's config and scripts both sit under nushell). Picking an item picks what it requires; unpicking one
unpicks the items that require it. Answer files may leave requirements out: they are added.

Commands are argument lists, not shell lines: nothing is expanded. Root commands run
after all packages are installed; user commands after them, as the user, in `/home/<user>`.
PKGBUILDs are cloned to `~/<repositories folder>/<repo>` (`repos_dir` in answers,
`documents/repos` by default: checkouts kept for `git pull`) and built with `paru -Bi` or
`yay -Bi` when one of those is the AUR helper, else with `makepkg --syncdeps --install`.
paru builds with `--useask`, so a PKGBUILD that conflicts with an installed package
(paru-git over paru) replaces it instead of failing.

Picked items with `paru_repos` register each remote `[<name>]` (`Url =`, optional `Path =`,
optional `SkipReview`) in `/etc/paru.conf` and sync them via `paru -Sy --noconfirm --pkgbuilds`
before AUR packages are installed (when `paru` is the helper). If the user's own `paru.conf`
is also copied by `dotfiles`, the same sections are appended there after `dotfiles` so paru
keeps them in effect. `yay` and `aura` have no PKGBUILD repositories.
