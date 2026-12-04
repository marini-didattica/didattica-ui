# didattica-ui

A fast, keyboard-first desktop frontend for the `materiale` repository, built
with [GPUI](https://gpui.rs) (Zed's GPU-accelerated UI framework) in Rust.

It is a GUI port of [`didattica-tui`](../didattica-tui): the same snapshot,
sorting, fuzzy finder, corrections/tests panes, grade calendar, Typst
compilation and external actions, with mouse support and a native window.

## Why a GUI?

The TUI is optimised for terminals. `didattica-ui` keeps the same keybindings
and muscle memory, but uses the window for things a terminal cannot do well:

- resize the window and keep dense, readable panes;
- click a mode tab, a student row, a month or a grade card;
- double-click to open the selected item immediately;
- hover states and an explicit focus ring;
- native scrollable overlays and a searchable finder;
- configurable font size for projectors and high-DPI screens.

Rendering is immediate-mode and only visible grade rows are built, so it stays
snappy on large cohorts.

## Requirements

- Rust 1.95+ (edition 2024);
- a working GPUI backend (X11 or Wayland on Linux);
- the `materiale` checkout, with `scripts/tui.ts`;
- `bun`, `typst`, `zathura` and an editor, as configured.

On Debian/Ubuntu the GPUI Linux backend needs the usual X11/Wayland development
packages (for example `libxkbcommon-dev`, `libwayland-dev`, `libxcb1-dev`).

## Build and run

```sh
cargo build --release
./target/release/didattica-ui --root ../materiale
```

During development:

```sh
cargo run -- --root ../materiale
```

If you run it from the `materiale` root, `--root` can be omitted. The loader
also looks for a sibling `../materiale` directory.

Useful flags:

```text
--root <dir>       materiale repository root
--config <file>    config file
--print-config     print the config path and contents, then exit
--check            load the snapshot, print a summary, then exit
--version
-h, --help
```

## Configuration

The config is TOML and is compatible with `didattica-tui/config.toml`; if the
new file does not exist yet, an existing TUI config is imported.

Default path: `$XDG_CONFIG_HOME/didattica-ui/config.toml` (or the platform
equivalent).

```toml
editor = "nvim"
shell = ""
explorer = "xdg-open"
typst = "typst"
zathura = "zathura"
bun = "bun"
cache_dir = ".didattica-ui"
refresh_after_editor = true
highlight_selected_row = true
font_size = 14

[terminal]
# Both values open a new terminal window from the GUI.
mode = "current"
command = "alacritty"
```

`terminal.command` is also used to host terminal editors such as `nvim`: a
desktop app cannot hand its own tty to a child process. When it is empty, the
app tries `alacritty`, `kitty`, `foot`, `wezterm`, `gnome-terminal`, `konsole`
and `xterm`.

## Keybindings

Press `?` or `F1` for the full in-app reference. The essentials:

| Key | Action |
| --- | --- |
| `1` / `2` / `3` | corrections / tests / grades |
| `↑↓` or `j` / `k` | move the cursor |
| `tab` / `←` / `→` | switch pane |
| `enter` | focus the right pane, or open the selection |
| `/` or `ctrl+f` | fuzzy finder |
| `,` | sort menu |
| `ctrl+o` / `ctrl+i` | back / forward |
| `r` | reload the snapshot |
| `g` then `s` / `x` / `t` / `g` | shell, file manager, tests, top |
| `?` | help |
| `q` / `ctrl+c` | quit |

Grades add `[`/`]` for classes, `H`/`L` for months, `h`/`l` for grades,
`0`/`$` for the first/last grade, `tab` for the next test card, `s` for the
legend/stats panel and `x` for empty months. Grade cards use the same markers
as the TUI: `⊘` marks a correction excluded from statistics and `↑`/`↓` mark a
grade raised or lowered by the manifest bounds.

### Mouse

- click a mode tab, class chip, month header or grade card;
- click a row to select it; click the selected row again to open it;
- double-click opens immediately;
- wheel moves the cursor (shift+wheel moves by month in the calendar);
- click a picker/finder result to confirm it;
- click outside a modal to close it.

## Differences from the TUI

- `gs` opens a new terminal window instead of suspending the UI.
- The editor is launched externally and the snapshot is reloaded when the
  editor process exits (for GUI editors this usually means immediately).
- There is no alternate screen and no terminal-size guard.
- Invalid entries, override markers, sort menus and the finder behave the same
  way as in the TUI.

## Layout

```
src/
  main.rs          CLI, root/config resolution, GPUI bootstrap
  config.rs        TOML config (TUI-compatible)
  materiale.rs     snapshot model + `bun scripts/tui.ts state` loader
  sort.rs          sorting and date parsing
  fuzzy.rs         finder scoring
  grades.rs        grade calendar model and statistics
  runner.rs        typst/zathura/editor/terminal/explorer launchers
  theme.rs         colours and small UI primitives
  app/
    mod.rs         application state and navigation
    actions.rs     filesystem and external commands
    keys.rs        keyboard and mouse handling
    help.rs        keybinding reference
    render.rs      GPUI view
```

## Tests

```sh
cargo test
```

The pure model layers (dates, fuzzy matching, grading, snapshot decoding) are
covered by unit tests; the GPUI view is checked with `cargo check`/`cargo run`.
