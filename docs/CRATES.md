# The crates

Every crate of cachyinstall, what it may depend on and what it owns. **This structure is a
rule**: a change to it needs a reason, the user's agreement, and lands here first. The
template's `scripts/check_crates.py` (the `crates` gate) checks every manifest against the
table and the diagram below. The layers and why they exist are in
[ARCHITECTURE.md](ARCHITECTURE.md) §1 and §14; what the code doesn't follow yet is in its
§0, "Migration pending".

The crates sit at the repository root, each in the folder of its name (planned ones
included), not in `crates/`.

## The graph

Arrows point from a crate to what it may depend on. Dependencies point down only.

```mermaid
flowchart TD
    subgraph l0 [Frontends: binaries]
        cachyinstall[cachyinstall]
    end
    subgraph l1 [Design system: no domain logic]
        cachyinstall_tui_ui[cachyinstall-tui-ui: planned]
    end
    subgraph l2 [Domain and use cases]
        libcachyinstall[libcachyinstall]
    end

    cachyinstall --> libcachyinstall
    cachyinstall --> cachyinstall_tui_ui
```

## The rules

<!-- crates:begin -->
| Crate | Depends on | Tests also use | Restricted dependencies |
| ----- | ---------- | -------------- | ----------------------- |
| `libcachyinstall` |  |  | `serde_json`, `toml` |
| `cachyinstall-tui-ui` |  |  | `ratatui` |
| `cachyinstall` | `cachyinstall-tui-ui`, `libcachyinstall` |  | `clap`, `dirs`, `ratatui`, `toml`, `tracing-subscriber` |
<!-- crates:end -->

- **Depends on**: the workspace crates a crate may use; **Tests also use**: the workspace
  crates and restricted libraries its tests may add (`[dev-dependencies]`: a live test
  driving a compositor or a bus). Anything else is an error.
- **Restricted dependencies** are the libraries that decide a terminal, a toolkit, a
  display protocol, a command line, a file format or a backend. Each may appear only in the
  crates that list it; every other library is free to use by the rules of ARCHITECTURE.md
  §10. The restricted libraries:
  <!-- restricted:begin -->
  `clap`, `crossterm`, `dirs`, `ratatui`, `serde_json`, `toml`, `tracing-subscriber`
  <!-- restricted:end -->
- A table lists what is **allowed**, not what is used: an edge can be added here before
  its first use.

## Who owns what

| Crate | Layer | Owns | Never |
| ----- | ----- | ---- | ----- |
| `libcachyinstall` | Domain and use cases | The installer: answers, the plan, disks and bcachefs, mkfs, pacman, stages and the runner; headless | the terminal, argument parsing |
| `cachyinstall-tui-ui` (planned) | Design system | The terminal's look: `tokens/` (the theme), `atoms/`, `molecules/`, from plain values | domain types; it never depends on a workspace crate |
| `cachyinstall` | Frontend | The binary: cli, config, settings, logger, and behind `tui` the terminal UI: screens (state, view model, view) and widgets | installer logic |

**Headless first**: everything cachyinstall does runs without a UI, so every frontend and the
tests share it and behave the same; a frontend only reads input and draws.
