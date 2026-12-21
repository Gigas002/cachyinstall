# cachyinstall

The `cachyinstall` binary: the interactive installer (feature `tui`), unattended
installs, and the `plan` and `catalog` commands. How to use it is in the
[README](../../README.md).

May depend on: `cachyinstall-core`, `cachyinstall-tui-ui`; restricted libraries: `clap`,
`dirs`, `ratatui`, `toml`, `tracing-subscriber` ([docs/CRATES.md](../../docs/CRATES.md)).

| Module | What |
| ------ | ---- |
| `cli` | The `clap` arguments |
| `config` | `config.toml`, and the mistakes in it |
| `settings` | What a run needs, resolved from the command line and the config |
| `logger` | Logging to the log file |
| `app` | The modes (the TUI, unattended, `plan`, `catalog`), probing the machine, the session; `app/tui`: the TUI's start-up and its real ports (the terminal, the machine) |
| `screens/wizard` | The interactive installer's one screen (feature `tui`): its state; `keys/`: what each key does; `fields/`: the form pages' fields; `view_model/`; `view/` |
| `widgets` | The title bar, the sidebar, a form, the summary, the packages panes, the progress page, the bottom lines, the popups: each `Props` + `props` + `render`, drawn with `cachyinstall-tui-ui` |
| `ui` | The loop over the `Terminal` and `System` ports |
| `testing` | Fakes for the ports, for tests |
