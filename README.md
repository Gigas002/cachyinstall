# cachyinstall

TUI installer for a minimal, GUI-less CachyOS with bcachefs

## Install

```sh
cargo install --path cachyinstall
```

## Usage

```sh
cachyinstall --help
```

## Development

```sh
scripts/gates.sh      # every check CI runs: fmt, typos, deny, clippy and tests x3, docs
scripts/stress.sh 20  # every test binary 20 times in parallel
```

[`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) describes the layout and the rules.

## License

GPL-3.0-only, see [LICENSE](LICENSE).
