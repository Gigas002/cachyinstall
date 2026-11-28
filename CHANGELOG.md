# Changelog

All notable changes to this project will be documented in this file.

## Unreleased

### Added

- Install plan library: package catalog (CachyOS netinstall groups without GUI, plus own categories), answers with validation, hardware probing, bcachefs/ext4/xfs layouts, systemd-boot/limine/GRUB, real and demo runners
- `cachyinstall plan` prints the install plan as a bash script; `catalog show|check`; unattended installs with `--answers FILE --yes`; `--demo` and `--dry-run`; config file `~/.config/cachyinstall/config.toml`
- Interactive installer (TUI): welcome/network, locale, disks (erase or existing partitions, multi-device bcachefs), filesystem with every bcachefs format option, boot, package picker by category with search, user, summary with problems and the full plan, typed `yes` confirmation, progress with live log; F2 saves answers; `--demo` walks it all on fake hardware
