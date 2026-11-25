# mind

A keyboard-first mind map and diagram tool for the desktop, written in Rust on
[GPUI](https://crates.io/crates/gpui). Modal editing like vim, a Space leader panel that lists
the next keys, a `:` command palette, fuzzy node search and full-text search. The mouse works
too. One tree, drawn seven ways: mind map, logic chart, org chart, timeline, fishbone, board
and matrix, with relationship links between any two nodes. Each map is one JSON file.

![Mind map](docs/screenshots/normal.png)

| | |
|---|---|
| ![Org chart](docs/screenshots/org-chart.png) | ![Timeline](docs/screenshots/timeline.png) |
| ![Fishbone](docs/screenshots/fishbone.png) | ![Board](docs/screenshots/board.png) |
| ![Matrix](docs/screenshots/matrix.png) | ![Relationship links](docs/screenshots/links.png) |

## Build and run

Requires stable Rust (1.85 or newer).

```sh
cargo run --release -- examples/v0.1-scope.mind    # open a map
cargo run --release -- a.mind b.mind               # one window per file
cargo run --release                                # start an untitled mind map
```

The binary is `target/release/mind`. Give it a path that does not exist yet and it starts a new
map that is created there on first save.

**macOS:** the Xcode Command Line Tools are enough (`xcode-select --install`). GPUI's Metal
shaders are compiled at runtime (`runtime_shaders` feature), so full Xcode is not needed.

**Linux:** needs Vulkan plus the X11/Wayland headers, e.g. on Debian/Ubuntu:
`libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libvulkan-dev libxcb1-dev libfontconfig-dev libfreetype-dev`.

## Map types

The tree is the same in every type; switching (`Space l`, or `:type …`) only changes how it is
drawn, so you can sketch as a mind map and present as a board.

| Type | Key | Reads as |
|---|---|---|
| Mind map | `Space l b` | Branches on both sides of the root, clockwise |
| Logic chart | `Space l r` | Everything flows to the right |
| Org chart | `Space l o` | Top-down boxes; leaf groups stack vertically to stay narrow |
| Timeline | `Space l t` | Top-level nodes are events on an axis; their children alternate above and below |
| Fishbone | `Space l f` | The root is the effect; top-level nodes are cause categories on bones |
| Board | `Space l k` | Top-level nodes are columns; their children are cards; deeper nodes are lines on a card |
| Matrix | `Space l x` | Top-level nodes are cells in a grid (2×2 for up to four) |

**New map** (`Space n`, or `Cmd/Ctrl+N` for a new window) offers templates: mind map, logic
chart, org chart, timeline, fishbone (People, Methods, Machines, Materials, Measurements,
Environment), board (To do, In progress, Done), SWOT, priority matrix, and an empty matrix.

**Relationships:** `Space L` links the selected node to any other node, picked by name.
Links are drawn as dashed arrows; in mind maps they route around the outside of the tree.
`Space L` on the same pair removes the link.

## Keys

Press `?` in the app for the full list. The essentials:

| Normal mode | |
|---|---|
| `h j k l` / arrows | Move the selection. Mind maps follow the tree (on the left side `h` goes deeper); org charts go down to children and up to the parent; other types move to the nearest node on screen |
| `gg` | Select the root |
| `Tab` / `a` | Add a child and type its text |
| `Enter` / `o`, `Shift+Enter` / `O` | Add a sibling after / before |
| `i` `I` `S` | Rename (cursor at end / at start / replace) |
| `dd` `yy` `p` `P` | Cut, copy, paste as child, paste as sibling |
| `Alt+h j k l` | Move the node: along its siblings reorders, across indents or outdents. Follows the diagram, so in an org chart `Alt+h`/`Alt+l` reorder |
| `za` `zc` `zo` `zM` `zR` | Fold toggle / fold / unfold / fold all / unfold all |
| `u` `Ctrl+r` | Undo, redo |
| `=` `+` `-` `0` `zz` | Zoom to fit, zoom in, zoom out, actual size, center the selection |
| `/` | Fuzzy-find a node by name. The map previews each result as you move |
| `Space /` | Full-text search across titles and notes |
| `n` `N` | Next / previous result of the last search |
| `:` (or `Cmd/Ctrl+K`) | Command palette: commands, nodes, and ex commands |
| `Space` | Leader panel: node, branch, view, file and help keys |
| `Cmd/Ctrl+N`, `Cmd/Ctrl+P`, `Cmd/Ctrl+Q` | New window, print, save everything and quit |

| Insert mode | |
|---|---|
| `Enter` | Done, then add a sibling (on an empty new node: just done) |
| `Tab` | Done, then add a child |
| `Esc` | Done. An empty new node is discarded |
| `Alt+Backspace`, `Home`, `End`, arrows | Usual text editing |

Text goes through the platform input method, so dead-key accents, Option-key characters and
IME composition (Chinese, Japanese, Korean) work; the composition is underlined while you type.

Ex commands in the palette: `:w`, `:w path`, `:saveas path`, `:e path`, `:e!` (reload),
`:q` (close window), `:q!`, `:wq`, `:qa` (quit all), `:new`, `:win [path]` (new window).

Leader (`Space`): `a` add child · `s` add sibling · `r` rename · `t` note · `L` link to… ·
`d` delete · `f` fold · `F` fold all others · `c` color… · `m` move to… · `z` zoom to fit ·
`o` outline view · `l` map type… · `/` search all text · `w` save · `e` export… · `n` new map… ·
`N` new window · `p` open recent… · `P` print… · `?` all keys.

## Mouse

| | |
|---|---|
| Click | Select (and finish any edit in progress) |
| Double-click | Rename |
| Click a fold badge | Fold / unfold |
| Drag a node onto another | Make it a child; drop near an edge to place it before or after (a blue bar shows where) |
| Drag empty space, or scroll | Pan |
| `Cmd`/`Ctrl` + scroll | Zoom around the pointer |
| Click a palette row, a leader key, or the `r` / `K` buttons | Same as pressing the key |

![Drag and drop](docs/screenshots/drag.png)

## Export and print

`Space e` exports next to the map file:

| Key | Format |
|---|---|
| `p` | PNG at 2× (the diagram as drawn, fonts included) |
| `s` | SVG |
| `d` | PDF, one page sized to the diagram, fonts embedded |
| `m` | Markdown outline (notes as indented text) |
| `o` | OPML, for other outliners |

`Space P` (or `Cmd/Ctrl+P`) writes the diagram to a PDF in the temp folder and opens it in your
PDF viewer; print from there. PNG, SVG and PDF are drawn from the same layout and fonts as the
window, by `resvg` and `svg2pdf` (pure Rust, no system dependencies).

## Files

A map is a `.mind` file holding pretty-printed JSON. Empty fields are omitted, so files are
small and diff cleanly:

```json
{
  "format": "mindproject/1",
  "layout": "board",
  "root": {
    "id": "4df5294d",
    "text": "v0.2 work",
    "children": [
      { "id": "d7a32d67", "text": "To do", "note": "Anything not started" },
      { "id": "fae8eac6", "text": "Done", "color": 2, "folded": true, "children": [] }
    ]
  },
  "links": [{ "from": "d7a32d67", "to": "fae8eac6" }]
}
```

- `layout`: `balanced` (mind map), `right-tree`, `org-chart`, `timeline`, `fishbone`, `board`, `matrix`.
- `color`: index into the branch palette (0 blue, 1 orange, 2 teal, 3 purple, 4 magenta,
  5 olive). Without it a node inherits its branch's color.
- `id`: stable per node; `links` refer to these ids. Links to ids that no longer exist are dropped on load.
- `note`: free text, searched by `Space /`.

Saving writes a temporary file and renames it over the target, so a crash can't leave half
a file. Maps with a path autosave 1.2 s after the last change. If the file changes on disk
and you have no unsaved changes, the map reloads; if you do, a bar offers `r` (reload theirs)
or `K` (keep yours and overwrite), and autosave pauses until you choose. A file that fails to
parse is never overwritten: the app shows the line and column and opens an empty map instead.

Closing a window saves its map. Quitting (`Cmd/Ctrl+Q`) saves every map that has a file and
puts unsaved untitled maps in `recovered/` in the settings folder, where Open recent
(`Space p`) lists them. The settings folder is `~/Library/Application Support/mindproject` on
macOS and `~/.config/mindproject` elsewhere (override with `MIND_CONFIG_DIR`).

## Code

| File | |
|---|---|
| `src/doc.rs` | Tree model, links, editing operations, JSON format, Markdown/OPML |
| `src/layout.rs` | The seven layouts, connectors and frames, link routing, navigation (pure, unit-tested) |
| `src/keys.rs` | Keymap tables, sequence and leader resolver, palette commands, ex commands, text editing and IME composition |
| `src/search.rs` | Fuzzy matcher and full-text search with snippets |
| `src/app.rs` | App state machine: modes, undo, palette, templates, mouse operations, files, autosave, conflicts, recovery |
| `src/export.rs` | SVG from the layout; PNG and PDF from the SVG |
| `src/theme.rs` | Colors and bundled fonts, shared by the window and the exporters |
| `src/view.rs` | GPUI rendering, mouse handling, platform input handler, windows |

`cargo test` runs 58 tests: the format, every layout (no overlapping nodes in any type, folded
or not), navigation, keys, both searches, export to all formats, and end-to-end app flows
(building maps by keys, mouse clicks and drag-and-drop, templates, links, autosave, external
edits and the conflict path, corrupt files, recovery on quit).

`MIND_DEBUG_KEYS=1` prints each keystroke GPUI delivers, for debugging the keymap.

`patches/xattr` is a one-line fix for `xattr 0.2.3` (pulled in by GPUI) against current
`libc` on Linux. Remove the `[patch.crates-io]` entry once GPUI updates that dependency.

## Known limits

- Clicking inside a label being edited does not move the caret; use the arrow keys.
- Folding and unfolding are saved with the map but are not part of undo.
- PNG export refuses images larger than 16,000 px per side; use SVG or PDF for huge maps.
- Print hands a PDF to your viewer rather than opening the system print dialog directly.
- IME composition is exercised on Linux; it uses the same GPUI input handler on macOS but has not
  been tried there with a CJK input method yet.

Fonts: Instrument Sans and IBM Plex Mono, bundled under the SIL Open Font License
(`assets/fonts/OFL-*.txt`).
