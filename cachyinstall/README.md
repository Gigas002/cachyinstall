# cachyinstall

The `cachyinstall` binary: the interactive installer (feature `tui`), unattended
installs, and the `plan` and `catalog` commands. How to use it is in the
[README](../README.md).

May depend on: `libcachyinstall`, `cachyinstall-tui-ui`; restricted libraries: `clap`,
`dirs`, `ratatui`, `toml`, `tracing-subscriber` ([docs/CRATES.md](../docs/CRATES.md)).

| Module | What |
| ------ | ---- |
| `cli` | The `clap` arguments |
| `config` | `config.toml`, and the mistakes in it |
| `settings` | What a run needs, resolved from the command line and the config |
| `logger` | Logging to the log file |
| `app` | The modes (the TUI, unattended, `plan`, `catalog`), probing the machine, the session |
| `ui` | The interactive installer: a wizard of pages, then the progress page (feature `tui`), drawn with `cachyinstall-tui-ui` |
