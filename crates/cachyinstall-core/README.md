# cachyinstall-core

cachyinstall's library: everything the installer decides and does, without a terminal.
The `cachyinstall` binary builds on it; so do its tests.

May depend on: no workspace crate; restricted libraries: `serde_json`, `toml`
([docs/CRATES.md](../../docs/CRATES.md)).

| Module | What |
| ------ | ---- |
| `catalog` | The package catalog: categories and items, the built-in one, validation |
| `answers` | What the user chose, with defaults, validation and the TOML file |
| `hardware` | The machine: disks, UEFI, CPU vendor, x86-64 level; parsers and a demo fixture |
| `disk` | Partition names and layouts (erase a disk, or existing partitions) |
| `bcachefs`, `mkfs` | Format options of each root filesystem, as command arguments |
| `pacman` | The base packages and the CachyOS repositories for the x86-64 level |
| `system` | fstab, mkinitcpio hooks, locale and host files, the bootloader's configuration |
| `plan` | Answers, catalog and hardware to the install plan (steps of actions); as a shell script |
| `runner` | Running a plan: the real runner, and a demo one that touches nothing |
| `stage` | Configs edited before the install: copied to the live system, fitted to the machine |
| `query` | Package lookups: what a package depends on, a search of the repositories and the AUR |
| `error` | The library's `Error` |
