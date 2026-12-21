# cachyinstall-tui-ui

cachyinstall's terminal design system, on `ratatui`: the look and the reusable pieces,
taking plain values (text, flags, an index). It knows nothing of installing; the binary
(`cachyinstall`) turns its pages into these values. Only the 16 basic colours and ASCII
markers, so it looks the same on the Linux console as in a terminal emulator.

May depend on: no workspace crate; restricted libraries: `ratatui`
([docs/CRATES.md](../../docs/CRATES.md)).

| Level | Module | What |
| ----- | ------ | ---- |
| Tokens | `tokens::theme` | The colours and styles: accent, warning, bad, good, dim, the highlight, the bars; `Tone` |
| Atoms | `atoms::block` | The titled frame of every pane and popup |
| Atoms | `atoms::popup` | A centred rectangle clamped to the screen, and an overlay |
| Atoms | `atoms::text` | Truncating and word wrapping |
| Atoms | `atoms::marker` | `[x]`, `(*)` and a step's state |
| Atoms | `atoms::lines` | One-line messages: a hint, a status, a prompt, the keys, a key and its value |
| Molecules | `molecules::title_bar` | The top line: the name, the tagline, a mode badge |
| Molecules | `molecules::menu` | A titled list with the current entry marked |
| Molecules | `molecules::form_row` | A form's row: a heading, a label and value, a button |
| Molecules | `molecules::dialog` | A centred, bordered dialog over the screen |
| Molecules | `molecules::text_view` | Scrollable text over the screen |
| Molecules | `molecules::list_popup` | A list to choose from over the screen |
| Molecules | `molecules::grid` | A long list in columns over the screen |
