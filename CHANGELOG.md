# Changelog

All notable changes to this project will be documented in this file.

## Unreleased

### Added

- Install plan library: package catalog (CachyOS netinstall groups without GUI, plus own categories), answers with validation, hardware probing, bcachefs/ext4/xfs layouts, systemd-boot/limine/GRUB, real and demo runners
- `cachyinstall plan` prints the install plan as a bash script; `catalog show|check`; unattended installs with `--answers FILE --yes`; `--demo` and `--dry-run`; config file `~/.config/cachyinstall/config.toml`
