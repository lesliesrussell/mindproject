# mind

A keyboard-driven mind map for the desktop, written in Rust on [GPUI](https://crates.io/crates/gpui).
Modal editing like vim, a Space leader panel that lists the next keys, a `:` command palette,
fuzzy node search and full-text search. Each map is one JSON file.

![Normal mode](docs/screenshots/normal.png)

## Build and run

Requires stable Rust (1.85 or newer).

```sh
cargo run --release -- examples/v0.1-scope.mind   # open a map
cargo run --release                               # start an untitled map
```

The binary is `target/release/mind`. Give it a path that does not exist yet and it starts a new
map that is created there on first save.

**macOS:** the Xcode Command Line Tools are enough (`xcode-select --install`). GPUI's Metal
shaders are compiled at runtime (`runtime_shaders` feature), so full Xcode is not needed.

**Linux:** needs Vulkan plus the X11/Wayland headers, e.g. on Debian/Ubuntu:
`libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libvulkan-dev libxcb1-dev libfontconfig-dev libfreetype-dev`.

## Keys

Press `?` in the app for the full list. The essentials:

| Normal mode | |
|---|---|
| `h j k l` / arrows | Move the selection. Left and right follow the map: on the left side `h` goes deeper |
| `gg` | Select the root |
| `Tab` / `a` | Add a child and type its text |
| `Enter` / `o`, `Shift+Enter` / `O` | Add a sibling below / above |
| `i` `I` `S` | Rename (cursor at end / at start / replace) |
| `dd` `yy` `p` `P` | Cut, copy, paste as child, paste as sibling |
| `Alt+h j k l` | Move the node: reorder, indent, outdent |
| `za` `zc` `zo` `zM` `zR` | Fold toggle / fold / unfold / fold all / unfold all |
| `u` `Ctrl+r` | Undo, redo |
| `=` `+` `-` `0` `zz` | Zoom to fit, zoom in, zoom out, actual size, center the selection |
| `/` | Fuzzy-find a node by name. The map previews each result as you move |
| `Space /` | Full-text search across titles and notes |
| `n` `N` | Next / previous result of the last search |
| `:` (or `Cmd/Ctrl+K`) | Command palette: commands, nodes, and ex commands |
| `Space` | Leader panel: node, branch, view, file and help keys |

| Insert mode | |
|---|---|
| `Enter` | Done, then add a sibling (on an empty new node: just done) |
| `Tab` | Done, then add a child |
| `Esc` | Done. An empty new node is discarded |
| `Alt+Backspace`, `Home`, `End`, arrows | Usual text editing |

Ex commands in the palette: `:w`, `:w path`, `:saveas path`, `:e path`, `:e!` (reload),
`:q`, `:q!`, `:wq`, `:new`, `:new!`.

Leader (`Space`): `a` add child · `s` add sibling · `r` rename · `t` note · `d` delete ·
`f` fold · `F` fold all others · `c` color… · `m` move to… · `z` zoom to fit · `o` outline view ·
`l` layout… · `/` search all text · `w` save · `e` export… · `n` new map · `p` open recent… ·
`?` all keys.

## Files

A map is a `.mind` file holding pretty-printed JSON. Empty fields are omitted, so files are
small and diff cleanly:

```json
{
  "format": "mindproject/1",
  "layout": "balanced",
  "root": {
    "id": "4df5294d",
    "text": "Trip planning",
    "note": "Leaving the 14th",
    "children": [
      { "id": "d7a32d67", "text": "Hotels" },
      { "id": "fae8eac6", "text": "Flights", "color": 4, "folded": true, "children": [] }
    ]
  }
}
```

- `layout`: `balanced` (branches on both sides, clockwise) or `right-tree`.
- `color`: index into the branch palette (0 blue, 1 orange, 2 teal, 3 purple, 4 magenta,
  5 olive). Without it a node inherits its branch's color.
- `id`: stable per node; `note`: free text, searched by `Space /`.

Saving writes a temporary file and renames it over the target, so a crash can't leave half
a file. Maps with a path autosave 1.2 s after the last change. The app checks the file
about twice a second. If it changes on disk and you have no unsaved changes, the map
reloads. If you do, a bar offers `r` (reload theirs) or `K` (keep yours and overwrite), and
autosave pauses until you choose. A file that fails to parse is never overwritten: the app
shows the line and column and opens an empty map instead.

Export (`Space e m` / `Space e o`) writes `name.md` (indented Markdown outline) or
`name.opml` next to the map. Recent files live in `~/Library/Application Support/mindproject`
on macOS and `~/.config/mindproject` elsewhere (override with `MIND_CONFIG_DIR`).

## Code

| File | |
|---|---|
| `src/doc.rs` | Tree model, editing operations, JSON format, Markdown/OPML export |
| `src/layout.rs` | Balanced / right-tree layout and layout-aware navigation (pure, unit-tested) |
| `src/keys.rs` | Keymap tables, sequence and leader resolver, palette commands, ex commands, text editing |
| `src/search.rs` | Fuzzy matcher and full-text search with snippets |
| `src/app.rs` | App state machine: modes, undo, palette, files, autosave, conflict handling |
| `src/view.rs` | GPUI rendering and design tokens |

`cargo test` runs 38 tests covering the format, layout, keymap, search and end-to-end app flows
(build a map by keys, autosave, external edits, the conflict path, corrupt files).

`patches/xattr` is a one-line fix for `xattr 0.2.3` (pulled in by GPUI) against current
`libc` on Linux. Remove the `[patch.crates-io]` entry once GPUI updates that dependency.

## Known limits in v0.1

- Text input uses key events, not the platform input method, so IME composition (Chinese,
  Japanese, Korean) and macOS dead-key accents don't work yet. Option-key characters do.
- The mouse is not used: no clicking or dragging nodes.
- No PNG export or printing yet.
- One map per window, one window.

Fonts: Instrument Sans and IBM Plex Mono, bundled under the SIL Open Font License
(`assets/fonts/OFL-*.txt`).
