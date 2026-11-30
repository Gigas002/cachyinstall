# Catalog format

The package catalog lists the optional software the installer offers, grouped in
categories. The built-in one is `libcachyinstall/src/catalog/default.toml`; replace it
with `--catalog FILE` (or `catalog = "..."` in the config). `cachyinstall catalog show`
prints the one in use, `cachyinstall catalog check` checks its repository packages exist.

Required packages (base system, kernels and headers, microcode, bootloader, filesystem
tools) are not in the catalog: the installer always adds them.

```toml
[[category]]
id = "network"                 # lowercase letters, digits, - . _
name = "Network"
description = "Shown above the items."
choice = "many"                # "many" (checkboxes, default) or "one" (radio buttons)

[[category.item]]
id = "networkmanager"          # answers refer to items as "<category>/<item>"
name = "NetworkManager"        # optional; the id when absent
description = "One line."
packages = ["networkmanager"]  # repo packages; absent means [id] (unless aur/pkgbuilds is set)
aur = ["abar-git"]             # AUR packages; need an item with aur_helper selected
pkgbuilds = [{ repo = "https://github.com/u/repo.git", path = "PKGBUILDs/x" }]
replaces = ["sudo"]            # base packages to leave out; this item's packages go into pacstrap
services = ["NetworkManager"]  # systemctl enable
user_services = []             # systemctl --global enable
commands = [["ufw", "default", "deny", "incoming"]]   # as root in the new system
user_commands = [["git", "clone", "..."]]             # as the user, in their home
requires = ["shells/fish"]     # items picked along with this one (not in "one" categories)
selected = true                # picked by default
login_shell = "/bin/fish"      # makes this the user's shell (use in a "one" category)
aur_helper = "paru"            # paru | yay | aura: makes this the AUR helper
```

Rules the installer checks when it loads a catalog: unique ids, no empty categories,
exactly one `selected` item in a `"one"` category, valid package and unit names,
`https://` PKGBUILD repositories with relative paths inside them, absolute login shells,
no empty commands, `requires` that name existing items outside single-choice categories.

An item that requires the item right above it is drawn under it (`└ helix config`), the
way per-program configs are listed. Picking an item picks what it requires; unpicking one
unpicks the items that require it. Answer files may leave requirements out: they are added.

Commands are argument lists, not shell lines: nothing is expanded. Root commands run
after all packages are installed; user commands after them, as the user, in `/home/<user>`.
PKGBUILDs are cloned to `~/.cache/cachyinstall/<repo>` and built with `paru -Bi` or
`yay -Bi` when one of those is the AUR helper, else with `makepkg --syncdeps --install`.
