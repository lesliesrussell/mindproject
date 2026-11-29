# mind

A keyboard-first mind map and diagram tool for the desktop, written in Rust on
[GPUI](https://crates.io/crates/gpui). Modal editing like vim, a Space leader panel that lists
the next keys, a `:` command palette, fuzzy node search and full-text search. The mouse works
too. One tree, drawn thirteen ways: mind map, logic chart, org chart, timeline, fishbone, bracket,
radial tree, graph, sentence diagram, board, matrix, outline document and tree table, with
relationship links between any two nodes and named fields (status, owner, due…) on any node.
Each map is one JSON file.

![Mind map](docs/screenshots/normal.png)

**Download:** ready-built copies for Windows (64-bit) and the Mac (Apple Silicon and Intel) are on
the [download page](https://lesliesrussell.github.io/mindproject/) and under
[Releases](https://github.com/lesliesrussell/mindproject/releases). Neither is signed, so each
system asks once before the first start; the page has the steps.

| | |
|---|---|
| ![Org chart](docs/screenshots/org-chart.png) | ![Timeline](docs/screenshots/timeline.png) |
| ![Fishbone](docs/screenshots/fishbone.png) | ![Board](docs/screenshots/board.png) |
| ![Matrix](docs/screenshots/matrix.png) | ![Relationship links](docs/screenshots/links.png) |
| ![Outline document](docs/screenshots/document.png) | ![Tree table](docs/screenshots/tree-table.png) |
| ![Bracket](docs/screenshots/bracket.png) | ![Radial tree](docs/screenshots/radial.png) |
| ![Sentence diagram](docs/screenshots/sentence.png) | |

## Install on macOS

Build a drag-to-install disk image on your Mac (needs Rust and the Xcode Command Line Tools;
no Apple Developer account, nothing is signed):

```sh
scripts/make-dmg.sh               # this Mac's architecture
scripts/make-dmg.sh --universal   # one app for Apple Silicon and Intel
```

This writes `dist/mind.app` and `dist/mind-<version>.dmg`. The disk image holds the app, an
Applications shortcut, an Examples folder and a read-me. Open it and drag mind to Applications.

The app is not notarized. A disk image you built yourself opens without warnings on the same
Mac. If you send it to someone else, macOS blocks the first open; `Read Me.txt` in the disk
image explains the one-time "Open Anyway" step (System Settings › Privacy & Security), or run
`xattr -dr com.apple.quarantine /Applications/mind.app`. If a downloaded copy reports that mind
"is damaged", rebuild with `--adhoc`, which adds an ad-hoc signature (no account or certificate).

Once installed, `.mind` files open in mind from Finder (double-click, or drag onto the Dock
icon), and the menu bar has Quit, New Window and Open Example.

**Examples** are installed inside the app. Press `Space x` (or File › Open Example…) to open
one: mind copies it to `~/Documents/mind examples/` first, so you edit your own copy and the
originals stay as they were. Opening the same example again reopens your copy.

## Install on Windows

Download `mind-windows-x64.zip` from [Releases](https://github.com/lesliesrussell/mindproject/releases/latest),
unzip it anywhere and run `mind.exe`; keep the `examples` folder next to it. The build is not
signed, so SmartScreen may stop the first start: More info › Run anyway. Everything that uses
Cmd on the Mac uses Ctrl on Windows (Ctrl+K palette, Ctrl+S save, Ctrl+B bold in notes); a few
Ctrl keys keep their vim meaning on the map (`Ctrl-R` redo, `Ctrl-O` jump back), and Ctrl+Y also
redoes. Settings live in `%APPDATA%\mindproject`. `mindctl.exe` is in the same folder; add the
folder to your PATH to use it from any terminal. To build it yourself on Windows: stable Rust with
the MSVC toolchain, then `cargo build --release -p mindproject -p mindctl`.

## Releases and the download page

`.github/workflows/release.yml` builds `mind-windows-x64.zip` on Windows and `mind-mac.dmg`
(universal, via `scripts/make-dmg.sh --universal --adhoc`) on macOS, and publishes both as a
GitHub release whenever a version tag is pushed:

```sh
git tag v0.6.0 && git push origin v0.6.0   # the tag must match the version in Cargo.toml
```

`.github/workflows/ci.yml` runs the tests on macOS and Windows on every push.
`.github/workflows/pages.yml` publishes `site/` (the download page, in the house style) with the
screenshots to GitHub Pages; turn it on once under Settings › Pages › Source: GitHub Actions.
The page links to `releases/latest/download/…`, so it never needs editing for a new version.

## Build and run

With [just](https://github.com/casey/just) (`brew install just`), `just` lists the common tasks:
`just build`, `just run [maps…]`, `just test`, `just clean`, `just dmg` (`just dmg --universal`
for both architectures), `just install` (builds the app, copies it to /Applications and links
mindctl into `~/.local/bin`), `just install-cli` (mindctl only, from source) and `just uninstall`.
The plain cargo commands below work too.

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
| Document | `Space l d` | Root is the title, top-level nodes are headings, then sub-headings and bullets; notes are paragraphs |
| Tree table | `Space l T` | The outline with a column per field; `h`/`l` move between cells, `i` edits one |
| Bracket | `Space l B` | A mirrored tree with every round in its own aligned column (tournaments, playoffs, elimination) |
| Radial | `Space l R` | Levels on rings around the root, each branch getting a share of the circle |
| Sentence diagram | `Space l S` | Reed–Kellogg: the root is the sentence, its words on a baseline, modifiers on slants below (see below) |
| Graph | `Space l g` | A force-directed network like Obsidian's graph: dots sized by level and children, labels under them, links pulling related nodes together. Drag a node to pull the network; it springs back when you let go |

**New map** (`Space n`, or `Cmd/Ctrl+N` for a new window) offers templates: mind map, logic
chart, org chart, timeline, fishbone (People, Methods, Machines, Materials, Measurements,
Environment), board (To do, In progress, Done), SWOT, priority matrix, empty matrix, document
(Background, Proposal, Next steps), project tracker (tree table with Status, Owner, Due),
bracket (eight entrants), radial map, graph and sentence diagram (an empty subject and verb).

**Fields:** any node can carry named values. `Space v` lists the selected node's fields; pick one
to edit it, or type a new name to add a field. Field names become the tree table's columns
(`:column Name` adds one, `:delcolumn Name` removes the column but keeps the values). Board cards
show their field values under the title, the Markdown export lists them, and `Space /` searches them.

In a **tree table**, `h`/`l` move between the title and field columns, `i` (or `S` to replace)
edits the cell, `Enter` saves and moves down, `Tab` saves and moves right — like a spreadsheet.
`Tab` and `Enter` in the title column still add a child or sibling.

**Sentence diagrams** are drawn the way they are taught in school (Reed–Kellogg). You diagram
the sentence yourself; the app draws the lines. Type the sentence as the root, then its words:

- The root's children sit on the baseline. By position the first is the subject, the second the
  verb and any after that are direct objects: a full bar before the verb, a half bar before an
  object, a backslash before a subject complement.
- A word's children hang below its line. By default they are modifiers (adjectives, adverbs,
  articles) on slants; a modifier's own children hang from a short ledge at the foot of its slant.
- `Space g` sets a word's role when its position doesn't say it: `s` subject, `v` verb,
  `o` direct object, `c` subject complement, `m` modifier, `p` preposition (its children are its
  objects, on a line at the foot of its slant), `i` indirect object (an empty slant under the verb),
  `j` conjunction, `0` back to the role from position. `:role preposition` does the same.
- A conjunction with children is a compound: the children split onto parallel lines that rejoin,
  with the conjunction beside a dashed line. Compound subjects, verbs, objects and complements
  work on the baseline; compound modifiers under a word. In a compound predicate, give each verb's
  object the direct-object role to keep it on that verb's line.
- The status line shows the selected word's role, marked "(position)" when it comes from
  position rather than `Space g`. Roles are stored as an ordinary `role` field, so they save,
  undo, copy and search like any other field.

Three examples ship with the app: modifiers, an indirect object and a prepositional phrase; a
compound subject and compound complement; and a compound predicate.

**Relationships:** `Space L` links the selected node to any other node, picked by name.
Links are drawn as dashed arrows; in mind maps they route around the outside of the tree.
`Space L` on the same pair removes the link.

**Links out of the map:** the same `Space L` also lists the nodes of your other maps (every map in
this map's folder and its subfolders, a few levels down, plus your recent maps) and the other files
in the folder tree. Type a URL, or the path of any file, to link to that. A node with links out of
the map shows `↗`, and selecting it lists them in the panel at the bottom (click one to follow it).
`g f` follows the link: a node in another map opens that map in this window (saving this one first)
with the node selected; a file opens in its default app; a URL opens in the browser. With several
links, `g f` asks which. `Ctrl-O` goes back to where you followed from, like vim's jump list, as many
times as you followed. `g f` also follows an ordinary link to another node in the same map.
`Space L` on the same target again removes the link. Paths are stored relative to the map's
folder, so a folder of maps can be moved or synced as a whole.

**Backlinks**, as in Obsidian: mind looks through the same maps (this folder tree and recent
maps) for links into the open map, and keeps looking every couple of seconds, so a link added or
removed in another map (in another window, by mindctl, or by sync) shows up here on its own. Only
maps whose file changed are read again. Select a node and the panel at the bottom lists
**Linked from**: every node, here or in another map, that links to it (links to the map as a whole
count for its root). Click one, or press `g b`, to go there; with several, `g b` asks which.
`Ctrl-O` comes back. The full-window note (`e`) shows the node's links and backlinks under the note.

## Themes

`Space T` (or `:theme`, or vim's `:colorscheme nord`) opens the theme list. Moving through it
previews each theme live; `Enter` keeps it, `Esc` goes back. The choice applies to every window,
is saved in `settings.json` in the settings folder, and is used for PNG, SVG and PDF exports.

![Themes](docs/screenshots/themes.png)

| Group | Themes |
|---|---|
| Follow the system | Auto (default): mind Light, or mind Dark when macOS is in dark mode |
| Light | mind Light, GitHub Light, Solarized Light, Gruvbox Light, Catppuccin Latte, One Light, Rosé Pine Dawn |
| Dark | mind Dark, GitHub Dark, Solarized Dark, Gruvbox Dark, Catppuccin Mocha, One Dark, Rosé Pine, Dracula, Nord, Tokyo Night, Monokai |
| Eye comfort and accessibility | Paper (warm sepia, for long reading), Night Shift (dark with very little blue, for evenings), High Contrast, High Contrast Dark (for low vision) |

Palettes come from their projects (Solarized by Ethan Schoonover; Gruvbox; Catppuccin; GitHub
Primer; Atom's One themes; Rosé Pine; Dracula; Nord; Tokyo Night; Monokai). Every text color is
held to WCAG AA contrast (4.5:1) against what it sits on; where an original accent fell short
(Solarized's accents on its light background, for example) it was darkened or lightened just
enough to pass, keeping its hue. `cargo test` checks all of them.

Paper and Night Shift cut glare and blue light for long sessions and late hours. They are about
comfort; the evidence that screen blue light itself harms eyes is weak, so they make no medical
claim.

## Ask Claude

`Space q` (or `:ask QUESTION`) asks Claude about the selected node: "what's missing here?",
"break this into steps", "add risks with a note on each", or a plain question. Claude sees the
top of the map, the path to the node and the node's whole branch, as the same compact outline
`mindctl` prints, and answers in a small line language (`say`, `add`, `sib`, `edit`, `mv`,
`rm`, `link`). Its edits arrive in one step, highlighted, with a bar: `Enter` keeps them, `Esc`
undoes them all (`u` would too), and carrying on keeps them. What Claude says appears in a
panel until `Esc`. Nodes Claude wrote carry a small spark until you rename them. While it
thinks, the status line counts the seconds; `Esc` stops it.

How mind reaches Claude (`:claude` shows it, saved in settings):

- `:claude code` (default) runs Claude Code (`claude -p`) in the background, on the Claude plan
  you are logged in with. It runs in an empty folder with no tools, and without
  `ANTHROPIC_API_KEY`, so it never switches to API billing. mind looks for `claude` on your PATH
  and in the usual install places; `:claude path /path/to/claude` sets it.
- `:claude api` calls the Claude API with `curl`, using a key from the macOS Keychain. Add the
  key once in Terminal (it prompts for it, so it never lands in your shell history):
  `security add-generic-password -s mind -a anthropic-api-key -w`. On Windows, set the
  `MIND_ANTHROPIC_API_KEY` environment variable to the key instead.
- `:claude model NAME` picks the model (`sonnet`, `opus`, a full model id); `:claude model
  default` goes back to the default.

## Motion and focus

The window animates: the view glides and zooms to the node you move to, nodes slide to their
new places when you add, move, fold or switch map types, and new nodes grow out of their
parent. On a graph the nodes sit on springs. `:motion off` turns animation off (saved with your
settings); pages, tables, boards and sentence diagrams change without sliding.

**Focus** (`Space h`, or `:focus on|off`) keeps the selected node's branch lit (its ancestors,
everything under it and anything it links to), fades the rest of the map, and puts a soft glow
around the selection. It follows the selection as you move and is saved with your settings.

**Zooming out** fades labels: leaves first, then top-level branches; a node whose label has
gone is drawn as a dot in its branch color, so a large map still shows its shape. The root and
the selected node always keep their labels. Exports are not affected by focus or zoom detail.

## Node styles

`Space S` (or `:style NAME`) changes how nodes are drawn, in every window. Like the theme, the
choice is saved in `settings.json` and used for PNG, SVG and PDF exports.

| Key | Style | Look |
|---|---|---|
| `c` | Classic (default) | Each map type's own look: plain text on mind maps, boxes on org charts and radial trees |
| `b` | Boxes | Every node in a box |
| `p` | Pills | Capsules outlined in the branch color |
| `e` | Bubbles | Ellipses outlined in the branch color |
| `u` | Underline | Text sitting on a line in its branch color; mind-map branches run along the lines |
| `t` | Text only | No frames at all |
| `k` | Cartoon | Boxes tinted with the branch color, thick outlines, hard shadows, heavier connectors |
| `h` | Hand-drawn | Wobbly double-stroked outlines and connectors in a handwriting font (Patrick Hand), pencil shading on the root and top-level branches, labels that sit a little unevenly, and paper grain behind it all |

The style restyles every node on mind maps, logic charts, org charts, radial trees and
brackets, and the events and fish head of timelines and fishbones (their lists stay as they
are). Board, matrix, document, tree table and sentence diagrams keep their layouts; Cartoon and
Hand-drawn still redraw board cards and matrix cells, and Hand-drawn uses its font everywhere.
The wobble of a hand-drawn node comes from its id, so it stays the same every time it is drawn.

## Notes

Every node can carry a note (`Space t`, or click the note panel). A `¶` on a node means it has one.
Notes are Markdown with a live preview, as in Obsidian: each line is styled as you type, and the
markup is hidden on every line except the one the caret is on, so you always edit the source but
read the result.

| Markdown | Shows as |
|---|---|
| `# ` to `###### ` | Headings (the first three in larger type) |
| `- `, `* `, `+ ` | Bullets; indent with spaces to nest |
| `- [ ] `, `- [x] ` | Tasks (☐ / ☑) |
| `1. ` | Numbered items |
| `> ` | Quotes |
| ```` ``` ```` | Code blocks (monospace, no styling inside) |
| `---` | A rule |
| `**bold**`, `*italic*`, `` `code` ``, `~~struck~~`, `[text](url)` | Inline styles |

`e` opens the selected node's note full-window: the map gives way to a page with the node's title
and path at the top, and the status line stays. `Esc` goes back to the map. `Space t` still opens the
smaller panel at the bottom; both editors take the same keys.

| Key | In a note |
|---|---|
| Arrows, `⌥←` `⌥→` | Move; up and down go by line |
| `Home` `End` / `⌘←` `⌘→`, `⌘↑` `⌘↓` | Start or end of the line, of the note |
| `⇧` + any of those, `⌘A` | Select; typing replaces the selection. Drag or shift-click also select |
| `⌘C` `⌘X` `⌘V` | Copy, cut, paste |
| `⌘Z`, `⌘⇧Z` | Undo, redo (a run of typing is one step) |
| `⌘B` `⌘I` `⌘E` `⌘⇧X` | Bold, italic, code, strikethrough: the selection or the word at the caret; again to remove |
| `⌘K` | Link: `[text]()` with the caret in the parentheses; on a URL, `[](url)` |
| `⌘1` … `⌘6`, `⌘0` | Heading level for the line (same level again, or `⌘0`, back to text) |
| `⌘M` `⌘O` `⌘T` `⌘⇧.` | Bullets, numbers (ordered), tasks, quote for the line or selected lines; again to remove |
| `⌘↩` | Check or uncheck a task (makes one from any other line) |
| `Enter` | New line, carrying on a list or quote; on an empty item, ends the list |
| `⇧Enter` | Plain new line |
| `Tab`, `⇧Tab` | Indent or outdent list items or selected lines (two spaces); elsewhere Tab types two spaces |
| `⌥↑` `⌥↓` | Move the line or selected lines up or down |
| `Esc` | Done |

Long notes scroll, following the caret. Claude's answers (`Space q`) are shown the same way.

Notes are stored as plain Markdown text in the `note` field, so `mindctl -n`, the Markdown export
and the Document map type all see exactly what you typed.

## Keys

Press `?` in the app for the full list. The essentials:

Whenever the selection lands on another node (by keys, search, `n`/`N`, the palette, adding or
deleting), the view centres it, above any panel open at the bottom. Typing in a node only
scrolls as far as needed to keep it in view, and clicking a node never moves the view.

| Normal mode | |
|---|---|
| `h j k l` / arrows | Move the selection. Mind maps follow the tree (on the left side `h` goes deeper); org charts go down to children and up to the parent; other types move to the nearest node on screen |
| `gg` | Select the root |
| `gf` | Follow the node's link (another node, a node in another map, a file or a URL) |
| `gb` | Go to a node that links here (backlinks) |
| `Ctrl-O` | Back to where the last link was followed from |
| `Tab` / `a` | Add a child and type its text |
| `Enter` / `o`, `Shift+Enter` / `O` | Add a sibling after / before |
| `i` `I` `S` | Rename (cursor at end / at start / replace) |
| `e` | Edit the note full-window (Markdown, live preview; `Esc` back to the map) |
| `dd` `yy` `p` `P` | Cut, copy, paste as child, paste as sibling |
| `Alt+h j k l` | Move the node: along its siblings reorders, across indents or outdents. Follows the diagram, so in an org chart `Alt+h`/`Alt+l` reorder |
| `za` `zc` `zo` `zM` `zR` | Fold toggle / fold / unfold / fold all / unfold all |
| `u` `Ctrl+r` | Undo, redo |
| `=` `+` `-` `0` `zz` | Zoom to fit; zoom in / out on the selected node (also `Cmd+=` / `Cmd+-`, 20%–400%); actual size; center the selection |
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
`:q` (close window), `:q!`, `:wq`, `:qa` (quit all), `:new`, `:win [path]` (new window),
`:version`.

**Tab completes in every dialog, the way vim's command line does.** `Tab` puts the first
candidate in the input and shows the others on a line underneath with the current one marked;
`Tab` again moves to the next, `Shift+Tab` to the previous, and going past either end brings back
what you typed. Any other key keeps the current text and carries on. It completes command names,
file and folder names (`:e ~/Doc` → `~/Documents/`, and the next `Tab` looks inside), the
arguments of `:theme`, `:colorscheme`, `:style`, `:role`, `:focus`, `:motion`, `:column` and
`:claude`, node names in find, move-to and link-to, field names, templates, themes and examples.

Leader (`Space`): `a` add child · `s` add sibling · `r` rename · `t` note · `L` link to… ·
`v` fields… · `d` delete · `f` fold · `F` fold all others · `c` color… · `m` move to… · `z` zoom to fit ·
`o` outline view · `l` map type… · `/` search all text · `T` theme… · `S` node style… · `h` focus · `q` ask Claude · `w` save · `e` export… · `n` new map… ·
`N` new window · `p` open recent… · `x` open example… · `P` print… · `?` all keys.

## Mouse

| | |
|---|---|
| Click | Select (and finish any edit in progress) |
| Double-click | Rename |
| Click inside text being edited | Move the caret there (node labels, cells, notes, the palette) |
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
| `t` | Plain text: the outline indented two spaces per level, notes as `> ` lines |
| `r` | RTF: title, headings, bullets and notes; opens in Pages, TextEdit and Word |
| `w` | Word (.docx): Title, Heading 1, Heading 2, then bullets; opens in Pages, Word, Google Docs |

The text, RTF and Word exports read the tree like the Document map type: the root is the title,
top-level nodes are headings, their children sub-headings, deeper nodes bullets. Notes become
paragraphs and fields a short "(name: value)" tail. For Pages, use RTF or Word: Apple's own
`.pages` format is undocumented, and Pages opens both directly.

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
  "columns": ["Owner"],
  "root": {
    "id": "4df5294d",
    "text": "v0.2 work",
    "children": [
      { "id": "d7a32d67", "text": "To do", "note": "Anything not started", "fields": { "Owner": "Sam" },
        "refs": [{ "to": "../plans/roadmap.mind#a81c09e2", "label": "Q1 goals" }, { "to": "spec.pdf" }] },
      { "id": "fae8eac6", "text": "Done", "color": 2, "folded": true, "children": [] }
    ]
  },
  "links": [{ "from": "d7a32d67", "to": "fae8eac6" }]
}
```

- `layout`: `balanced` (mind map), `right-tree`, `org-chart`, `timeline`, `fishbone`, `board`,
  `matrix`, `document`, `tree-table`, `bracket`, `radial`, `sentence`, `graph`.
- `columns`: field names shown as tree-table columns, in order. `fields` on a node holds the values.
- `color`: index into the branch palette (0 blue, 1 orange, 2 teal, 3 purple, 4 magenta,
  5 olive). Without it a node inherits its branch's color.
- `id`: stable per node; `links` refer to these ids. Links to ids that no longer exist are dropped on load.
- `note`: free text, searched by `Space /`.
- `refs`: links out of the map. `to` is `other.mind#id` (a node in another map), `other.mind`,
  the path of any file, or a URL; paths are relative to this map's folder (absolute for a map never
  saved). `label` is what it pointed at when linked, shown without opening the target.
- `ai`: `true` on a node Claude wrote (drawn with a small spark); renaming it by hand clears it.

Saving writes a temporary file and renames it over the target, so a crash can't leave half
a file. Maps with a path autosave 1.2 s after the last change. If the file changes on disk
and you have no unsaved changes, the map reloads; if you do, a bar offers `r` (reload theirs)
or `K` (keep yours and overwrite), and autosave pauses until you choose. A file that fails to
parse is never overwritten: the app shows the line and column and opens an empty map instead.

Closing a window saves its map. Quitting (`Cmd/Ctrl+Q`) saves every map that has a file and
puts unsaved untitled maps in `recovered/` in the settings folder, where Open recent
(`Space p`) lists them. The settings folder is `~/Library/Application Support/mindproject` on
macOS and `~/.config/mindproject` elsewhere (override with `MIND_CONFIG_DIR`).

## Command line (mindctl)

`mindctl` reads and edits maps from a terminal, a script or an AI agent, without opening the
app. It prints a map as an indented outline with short ids instead of JSON (about a quarter of
the size), and each edit is one command. It compiles the app's own `src/doc.rs`, so what it
writes is exactly what the app writes. It has no GUI dependencies and builds in seconds:

```sh
cargo install --path cli --root ~/.local   # puts mindctl in ~/.local/bin
scripts/mindctl --help            # or run it from the checkout; builds into .tools/ when needed
```

The macOS app bundle also carries it (`scripts/make-dmg.sh` builds both). After installing the
app, link it onto your PATH once:

```sh
mkdir -p ~/.local/bin
ln -sf /Applications/mind.app/Contents/MacOS/mindctl ~/.local/bin/mindctl
```

`~/.local/bin` is not on the macOS PATH by default; if `mindctl` isn't found, add
`export PATH="$HOME/.local/bin:$PATH"` to `~/.zshrc`.

```sh
mindctl examples                                  # list maps in a folder
mindctl examples/v0.3-tracker.mind -d 1           # outline, one level deep
mindctl map.mind add root Ship it -f Status=Todo  # prints the new node's id
mindctl map.mind edit 9e0 -t "Editing (done)" -f Owner=Leslie
mindctl map.mind mv 9e0 f88 --at 0
printf 'Goals\n  Fast\n  | under 1s\n' | mindctl map.mind paste root
printf 'add root Risks\nadd $ Scope creep\nrm 3f4\n' | mindctl map.mind batch
mindctl map.mind ref 9e0 ../plans/roadmap.mind#Q1 goals   # link out to a node of another map
mindctl map.mind ref 9e0 spec.pdf                         # or any file, or a URL
mindctl map.mind backlinks 9e0                            # what links to it, from maps nearby
```

```
@ layout=tree-table cols=Status,Owner,Due
ca9 v0.3
  9e0 Editing {Status=Done}
    531 Click places the caret {Due=Nov 25; Owner=Claude; Status=Done}
```

An id is the shortest unique prefix of the node's stored id (at least three characters); any
unique prefix, `root`, a node's exact text, or `$` (the node added last in this call) works
as input. `batch` applies one command per line and saves once; if any line fails, nothing is
saved. `paste` adds subtrees from the same outline format without ids. `mindctl --help` lists
every command. If the map is open in the app with no unsaved changes, the app reloads it.

## Code

| File | |
|---|---|
| `src/doc.rs` | Tree model, links, editing operations, JSON format, Markdown/OPML |
| `src/layout.rs` | The thirteen map types' layouts (graph: force-directed), connectors, frames and text blocks, link routing, navigation (pure, unit-tested) |
| `src/keys.rs` | Keymap tables, sequence and leader resolver, palette commands, ex commands, text editing and IME composition |
| `src/md.rs` | Live-preview Markdown for notes: line styles, inline styles, hidden markup and the display-to-source map (pure, unit-tested) |
| `src/search.rs` | Fuzzy matcher and full-text search with snippets |
| `src/app.rs` | App state machine: modes, undo, palette, templates, mouse operations, files, autosave, conflicts, recovery |
| `src/export.rs` | SVG from the layout; PNG and PDF from the SVG |
| `src/theme.rs` | The 22 themes, current theme, node style, bundled fonts; shared by the window and the exporters |
| `src/shape.rs` | Outlines for the drawn node styles (ellipse, underline, cartoon, hand-drawn) and rough connectors |
| `src/ai.rs` | Ask Claude: the outline Claude sees, the reply language, Claude Code and API requests |
| `src/outline.rs` | Plain text, RTF and Word (.docx) exports, with a small zip writer |
| `src/motion.rs` | Camera glide, sliding nodes, graph springs, focus fading and zoom detail (pure, unit-tested) |
| `src/view.rs` | GPUI rendering, mouse handling, platform input handler, windows |
| `src/main.rs` | Startup, menu bar, files opened from Finder |
| `build.rs` | Windows only: the icon and version details in `mind.exe` |
| `cli/` | `mindctl`, the command-line reader and editor (uses `src/doc.rs`) |
| `scripts/make-dmg.sh`, `packaging/macos/` | macOS app bundle and disk image (Info.plist registers `.mind` files) |
| `assets/icon/mind-1024.png` | App icon master; the script renders every size from it |

`cargo test` runs 110 tests: the format, every layout (no overlapping nodes in any type or node style, folded
or not), navigation, keys, both searches, export to all formats, and end-to-end app flows
(contrast of every theme, building maps by keys, mouse clicks and drag-and-drop, caret placement, Markdown notes and list continuation, templates, links, links to other maps and files, backlinks,
fields and table editing, undoing folds, autosave, external edits and the conflict path,
corrupt files, recovery on quit).

`MIND_SAMPLES=/tmp/s cargo test samples -- --ignored` renders five example maps in every node style
to PNG, plus the text, RTF and Word exports, for checking by eye.

`MIND_DEBUG_KEYS=1` prints each keystroke GPUI delivers, for debugging the keymap.

`patches/xattr` is a one-line fix for `xattr 0.2.3` (pulled in by GPUI) against current
`libc` on Linux. Remove the `[patch.crates-io]` entry once GPUI updates that dependency.

## Known limits

- PNG export refuses images larger than 16,000 px per side; use SVG or PDF for huge maps.
- Print hands a PDF to your viewer rather than opening the system print dialog directly.
- IME composition is exercised on Linux; it uses the same GPUI input handler on macOS but has not
  been tried there with a CJK input method yet.
- Sentence diagrams don't draw dependent clauses (the raised lines on dashed stilts) yet, and
  words beside a slant are written level rather than along it.

Fonts: Instrument Sans, IBM Plex Mono and Patrick Hand, bundled under the SIL Open Font License
(`assets/fonts/OFL-*.txt`).
