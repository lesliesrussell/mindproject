//! Modal key handling. Keys arrive as normalized tokens ("j", "J", ":",
//! "space", "enter", "ctrl-r", "alt-j", "cmd-s") and are resolved against
//! Normal-mode bindings, multi-key sequences (`dd`, `za`, `gg`) and the
//! Space leader menus. The same tables drive the leader panel, the help
//! sheet and the command palette, so what is shown is what is bound.

use crate::layout::Dir;

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Move(Dir),
    GoRoot,
    MoveNode(Dir),
    AddChild,
    AddSibling { after: bool },
    EditEnd,
    EditStart,
    EditReplace,
    EditNote,
    Cut,
    Yank,
    Paste { as_child: bool },
    Undo,
    Redo,
    ToggleFold,
    Fold,
    Unfold,
    FoldAll,
    UnfoldAll,
    FoldOthers,
    Center,
    ZoomIn,
    ZoomOut,
    ZoomFit,
    ZoomReset,
    OpenPalette(PaletteKind),
    SearchNext,
    SearchPrev,
    Save,
    SaveAs(String),
    Open(String),
    Export(ExportFormat),
    NewMap { force: bool },
    ToggleOutline,
    SetLayout(crate::doc::LayoutKind),
    SetColor(Option<u8>),
    Help,
    Quit { force: bool },
    SaveQuit,
    Reload,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum PaletteKind {
    Command,
    FindNode,
    FullText,
    MoveTo,
    OpenRecent,
    SaveAs,
    Open,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ExportFormat {
    Markdown,
    Opml,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Resolve {
    Action(Action),
    /// A sequence is in progress; the payload is what to show as pending.
    Pending,
    Leader(&'static Menu),
    Unbound,
}

#[derive(Debug)]
pub struct Menu {
    pub id: &'static str,
    pub title: &'static str,
    pub groups: &'static [Group],
}

impl PartialEq for Menu {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

#[derive(Debug)]
pub struct Group {
    pub name: &'static str,
    pub items: &'static [Item],
}

#[derive(Debug)]
pub struct Item {
    pub key: &'static str,
    pub label: &'static str,
    pub target: Target,
}

#[derive(Debug)]
pub enum Target {
    Act(fn() -> Action),
    Sub(&'static Menu),
    /// Shown for reference only (e.g. Esc).
    Info,
}

macro_rules! act {
    ($e:expr) => {
        Target::Act(|| $e)
    };
}

use crate::doc::LayoutKind;

pub static COLOR_MENU: Menu = Menu {
    id: "c",
    title: "Color",
    groups: &[Group {
        name: "Branch color",
        items: &[
            Item { key: "1", label: "Blue", target: act!(Action::SetColor(Some(0))) },
            Item { key: "2", label: "Orange", target: act!(Action::SetColor(Some(1))) },
            Item { key: "3", label: "Teal", target: act!(Action::SetColor(Some(2))) },
            Item { key: "4", label: "Purple", target: act!(Action::SetColor(Some(3))) },
            Item { key: "5", label: "Magenta", target: act!(Action::SetColor(Some(4))) },
            Item { key: "6", label: "Olive", target: act!(Action::SetColor(Some(5))) },
            Item { key: "0", label: "Automatic", target: act!(Action::SetColor(None)) },
        ],
    }],
};

pub static EXPORT_MENU: Menu = Menu {
    id: "e",
    title: "Export",
    groups: &[Group {
        name: "Export next to the map file",
        items: &[
            Item { key: "m", label: "Markdown outline", target: act!(Action::Export(ExportFormat::Markdown)) },
            Item { key: "o", label: "OPML", target: act!(Action::Export(ExportFormat::Opml)) },
        ],
    }],
};

pub static LAYOUT_MENU: Menu = Menu {
    id: "l",
    title: "Layout",
    groups: &[Group {
        name: "Layout",
        items: &[
            Item { key: "b", label: "Balanced", target: act!(Action::SetLayout(LayoutKind::Balanced)) },
            Item { key: "r", label: "Right tree", target: act!(Action::SetLayout(LayoutKind::RightTree)) },
        ],
    }],
};

pub static LEADER: Menu = Menu {
    id: "",
    title: "Space",
    groups: &[
        Group {
            name: "Node",
            items: &[
                Item { key: "a", label: "Add child", target: act!(Action::AddChild) },
                Item { key: "s", label: "Add sibling", target: act!(Action::AddSibling { after: true }) },
                Item { key: "r", label: "Rename", target: act!(Action::EditEnd) },
                Item { key: "t", label: "Edit note", target: act!(Action::EditNote) },
                Item { key: "d", label: "Delete", target: act!(Action::Cut) },
            ],
        },
        Group {
            name: "Branch",
            items: &[
                Item { key: "f", label: "Fold / unfold", target: act!(Action::ToggleFold) },
                Item { key: "F", label: "Fold all others", target: act!(Action::FoldOthers) },
                Item { key: "c", label: "Color…", target: Target::Sub(&COLOR_MENU) },
                Item { key: "m", label: "Move to…", target: act!(Action::OpenPalette(PaletteKind::MoveTo)) },
            ],
        },
        Group {
            name: "View",
            items: &[
                Item { key: "z", label: "Zoom to fit", target: act!(Action::ZoomFit) },
                Item { key: "o", label: "Outline view", target: act!(Action::ToggleOutline) },
                Item { key: "l", label: "Layout…", target: Target::Sub(&LAYOUT_MENU) },
                Item { key: "/", label: "Search all text", target: act!(Action::OpenPalette(PaletteKind::FullText)) },
            ],
        },
        Group {
            name: "File",
            items: &[
                Item { key: "w", label: "Save", target: act!(Action::Save) },
                Item { key: "e", label: "Export…", target: Target::Sub(&EXPORT_MENU) },
                Item { key: "n", label: "New map", target: act!(Action::NewMap { force: false }) },
                Item { key: "p", label: "Open recent…", target: act!(Action::OpenPalette(PaletteKind::OpenRecent)) },
            ],
        },
        Group {
            name: "Help",
            items: &[
                Item { key: "?", label: "All keys", target: act!(Action::Help) },
                Item { key: ":", label: "Command palette", target: act!(Action::OpenPalette(PaletteKind::Command)) },
                Item { key: "Esc", label: "Cancel", target: Target::Info },
            ],
        },
    ],
};

/// Normal-mode single keys and sequences. (keys, description, action)
pub static NORMAL: &[(&str, &str, fn() -> Action)] = &[
    ("h", "Select left", || Action::Move(Dir::Left)),
    ("j", "Select below", || Action::Move(Dir::Down)),
    ("k", "Select above", || Action::Move(Dir::Up)),
    ("l", "Select right", || Action::Move(Dir::Right)),
    ("left", "", || Action::Move(Dir::Left)),
    ("down", "", || Action::Move(Dir::Down)),
    ("up", "", || Action::Move(Dir::Up)),
    ("right", "", || Action::Move(Dir::Right)),
    ("g g", "Select the root", || Action::GoRoot),
    ("alt-h", "Move node left", || Action::MoveNode(Dir::Left)),
    ("alt-j", "Move node down", || Action::MoveNode(Dir::Down)),
    ("alt-k", "Move node up", || Action::MoveNode(Dir::Up)),
    ("alt-l", "Move node right", || Action::MoveNode(Dir::Right)),
    ("alt-left", "", || Action::MoveNode(Dir::Left)),
    ("alt-down", "", || Action::MoveNode(Dir::Down)),
    ("alt-up", "", || Action::MoveNode(Dir::Up)),
    ("alt-right", "", || Action::MoveNode(Dir::Right)),
    ("tab", "Add child", || Action::AddChild),
    ("enter", "Add sibling below", || Action::AddSibling { after: true }),
    ("shift-enter", "Add sibling above", || Action::AddSibling { after: false }),
    ("o", "Add sibling below", || Action::AddSibling { after: true }),
    ("O", "Add sibling above", || Action::AddSibling { after: false }),
    ("a", "Add child", || Action::AddChild),
    ("i", "Rename, cursor at end", || Action::EditEnd),
    ("A", "", || Action::EditEnd),
    ("f2", "", || Action::EditEnd),
    ("I", "Rename, cursor at start", || Action::EditStart),
    ("S", "Replace text", || Action::EditReplace),
    ("c c", "", || Action::EditReplace),
    ("d d", "Cut node and branch", || Action::Cut),
    ("y y", "Copy node and branch", || Action::Yank),
    ("p", "Paste as child", || Action::Paste { as_child: true }),
    ("P", "Paste as sibling", || Action::Paste { as_child: false }),
    ("u", "Undo", || Action::Undo),
    ("ctrl-r", "Redo", || Action::Redo),
    ("cmd-z", "", || Action::Undo),
    ("cmd-shift-z", "", || Action::Redo),
    ("z a", "Fold / unfold branch", || Action::ToggleFold),
    ("z c", "Fold branch", || Action::Fold),
    ("z o", "Unfold branch", || Action::Unfold),
    ("z M", "Fold everything", || Action::FoldAll),
    ("z R", "Unfold everything", || Action::UnfoldAll),
    ("z z", "Center selection", || Action::Center),
    ("=", "Zoom to fit", || Action::ZoomFit),
    ("+", "Zoom in", || Action::ZoomIn),
    ("-", "Zoom out", || Action::ZoomOut),
    ("0", "Actual size", || Action::ZoomReset),
    ("/", "Find node by name", || Action::OpenPalette(PaletteKind::FindNode)),
    (":", "Command palette", || Action::OpenPalette(PaletteKind::Command)),
    ("cmd-k", "", || Action::OpenPalette(PaletteKind::Command)),
    ("ctrl-k", "", || Action::OpenPalette(PaletteKind::Command)),
    ("n", "Next search result", || Action::SearchNext),
    ("N", "Previous search result", || Action::SearchPrev),
    ("?", "All keys", || Action::Help),
    ("cmd-s", "", || Action::Save),
    ("ctrl-s", "", || Action::Save),
    ("cmd-q", "", || Action::Quit { force: false }),
];

#[derive(Default, Debug)]
pub struct Resolver {
    pending: Vec<String>,
    /// Inside the leader: the current menu.
    menu: Option<&'static Menu>,
}

impl Resolver {
    pub fn pending_display(&self) -> String {
        let mut parts: Vec<String> = vec![];
        if let Some(m) = self.menu {
            parts.push("Space".into());
            if !m.id.is_empty() {
                parts.push(m.id.into());
            }
        }
        parts.extend(self.pending.iter().cloned());
        parts.join(" ")
    }

    pub fn leader(&self) -> Option<&'static Menu> {
        self.menu
    }

    pub fn reset(&mut self) {
        self.pending.clear();
        self.menu = None;
    }

    pub fn is_idle(&self) -> bool {
        self.pending.is_empty() && self.menu.is_none()
    }

    pub fn feed(&mut self, key: &str) -> Resolve {
        if key == "escape" {
            self.reset();
            return Resolve::Unbound;
        }
        if let Some(menu) = self.menu {
            for g in menu.groups {
                for it in g.items {
                    if it.key == key {
                        return match &it.target {
                            Target::Act(f) => {
                                self.reset();
                                Resolve::Action(f())
                            }
                            Target::Sub(m) => {
                                self.menu = Some(m);
                                Resolve::Leader(m)
                            }
                            Target::Info => {
                                self.reset();
                                Resolve::Unbound
                            }
                        };
                    }
                }
            }
            // Unknown key inside the leader: stay open so a typo does not
            // fall through into a Normal-mode command.
            return Resolve::Leader(menu);
        }
        if self.pending.is_empty() && key == "space" {
            self.menu = Some(&LEADER);
            return Resolve::Leader(&LEADER);
        }
        self.pending.push(key.to_string());
        let seq = self.pending.join(" ");
        let mut prefix = false;
        for (keys, _, f) in NORMAL {
            if *keys == seq {
                self.pending.clear();
                return Resolve::Action(f());
            }
            if keys.starts_with(&format!("{seq} ")) {
                prefix = true;
            }
        }
        if prefix {
            Resolve::Pending
        } else {
            self.pending.clear();
            Resolve::Unbound
        }
    }
}

/// A command shown in the `:` palette.
pub struct Command {
    pub name: &'static str,
    pub detail: &'static str,
    pub keys: &'static str,
    pub action: fn() -> Action,
}

pub static COMMANDS: &[Command] = &[
    Command { name: "write", detail: "Save the map", keys: "Space w", action: || Action::Save },
    Command { name: "saveas", detail: "Save to a new path", keys: ":saveas path", action: || Action::OpenPalette(PaletteKind::SaveAs) },
    Command { name: "edit", detail: "Open a .mind file by path", keys: ":e path", action: || Action::OpenPalette(PaletteKind::Open) },
    Command { name: "open-recent", detail: "Pick from recently opened maps", keys: "Space p", action: || Action::OpenPalette(PaletteKind::OpenRecent) },
    Command { name: "new", detail: "Start an empty map", keys: "Space n", action: || Action::NewMap { force: false } },
    Command { name: "reload", detail: "Discard changes and reload from disk", keys: ":e!", action: || Action::Reload },
    Command { name: "quit", detail: "Close the window", keys: ":q", action: || Action::Quit { force: false } },
    Command { name: "export markdown", detail: "Write the map as an indented Markdown outline", keys: "Space e m", action: || Action::Export(ExportFormat::Markdown) },
    Command { name: "export opml", detail: "Write the map as OPML for other outliners", keys: "Space e o", action: || Action::Export(ExportFormat::Opml) },
    Command { name: "find", detail: "Jump to a node by name", keys: "/", action: || Action::OpenPalette(PaletteKind::FindNode) },
    Command { name: "search", detail: "Search titles and notes", keys: "Space /", action: || Action::OpenPalette(PaletteKind::FullText) },
    Command { name: "add-child", detail: "Add a child to the selected node", keys: "Tab", action: || Action::AddChild },
    Command { name: "add-sibling", detail: "Add a sibling below the selected node", keys: "Enter", action: || Action::AddSibling { after: true } },
    Command { name: "rename", detail: "Edit the selected node's text", keys: "i", action: || Action::EditEnd },
    Command { name: "note", detail: "Edit the selected node's note", keys: "Space t", action: || Action::EditNote },
    Command { name: "delete", detail: "Cut the selected node and its branch", keys: "dd", action: || Action::Cut },
    Command { name: "move-to", detail: "Move the selected branch under another node", keys: "Space m", action: || Action::OpenPalette(PaletteKind::MoveTo) },
    Command { name: "undo", detail: "Undo the last change", keys: "u", action: || Action::Undo },
    Command { name: "redo", detail: "Redo", keys: "Ctrl+r", action: || Action::Redo },
    Command { name: "expand-all", detail: "Unfold every branch", keys: "zR", action: || Action::UnfoldAll },
    Command { name: "fold-all", detail: "Fold every branch", keys: "zM", action: || Action::FoldAll },
    Command { name: "fold-others", detail: "Fold everything except the selected path", keys: "Space F", action: || Action::FoldOthers },
    Command { name: "layout balanced", detail: "Branches on both sides of the root", keys: "Space l b", action: || Action::SetLayout(LayoutKind::Balanced) },
    Command { name: "layout right", detail: "All branches to the right of the root", keys: "Space l r", action: || Action::SetLayout(LayoutKind::RightTree) },
    Command { name: "outline", detail: "Switch between map and outline view", keys: "Space o", action: || Action::ToggleOutline },
    Command { name: "zoom fit", detail: "Fit the whole map in the window", keys: "=", action: || Action::ZoomFit },
    Command { name: "zoom reset", detail: "Actual size", keys: "0", action: || Action::ZoomReset },
    Command { name: "keys", detail: "Show every key binding", keys: "?", action: || Action::Help },
];

/// Parse a vim-style ex command typed in the `:` palette.
pub fn parse_ex(input: &str) -> Option<Action> {
    let s = input.trim();
    let (cmd, arg) = match s.split_once(char::is_whitespace) {
        Some((c, a)) => (c, a.trim()),
        None => (s, ""),
    };
    Some(match (cmd, arg.is_empty()) {
        ("w" | "write", true) => Action::Save,
        ("w" | "write" | "saveas" | "sav", false) => Action::SaveAs(arg.to_string()),
        ("q" | "quit", true) => Action::Quit { force: false },
        ("q!" | "quit!", true) => Action::Quit { force: true },
        ("wq" | "x", true) => Action::SaveQuit,
        ("e" | "edit" | "o" | "open", false) => Action::Open(arg.to_string()),
        ("e!", true) => Action::Reload,
        ("new" | "enew", true) => Action::NewMap { force: false },
        ("new!" | "enew!", true) => Action::NewMap { force: true },
        _ => return None,
    })
}

/// Text editing inside Insert mode.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextEdit {
    pub text: String,
    /// Byte offset, always on a char boundary.
    pub cursor: usize,
    pub multiline: bool,
}

pub enum EditOutcome {
    Changed,
    Moved,
    /// Enter (single-line): commit and add a sibling.
    CommitSibling,
    /// Tab: commit and add a child.
    CommitChild,
    /// Escape: commit and return to Normal.
    Commit,
    Ignored,
}

impl TextEdit {
    pub fn new(text: &str, at_end: bool, multiline: bool) -> Self {
        TextEdit { text: text.to_string(), cursor: if at_end { text.len() } else { 0 }, multiline }
    }

    fn prev(&self) -> usize {
        self.text[..self.cursor].char_indices().next_back().map(|(i, _)| i).unwrap_or(0)
    }
    fn next(&self) -> usize {
        self.text[self.cursor..].chars().next().map(|c| self.cursor + c.len_utf8()).unwrap_or(self.cursor)
    }
    fn word_left(&self) -> usize {
        let before = &self.text[..self.cursor];
        let trimmed = before.trim_end();
        match trimmed.rfind(char::is_whitespace) {
            Some(i) => i + 1,
            None => 0,
        }
    }
    fn word_right(&self) -> usize {
        let after = &self.text[self.cursor..];
        let skip_ws = after.len() - after.trim_start().len();
        let rest = &after[skip_ws..];
        let w = rest.find(char::is_whitespace).unwrap_or(rest.len());
        self.cursor + skip_ws + w
    }

    pub fn insert(&mut self, s: &str) {
        self.text.insert_str(self.cursor, s);
        self.cursor += s.len();
    }

    /// `key` is a normalized token; `typed` is the character it produces, if any.
    pub fn key(&mut self, key: &str, typed: Option<&str>) -> EditOutcome {
        match key {
            "escape" => return EditOutcome::Commit,
            "enter" if self.multiline => {
                self.insert("\n");
                return EditOutcome::Changed;
            }
            "enter" | "shift-enter" => return EditOutcome::CommitSibling,
            "tab" if !self.multiline => return EditOutcome::CommitChild,
            "backspace" => {
                if self.cursor == 0 {
                    return EditOutcome::Ignored;
                }
                let p = self.prev();
                self.text.replace_range(p..self.cursor, "");
                self.cursor = p;
                return EditOutcome::Changed;
            }
            "alt-backspace" | "ctrl-w" | "ctrl-backspace" => {
                let p = self.word_left();
                self.text.replace_range(p..self.cursor, "");
                self.cursor = p;
                return EditOutcome::Changed;
            }
            "cmd-backspace" | "ctrl-u" => {
                self.text.replace_range(..self.cursor, "");
                self.cursor = 0;
                return EditOutcome::Changed;
            }
            "delete" => {
                let n = self.next();
                self.text.replace_range(self.cursor..n, "");
                return EditOutcome::Changed;
            }
            "left" => self.cursor = self.prev(),
            "right" => self.cursor = self.next(),
            "alt-left" | "ctrl-left" => self.cursor = self.word_left(),
            "alt-right" | "ctrl-right" => self.cursor = self.word_right(),
            "home" | "cmd-left" | "ctrl-a" => self.cursor = 0,
            "end" | "cmd-right" | "ctrl-e" => self.cursor = self.text.len(),
            _ => {
                if let Some(t) = typed {
                    if !t.chars().any(|c| c.is_control()) {
                        self.insert(t);
                        return EditOutcome::Changed;
                    }
                }
                return EditOutcome::Ignored;
            }
        }
        EditOutcome::Moved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_keys_and_sequences() {
        let mut r = Resolver::default();
        assert_eq!(r.feed("j"), Resolve::Action(Action::Move(Dir::Down)));
        assert_eq!(r.feed("z"), Resolve::Pending);
        assert_eq!(r.pending_display(), "z");
        assert_eq!(r.feed("R"), Resolve::Action(Action::UnfoldAll));
        assert_eq!(r.feed("d"), Resolve::Pending);
        assert_eq!(r.feed("d"), Resolve::Action(Action::Cut));
        assert_eq!(r.feed("d"), Resolve::Pending);
        assert_eq!(r.feed("q"), Resolve::Unbound);
        assert!(r.is_idle());
    }

    #[test]
    fn leader_and_submenus() {
        let mut r = Resolver::default();
        assert!(matches!(r.feed("space"), Resolve::Leader(m) if m.title == "Space"));
        assert!(matches!(r.feed("e"), Resolve::Leader(m) if m.title == "Export"));
        assert_eq!(r.pending_display(), "Space e");
        assert!(matches!(r.feed("x"), Resolve::Leader(_)), "typo keeps the menu open");
        assert_eq!(r.feed("m"), Resolve::Action(Action::Export(ExportFormat::Markdown)));
        assert!(r.is_idle());
        r.feed("space");
        assert_eq!(r.feed("escape"), Resolve::Unbound);
        assert!(r.is_idle());
    }

    #[test]
    fn leader_keys_are_unique_per_menu() {
        for menu in [&LEADER, &COLOR_MENU, &EXPORT_MENU, &LAYOUT_MENU] {
            let mut keys: Vec<&str> = menu.groups.iter().flat_map(|g| g.items.iter().map(|i| i.key)).collect();
            let n = keys.len();
            keys.sort();
            keys.dedup();
            assert_eq!(n, keys.len(), "duplicate key in {}", menu.title);
        }
    }

    #[test]
    fn normal_bindings_unique_and_unambiguous() {
        let mut seen = std::collections::HashSet::new();
        for (k, _, _) in NORMAL {
            assert!(seen.insert(*k), "duplicate {k}");
        }
        // No single key that is also a sequence prefix.
        for (k, _, _) in NORMAL {
            for (other, _, _) in NORMAL {
                assert!(!other.starts_with(&format!("{k} ")), "{k} shadows {other}");
            }
        }
    }

    #[test]
    fn ex_commands() {
        assert_eq!(parse_ex("w"), Some(Action::Save));
        assert_eq!(parse_ex("w ~/maps/a.mind"), Some(Action::SaveAs("~/maps/a.mind".into())));
        assert_eq!(parse_ex("q!"), Some(Action::Quit { force: true }));
        assert_eq!(parse_ex("e  notes.mind "), Some(Action::Open("notes.mind".into())));
        assert_eq!(parse_ex("export"), None);
    }

    #[test]
    fn text_edit() {
        let mut t = TextEdit::new("Recent files", true, false);
        assert!(matches!(t.key("x", Some(",")), EditOutcome::Changed));
        t.insert(" pinned first");
        assert_eq!(t.text, "Recent files, pinned first");
        t.key("alt-backspace", None);
        assert_eq!(t.text, "Recent files, pinned ");
        t.key("home", None);
        t.key("delete", None);
        assert_eq!(t.text, "ecent files, pinned ");
        t.key("end", None);
        t.key("backspace", None);
        assert_eq!(t.text, "ecent files, pinned");
        // multibyte safety
        let mut u = TextEdit::new("café", true, false);
        u.key("backspace", None);
        assert_eq!(u.text, "caf");
        assert!(matches!(u.key("tab", None), EditOutcome::CommitChild));
        let mut n = TextEdit::new("a", true, true);
        n.key("enter", None);
        assert_eq!(n.text, "a\n");
    }
}
