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
    /// Edit the note full-window.
    EditNotePage,
    /// Follow the selected node's link (`g f`).
    FollowLink,
    /// Back to where the last followed link started (`Ctrl-O`).
    JumpBack,
    /// Go to a node that links to the selected one (`g b`).
    GoBacklink,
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
    Print,
    NewMap { force: bool },
    NewWindow(Option<String>),
    QuitApp,
    ToggleOutline,
    SetLayout(crate::doc::LayoutKind),
    SetColor(Option<u8>),
    /// Sentence-diagram role by name; "auto" or empty clears it.
    SetRole(String),
    /// "auto" or a theme name/slug.
    SetTheme(String),
    /// App-wide node style by name (see theme::NodeStyle).
    SetNodeStyle(String),
    /// Ask Claude about the selected node.
    AskClaude(String),
    /// :claude [code|api|model NAME|path PATH]
    ClaudeSetting(String),
    /// :version
    Version,
    /// Focus mode on or off (None toggles).
    SetFocus(Option<bool>),
    /// Animation on or off (None toggles).
    SetMotion(Option<bool>),
    /// Add a field name to the document's columns and edit it on the selection.
    AddField(String),
    /// Remove a column (values stay on the nodes).
    DelColumn(String),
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
    NewMap,
    LinkTo,
    Fields,
    Examples,
    Themes,
    /// A question for Claude about the selected node.
    AskClaude,
    /// Which of the node's links `g f` follows.
    Follow,
    /// Which node linking here `g b` goes to.
    LinkedFrom,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ExportFormat {
    Markdown,
    Opml,
    Text,
    Rtf,
    Docx,
    Svg,
    Png,
    Pdf,
}

impl ExportFormat {
    pub fn ext(self) -> &'static str {
        match self {
            ExportFormat::Markdown => "md",
            ExportFormat::Opml => "opml",
            ExportFormat::Text => "txt",
            ExportFormat::Rtf => "rtf",
            ExportFormat::Docx => "docx",
            ExportFormat::Svg => "svg",
            ExportFormat::Png => "png",
            ExportFormat::Pdf => "pdf",
        }
    }
    /// Formats drawn from the diagram rather than the outline.
    pub fn is_visual(self) -> bool {
        matches!(self, ExportFormat::Svg | ExportFormat::Png | ExportFormat::Pdf)
    }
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

pub static STYLE_MENU: Menu = Menu {
    id: "S",
    title: "Node style",
    groups: &[Group {
        name: "Every map, every window",
        items: &[
            Item { key: "c", label: "Classic", target: act!(Action::SetNodeStyle("classic".into())) },
            Item { key: "b", label: "Boxes", target: act!(Action::SetNodeStyle("boxes".into())) },
            Item { key: "p", label: "Pills", target: act!(Action::SetNodeStyle("pills".into())) },
            Item { key: "e", label: "Bubbles", target: act!(Action::SetNodeStyle("bubbles".into())) },
            Item { key: "u", label: "Underline", target: act!(Action::SetNodeStyle("underline".into())) },
            Item { key: "t", label: "Text only", target: act!(Action::SetNodeStyle("text".into())) },
            Item { key: "k", label: "Cartoon", target: act!(Action::SetNodeStyle("cartoon".into())) },
            Item { key: "h", label: "Hand-drawn", target: act!(Action::SetNodeStyle("sketch".into())) },
        ],
    }],
};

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
            Item { key: "p", label: "PNG image", target: act!(Action::Export(ExportFormat::Png)) },
            Item { key: "s", label: "SVG drawing", target: act!(Action::Export(ExportFormat::Svg)) },
            Item { key: "d", label: "PDF", target: act!(Action::Export(ExportFormat::Pdf)) },
            Item { key: "m", label: "Markdown outline", target: act!(Action::Export(ExportFormat::Markdown)) },
            Item { key: "o", label: "OPML", target: act!(Action::Export(ExportFormat::Opml)) },
            Item { key: "t", label: "Plain text", target: act!(Action::Export(ExportFormat::Text)) },
            Item { key: "r", label: "RTF (Pages, TextEdit)", target: act!(Action::Export(ExportFormat::Rtf)) },
            Item { key: "w", label: "Word document", target: act!(Action::Export(ExportFormat::Docx)) },
        ],
    }],
};

pub static ROLE_MENU: Menu = Menu {
    id: "g",
    title: "Sentence role",
    groups: &[
        Group {
            name: "Baseline",
            items: &[
                Item { key: "s", label: "Subject", target: act!(Action::SetRole("subject".into())) },
                Item { key: "v", label: "Verb", target: act!(Action::SetRole("verb".into())) },
                Item { key: "o", label: "Direct object", target: act!(Action::SetRole("direct object".into())) },
                Item { key: "c", label: "Subject complement", target: act!(Action::SetRole("subject complement".into())) },
            ],
        },
        Group {
            name: "Below the line",
            items: &[
                Item { key: "m", label: "Modifier", target: act!(Action::SetRole("modifier".into())) },
                Item { key: "p", label: "Preposition", target: act!(Action::SetRole("preposition".into())) },
                Item { key: "i", label: "Indirect object", target: act!(Action::SetRole("indirect object".into())) },
            ],
        },
        Group {
            name: "Compound",
            items: &[
                Item { key: "j", label: "Conjunction", target: act!(Action::SetRole("conjunction".into())) },
                Item { key: "0", label: "From position", target: act!(Action::SetRole(String::new())) },
            ],
        },
    ],
};

pub static LAYOUT_MENU: Menu = Menu {
    id: "l",
    title: "Draw this map as",
    groups: &[
        Group {
            name: "Trees",
            items: &[
                Item { key: "b", label: "Mind map", target: act!(Action::SetLayout(LayoutKind::Balanced)) },
                Item { key: "r", label: "Logic chart", target: act!(Action::SetLayout(LayoutKind::RightTree)) },
                Item { key: "o", label: "Org chart", target: act!(Action::SetLayout(LayoutKind::OrgChart)) },
            ],
        },
        Group {
            name: "Diagrams",
            items: &[
                Item { key: "t", label: "Timeline", target: act!(Action::SetLayout(LayoutKind::Timeline)) },
                Item { key: "f", label: "Fishbone", target: act!(Action::SetLayout(LayoutKind::Fishbone)) },
                Item { key: "B", label: "Bracket", target: act!(Action::SetLayout(LayoutKind::Bracket)) },
                Item { key: "R", label: "Radial", target: act!(Action::SetLayout(LayoutKind::Radial)) },
                Item { key: "g", label: "Graph", target: act!(Action::SetLayout(LayoutKind::Graph)) },
                Item { key: "S", label: "Sentence diagram", target: act!(Action::SetLayout(LayoutKind::Sentence)) },
            ],
        },
        Group {
            name: "Pages",
            items: &[
                Item { key: "k", label: "Board", target: act!(Action::SetLayout(LayoutKind::Board)) },
                Item { key: "x", label: "Matrix", target: act!(Action::SetLayout(LayoutKind::Matrix)) },
                Item { key: "d", label: "Document", target: act!(Action::SetLayout(LayoutKind::Document)) },
                Item { key: "T", label: "Tree table", target: act!(Action::SetLayout(LayoutKind::TreeTable)) },
            ],
        },
    ],
};

pub static LEADER: Menu = Menu {
    id: "",
    title: "Space",
    groups: &[
        Group {
            name: "Node",
            items: &[
                Item { key: "a", label: "Add child", target: act!(Action::AddChild) },
                Item { key: "q", label: "Ask Claude…", target: act!(Action::OpenPalette(PaletteKind::AskClaude)) },
                Item { key: "s", label: "Add sibling", target: act!(Action::AddSibling { after: true }) },
                Item { key: "r", label: "Rename", target: act!(Action::EditEnd) },
                Item { key: "t", label: "Edit note", target: act!(Action::EditNote) },
                Item { key: "v", label: "Fields…", target: act!(Action::OpenPalette(PaletteKind::Fields)) },
                Item { key: "L", label: "Link to node, map or file…", target: act!(Action::OpenPalette(PaletteKind::LinkTo)) },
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
                Item { key: "g", label: "Sentence role…", target: Target::Sub(&ROLE_MENU) },
            ],
        },
        Group {
            name: "View",
            items: &[
                Item { key: "z", label: "Zoom to fit", target: act!(Action::ZoomFit) },
                Item { key: "o", label: "Outline view", target: act!(Action::ToggleOutline) },
                Item { key: "l", label: "Map type…", target: Target::Sub(&LAYOUT_MENU) },
                Item { key: "/", label: "Search all text", target: act!(Action::OpenPalette(PaletteKind::FullText)) },
                Item { key: "T", label: "Theme…", target: act!(Action::OpenPalette(PaletteKind::Themes)) },
                Item { key: "S", label: "Node style…", target: Target::Sub(&STYLE_MENU) },
                Item { key: "h", label: "Focus (dim the rest)", target: act!(Action::SetFocus(None)) },
            ],
        },
        Group {
            name: "File",
            items: &[
                Item { key: "w", label: "Save", target: act!(Action::Save) },
                Item { key: "e", label: "Export…", target: Target::Sub(&EXPORT_MENU) },
                Item { key: "n", label: "New map…", target: act!(Action::NewMap { force: false }) },
                Item { key: "N", label: "New window", target: act!(Action::NewWindow(None)) },
                Item { key: "p", label: "Open recent…", target: act!(Action::OpenPalette(PaletteKind::OpenRecent)) },
                Item { key: "x", label: "Open example…", target: act!(Action::OpenPalette(PaletteKind::Examples)) },
                Item { key: "P", label: "Print…", target: act!(Action::Print) },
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
    ("g f", "Follow link (node, other map, file or URL)", || Action::FollowLink),
    ("ctrl-o", "Back to where the link was followed from", || Action::JumpBack),
    ("g b", "Go to a node that links here (backlinks)", || Action::GoBacklink),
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
    ("e", "Edit note, full window", || Action::EditNotePage),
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
    ("+", "Zoom in on the selection", || Action::ZoomIn),
    ("-", "Zoom out from the selection", || Action::ZoomOut),
    ("0", "Actual size", || Action::ZoomReset),
    ("cmd-=", "", || Action::ZoomIn),
    ("cmd-+", "", || Action::ZoomIn),
    ("cmd--", "", || Action::ZoomOut),
    ("cmd-0", "", || Action::ZoomReset),
    ("ctrl-=", "", || Action::ZoomIn),
    ("ctrl-+", "", || Action::ZoomIn),
    ("ctrl--", "", || Action::ZoomOut),
    ("ctrl-0", "", || Action::ZoomReset),
    ("/", "Find node by name", || Action::OpenPalette(PaletteKind::FindNode)),
    (":", "Command palette", || Action::OpenPalette(PaletteKind::Command)),
    ("cmd-k", "", || Action::OpenPalette(PaletteKind::Command)),
    ("ctrl-k", "", || Action::OpenPalette(PaletteKind::Command)),
    ("n", "Next search result", || Action::SearchNext),
    ("N", "Previous search result", || Action::SearchPrev),
    ("?", "All keys", || Action::Help),
    ("cmd-s", "", || Action::Save),
    ("ctrl-s", "", || Action::Save),
    ("cmd-q", "", || Action::QuitApp),
    ("ctrl-q", "", || Action::QuitApp),
    ("cmd-n", "", || Action::NewWindow(None)),
    ("ctrl-n", "", || Action::NewWindow(None)),
    ("cmd-p", "", || Action::Print),
    ("ctrl-p", "", || Action::Print),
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
    Command { name: "examples", detail: "Open a copy of one of the bundled example maps", keys: "Space x", action: || Action::OpenPalette(PaletteKind::Examples) },
    Command { name: "new", detail: "Start a new map from a template", keys: "Space n", action: || Action::NewMap { force: false } },
    Command { name: "window", detail: "Open a new window", keys: "Cmd+N", action: || Action::NewWindow(None) },
    Command { name: "reload", detail: "Discard changes and reload from disk", keys: ":e!", action: || Action::Reload },
    Command { name: "quit", detail: "Close this window", keys: ":q", action: || Action::Quit { force: false } },
    Command { name: "quit-all", detail: "Save every map and quit", keys: "Cmd+Q", action: || Action::QuitApp },
    Command { name: "export png", detail: "Render the diagram to a PNG image at 2x", keys: "Space e p", action: || Action::Export(ExportFormat::Png) },
    Command { name: "export svg", detail: "Write the diagram as an SVG drawing", keys: "Space e s", action: || Action::Export(ExportFormat::Svg) },
    Command { name: "export pdf", detail: "Write the diagram as a one-page PDF", keys: "Space e d", action: || Action::Export(ExportFormat::Pdf) },
    Command { name: "print", detail: "Open the diagram as a PDF in your viewer to print", keys: "Space P", action: || Action::Print },
    Command { name: "export markdown", detail: "Write the map as an indented Markdown outline", keys: "Space e m", action: || Action::Export(ExportFormat::Markdown) },
    Command { name: "export opml", detail: "Write the map as OPML for other outliners", keys: "Space e o", action: || Action::Export(ExportFormat::Opml) },
    Command { name: "export text", detail: "Write the map as an indented plain-text outline", keys: "Space e t", action: || Action::Export(ExportFormat::Text) },
    Command { name: "export rtf", detail: "Write headings and bullets as RTF (Pages, TextEdit, Word)", keys: "Space e r", action: || Action::Export(ExportFormat::Rtf) },
    Command { name: "export docx", detail: "Write headings and bullets as a Word document (also opens in Pages)", keys: "Space e w", action: || Action::Export(ExportFormat::Docx) },
    Command { name: "find", detail: "Jump to a node by name", keys: "/", action: || Action::OpenPalette(PaletteKind::FindNode) },
    Command { name: "search", detail: "Search titles and notes", keys: "Space /", action: || Action::OpenPalette(PaletteKind::FullText) },
    Command { name: "add-child", detail: "Add a child to the selected node", keys: "Tab", action: || Action::AddChild },
    Command { name: "add-sibling", detail: "Add a sibling below the selected node", keys: "Enter", action: || Action::AddSibling { after: true } },
    Command { name: "rename", detail: "Edit the selected node's text", keys: "i", action: || Action::EditEnd },
    Command { name: "note", detail: "Edit the selected node's note", keys: "Space t", action: || Action::EditNote },
    Command { name: "follow", detail: "Follow the node's link (node, other map, file or URL)", keys: "g f", action: || Action::FollowLink },
    Command { name: "backlinks", detail: "Go to a node that links here", keys: "g b", action: || Action::GoBacklink },
    Command { name: "back", detail: "Back to where the last link was followed from", keys: "Ctrl+O", action: || Action::JumpBack },
    Command { name: "note page", detail: "Edit the note full-window", keys: "e", action: || Action::EditNotePage },
    Command { name: "delete", detail: "Cut the selected node and its branch", keys: "dd", action: || Action::Cut },
    Command { name: "move-to", detail: "Move the selected branch under another node", keys: "Space m", action: || Action::OpenPalette(PaletteKind::MoveTo) },
    Command { name: "link", detail: "Draw a relationship to another node, or remove one", keys: "Space L", action: || Action::OpenPalette(PaletteKind::LinkTo) },
    Command { name: "undo", detail: "Undo the last change", keys: "u", action: || Action::Undo },
    Command { name: "redo", detail: "Redo", keys: "Ctrl+r", action: || Action::Redo },
    Command { name: "expand-all", detail: "Unfold every branch", keys: "zR", action: || Action::UnfoldAll },
    Command { name: "fold-all", detail: "Fold every branch", keys: "zM", action: || Action::FoldAll },
    Command { name: "fold-others", detail: "Fold everything except the selected path", keys: "Space F", action: || Action::FoldOthers },
    Command { name: "type mind-map", detail: "Branches on both sides of the root", keys: "Space l b", action: || Action::SetLayout(LayoutKind::Balanced) },
    Command { name: "type logic-chart", detail: "Everything flows to the right", keys: "Space l r", action: || Action::SetLayout(LayoutKind::RightTree) },
    Command { name: "type org-chart", detail: "Top-down tree of boxes", keys: "Space l o", action: || Action::SetLayout(LayoutKind::OrgChart) },
    Command { name: "type timeline", detail: "Top-level nodes are events along an axis", keys: "Space l t", action: || Action::SetLayout(LayoutKind::Timeline) },
    Command { name: "type fishbone", detail: "Root is the effect, branches are cause categories", keys: "Space l f", action: || Action::SetLayout(LayoutKind::Fishbone) },
    Command { name: "type board", detail: "Top-level nodes are columns of cards", keys: "Space l k", action: || Action::SetLayout(LayoutKind::Board) },
    Command { name: "type matrix", detail: "Top-level nodes are cells in a grid", keys: "Space l x", action: || Action::SetLayout(LayoutKind::Matrix) },
    Command { name: "type document", detail: "Headings and bullets, notes as paragraphs", keys: "Space l d", action: || Action::SetLayout(LayoutKind::Document) },
    Command { name: "type tree-table", detail: "The outline with a column per field", keys: "Space l T", action: || Action::SetLayout(LayoutKind::TreeTable) },
    Command { name: "type bracket", detail: "Mirrored rounds, for tournaments and playoffs", keys: "Space l B", action: || Action::SetLayout(LayoutKind::Bracket) },
    Command { name: "type radial", detail: "Levels on rings around the root", keys: "Space l R", action: || Action::SetLayout(LayoutKind::Radial) },
    Command { name: "type graph", detail: "A force-directed network of dots, like Obsidian's graph", keys: "Space l g", action: || Action::SetLayout(LayoutKind::Graph) },
    Command { name: "type sentence-diagram", detail: "Reed–Kellogg: the root is the sentence, its words on a baseline", keys: "Space l S", action: || Action::SetLayout(LayoutKind::Sentence) },
    Command { name: "role subject", detail: "Sentence diagram: before the full bar", keys: "Space g s", action: || Action::SetRole("subject".into()) },
    Command { name: "role verb", detail: "Sentence diagram: after the full bar", keys: "Space g v", action: || Action::SetRole("verb".into()) },
    Command { name: "role direct-object", detail: "Sentence diagram: after a half bar", keys: "Space g o", action: || Action::SetRole("direct object".into()) },
    Command { name: "role subject-complement", detail: "Sentence diagram: after a backslash", keys: "Space g c", action: || Action::SetRole("subject complement".into()) },
    Command { name: "role modifier", detail: "Sentence diagram: on a slant under its word", keys: "Space g m", action: || Action::SetRole("modifier".into()) },
    Command { name: "role preposition", detail: "Sentence diagram: slant, then its object on a line", keys: "Space g p", action: || Action::SetRole("preposition".into()) },
    Command { name: "role indirect-object", detail: "Sentence diagram: empty slant under the verb", keys: "Space g i", action: || Action::SetRole("indirect object".into()) },
    Command { name: "role conjunction", detail: "Sentence diagram: forks its children into a compound", keys: "Space g j", action: || Action::SetRole("conjunction".into()) },
    Command { name: "role auto", detail: "Sentence diagram: role from position", keys: "Space g 0", action: || Action::SetRole(String::new()) },
    Command { name: "fields", detail: "Edit the selected node's fields (status, owner, due…)", keys: "Space v", action: || Action::OpenPalette(PaletteKind::Fields) },
    Command { name: "column", detail: "Add a field column: :column Name (:delcolumn Name removes)", keys: ":column", action: || Action::OpenPalette(PaletteKind::Fields) },
    Command { name: "outline", detail: "Switch between map and outline view", keys: "Space o", action: || Action::ToggleOutline },
    Command { name: "theme", detail: "Pick a color theme: light, dark, eye comfort, or follow the system", keys: "Space T", action: || Action::OpenPalette(PaletteKind::Themes) },
    Command { name: "ask claude", detail: "Ask Claude about the selected node; its edits come back for review", keys: "Space q", action: || Action::OpenPalette(PaletteKind::AskClaude) },
    Command { name: "claude", detail: "Show how mind reaches Claude (:claude code, :claude api, :claude model NAME)", keys: ":claude", action: || Action::ClaudeSetting(String::new()) },
    Command { name: "focus", detail: "Keep the selected branch lit and fade the rest of the map", keys: "Space h", action: || Action::SetFocus(None) },
    Command { name: "motion", detail: "Turn animation (gliding camera, sliding nodes) on or off", keys: ":motion", action: || Action::SetMotion(None) },
    Command { name: "style classic", detail: "Nodes as each map type draws them", keys: "Space S c", action: || Action::SetNodeStyle("classic".into()) },
    Command { name: "style boxes", detail: "Every node in a box", keys: "Space S b", action: || Action::SetNodeStyle("boxes".into()) },
    Command { name: "style pills", detail: "Every node in a capsule outlined in its branch color", keys: "Space S p", action: || Action::SetNodeStyle("pills".into()) },
    Command { name: "style bubbles", detail: "Every node in an ellipse", keys: "Space S e", action: || Action::SetNodeStyle("bubbles".into()) },
    Command { name: "style underline", detail: "Text sitting on a line in its branch color", keys: "Space S u", action: || Action::SetNodeStyle("underline".into()) },
    Command { name: "style text", detail: "Text only, no frames", keys: "Space S t", action: || Action::SetNodeStyle("text".into()) },
    Command { name: "style cartoon", detail: "Tinted boxes, thick outlines, hard shadows", keys: "Space S k", action: || Action::SetNodeStyle("cartoon".into()) },
    Command { name: "style hand-drawn", detail: "Sketchy outlines and lines, handwriting font", keys: "Space S h", action: || Action::SetNodeStyle("sketch".into()) },
    Command { name: "zoom fit", detail: "Fit the whole map in the window", keys: "=", action: || Action::ZoomFit },
    Command { name: "zoom in", detail: "Zoom in on the selected node", keys: "+  Cmd+=", action: || Action::ZoomIn },
    Command { name: "zoom out", detail: "Zoom out, keeping the selected node centred", keys: "-  Cmd+-", action: || Action::ZoomOut },
    Command { name: "zoom reset", detail: "Actual size", keys: "0", action: || Action::ZoomReset },
    Command { name: "keys", detail: "Show every key binding", keys: "?", action: || Action::Help },
    Command { name: "version", detail: "Show which version of mind this is", keys: ":version", action: || Action::Version },
];

/// "" toggles; on/off and friends set.
fn on_off(arg: &str) -> Option<Option<bool>> {
    match arg.to_lowercase().as_str() {
        "" | "toggle" => Some(None),
        "on" | "yes" | "true" | "1" => Some(Some(true)),
        "off" | "no" | "false" | "0" => Some(Some(false)),
        _ => None,
    }
}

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
        ("win" | "window", true) => Action::NewWindow(None),
        ("win" | "window", false) => Action::NewWindow(Some(arg.to_string())),
        ("qa" | "qall", true) => Action::QuitApp,
        ("column" | "col" | "field", false) => Action::AddField(arg.to_string()),
        ("theme" | "colorscheme" | "colo", false) => Action::SetTheme(arg.to_string()),
        ("theme" | "colorscheme" | "colo", true) => Action::OpenPalette(PaletteKind::Themes),
        ("style", false) => Action::SetNodeStyle(arg.to_string()),
        ("ask", false) => Action::AskClaude(arg.to_string()),
        ("ask", true) => Action::OpenPalette(PaletteKind::AskClaude),
        ("claude", _) => Action::ClaudeSetting(arg.to_string()),
        ("version" | "ver", true) => Action::Version,
        ("focus", _) => Action::SetFocus(on_off(arg)?),
        ("motion" | "animation", _) => Action::SetMotion(on_off(arg)?),
        ("delcolumn" | "delcol", false) => Action::DelColumn(arg.to_string()),
        ("role", _) => Action::SetRole(arg.to_string()),
        ("new" | "enew", true) => Action::NewMap { force: false },
        ("new!" | "enew!", true) => Action::NewMap { force: true },
        _ => return None,
    })
}

/// Text editing inside Insert mode and the palette. Typed characters arrive
/// through `insert` (from the platform input method, so IME composition and
/// dead keys work); `key` handles only editing commands.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextEdit {
    pub text: String,
    /// Byte offset, always on a char boundary.
    pub cursor: usize,
    pub multiline: bool,
    /// Text being composed by an input method (byte range), shown underlined.
    pub marked: Option<std::ops::Range<usize>>,
    /// Other end of the selection (notes only); the selection runs from
    /// here to `cursor`.
    pub anchor: Option<usize>,
    /// Undo and redo snapshots (text, cursor) for this editing session.
    history: Vec<(String, usize)>,
    future: Vec<(String, usize)>,
    /// What the last snapshot was for, so a run of typing undoes as one.
    last_snap: Snap,
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Snap {
    #[default]
    Other,
    Typing,
    Deleting,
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
    /// Not an editing key: let the platform turn it into text.
    Ignored,
}

impl TextEdit {
    pub fn new(text: &str, at_end: bool, multiline: bool) -> Self {
        TextEdit { text: text.to_string(), cursor: if at_end { text.len() } else { 0 }, multiline, ..Default::default() }
    }

    /// The selected byte range, if anything is selected.
    pub fn selection(&self) -> Option<std::ops::Range<usize>> {
        let a = self.anchor.filter(|a| *a != self.cursor)?;
        Some(a.min(self.cursor)..a.max(self.cursor))
    }
    pub fn selected_text(&self) -> Option<String> {
        self.selection().map(|r| self.text[r].to_string())
    }
    /// Remove the selection; false when nothing was selected.
    pub fn delete_selection(&mut self) -> bool {
        let Some(r) = self.selection() else { return false };
        self.snap(Snap::Deleting);
        self.text.replace_range(r.clone(), "");
        self.cursor = r.start;
        self.anchor = None;
        true
    }

    /// Record the state before a change. Consecutive changes of the same
    /// kind (typing, deleting) share one snapshot.
    pub(crate) fn snap(&mut self, kind: Snap) {
        if kind == Snap::Other || kind != self.last_snap || self.history.is_empty() {
            self.history.push((self.text.clone(), self.cursor));
            if self.history.len() > 300 {
                self.history.remove(0);
            }
        }
        self.future.clear();
        self.last_snap = kind;
    }
    fn undo(&mut self) -> bool {
        let Some((t, c)) = self.history.pop() else { return false };
        self.future.push((std::mem::replace(&mut self.text, t), self.cursor));
        self.cursor = c.min(self.text.len());
        self.anchor = None;
        self.last_snap = Snap::Other;
        true
    }
    fn redo(&mut self) -> bool {
        let Some((t, c)) = self.future.pop() else { return false };
        self.history.push((std::mem::replace(&mut self.text, t), self.cursor));
        self.cursor = c.min(self.text.len());
        self.anchor = None;
        self.last_snap = Snap::Other;
        true
    }

    /// Move the caret by a movement key (`key` without any `shift-`);
    /// false if `key` is not a movement.
    fn movement(&mut self, key: &str) -> bool {
        let to = match key {
            "left" => self.prev(),
            "right" => self.next(),
            "alt-left" | "ctrl-left" => self.word_left(),
            "alt-right" | "ctrl-right" => self.word_right(),
            "up" if self.multiline => self.vertical(-1),
            "down" if self.multiline => self.vertical(1),
            "home" | "cmd-left" | "ctrl-a" if self.multiline => self.line_start(),
            "end" | "cmd-right" | "ctrl-e" if self.multiline => self.line_end(),
            "cmd-up" if self.multiline => 0,
            "cmd-down" if self.multiline => self.text.len(),
            "home" | "cmd-left" | "ctrl-a" => 0,
            "end" | "cmd-right" | "ctrl-e" => self.text.len(),
            _ => return false,
        };
        self.cursor = to;
        true
    }

    pub(crate) fn prev(&self) -> usize {
        self.text[..self.cursor].char_indices().next_back().map(|(i, _)| i).unwrap_or(0)
    }
    pub(crate) fn next(&self) -> usize {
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

    pub(crate) fn line_start(&self) -> usize {
        self.text[..self.cursor].rfind('\n').map(|i| i + 1).unwrap_or(0)
    }
    pub(crate) fn line_end(&self) -> usize {
        self.text[self.cursor..].find('\n').map(|i| self.cursor + i).unwrap_or(self.text.len())
    }

    /// Same column (in characters) on the line above (`-1`) or below (`1`);
    /// past the first or last line, the start or end of the text.
    fn vertical(&self, dir: i32) -> usize {
        let start = self.line_start();
        let col = self.text[start..self.cursor].chars().count();
        let target = if dir < 0 {
            if start == 0 {
                return 0;
            }
            self.text[..start - 1].rfind('\n').map(|i| i + 1).unwrap_or(0)
        } else {
            let end = self.line_end();
            if end == self.text.len() {
                return end;
            }
            end + 1
        };
        let line = &self.text[target..];
        let line = &line[..line.find('\n').unwrap_or(line.len())];
        target + line.char_indices().nth(col).map(|(i, _)| i).unwrap_or(line.len())
    }

    /// Enter in a note: a new line that carries on a list or quote. On an
    /// item with nothing after its marker, Enter ends the list instead.
    fn newline(&mut self) {
        let start = self.line_start();
        let line = &self.text[start..self.line_end()];
        let indent = line.len() - line.trim_start_matches(' ').len();
        let t = &line[indent..];
        let digits = t.bytes().take_while(|b| b.is_ascii_digit()).count();
        let marker: Option<String> = if let Some(m) = ["- [ ] ", "- [x] ", "- [X] ", "* [ ] ", "* [x] ", "- ", "* ", "+ ", "> "].iter().find(|m| t.starts_with(**m)) {
            Some(m.replace("[x]", "[ ]").replace("[X]", "[ ]"))
        } else if (1..=9).contains(&digits) && (t[digits..].starts_with(". ") || t[digits..].starts_with(") ")) {
            let n: u64 = t[..digits].parse().unwrap_or(0);
            Some(format!("{}{} ", n + 1, &t[digits..digits + 1]))
        } else {
            None
        };
        let Some(marker) = marker else { return self.insert("\n") };
        let own = if t.starts_with(|c: char| c.is_ascii_digit()) { digits + 2 } else { marker.len() };
        if t.len() <= own && self.cursor == self.line_end() {
            // Empty item: drop the marker and leave the list.
            self.snap(Snap::Other);
            self.text.replace_range(start..self.cursor, "");
            self.cursor = start;
            return;
        }
        self.insert(&format!("\n{}{marker}", " ".repeat(indent)));
    }

    /// Insert at the cursor (replacing any composition in progress).
    pub fn insert(&mut self, s: &str) {
        let range = self.marked.take().or(self.selection()).unwrap_or(self.cursor..self.cursor);
        self.replace(range, s, false);
    }

    /// Replace a byte range; with `mark`, the new text becomes the composition.
    pub fn replace(&mut self, range: std::ops::Range<usize>, s: &str, mark: bool) {
        let s: String = if self.multiline { s.to_string() } else { s.replace(['\n', '\r'], " ") };
        let start = range.start.min(self.text.len());
        let end = range.end.clamp(start, self.text.len());
        let typing = start == end && s.chars().count() == 1 && !s.chars().all(char::is_whitespace);
        self.snap(if typing { Snap::Typing } else { Snap::Other });
        self.anchor = None;
        self.text.replace_range(start..end, &s);
        self.cursor = start + s.len();
        self.marked = if mark && !s.is_empty() { Some(start..start + s.len()) } else { None };
    }

    // UTF-16 offsets, which is what platform input methods speak.
    pub fn to_utf16(&self, byte: usize) -> usize {
        self.text[..byte.min(self.text.len())].encode_utf16().count()
    }
    pub fn from_utf16(&self, u: usize) -> usize {
        let mut count = 0;
        for (i, ch) in self.text.char_indices() {
            if count >= u {
                return i;
            }
            count += ch.len_utf16();
        }
        self.text.len()
    }
    pub fn range_from_utf16(&self, r: &std::ops::Range<usize>) -> std::ops::Range<usize> {
        self.from_utf16(r.start)..self.from_utf16(r.end)
    }
    pub fn range_to_utf16(&self, r: &std::ops::Range<usize>) -> std::ops::Range<usize> {
        self.to_utf16(r.start)..self.to_utf16(r.end)
    }

    /// `key` is a normalized token.
    pub fn key(&mut self, key: &str) -> EditOutcome {
        self.marked = None;
        // Shift with a movement key extends the selection (notes only).
        let plain = key.replacen("shift-", "", 1);
        if self.multiline && plain != key {
            let before = self.cursor;
            let anchor = self.anchor;
            if self.movement(&plain) {
                self.anchor = Some(anchor.unwrap_or(before));
                return EditOutcome::Moved;
            }
        }
        if self.multiline && self.md_key(key) {
            return EditOutcome::Changed;
        }
        match key {
            "escape" => return EditOutcome::Commit,
            "cmd-z" => return if self.undo() { EditOutcome::Changed } else { EditOutcome::Moved },
            "cmd-shift-z" => return if self.redo() { EditOutcome::Changed } else { EditOutcome::Moved },
            "cmd-a" if self.multiline => {
                self.anchor = Some(0);
                self.cursor = self.text.len();
                return EditOutcome::Moved;
            }
            "enter" if self.multiline => {
                self.delete_selection();
                self.newline();
                return EditOutcome::Changed;
            }
            "shift-enter" if self.multiline => {
                self.insert("\n");
                return EditOutcome::Changed;
            }
            "backspace" | "shift-backspace" | "delete" | "alt-backspace" | "ctrl-w" | "ctrl-backspace" | "cmd-backspace" | "ctrl-u" if self.delete_selection() => {
                return EditOutcome::Changed;
            }
            "cmd-backspace" | "ctrl-u" if self.multiline => {
                let s = if self.cursor == self.line_start() { self.prev() } else { self.line_start() };
                self.snap(Snap::Other);
                self.text.replace_range(s..self.cursor, "");
                self.cursor = s;
                return EditOutcome::Changed;
            }
            "enter" | "shift-enter" => return EditOutcome::CommitSibling,
            "tab" if !self.multiline => return EditOutcome::CommitChild,
            "backspace" | "shift-backspace" => {
                if self.cursor == 0 {
                    return EditOutcome::Moved;
                }
                let p = self.prev();
                self.snap(Snap::Deleting);
                self.text.replace_range(p..self.cursor, "");
                self.cursor = p;
                return EditOutcome::Changed;
            }
            "alt-backspace" | "ctrl-w" | "ctrl-backspace" => {
                let p = self.word_left();
                self.snap(Snap::Other);
                self.text.replace_range(p..self.cursor, "");
                self.cursor = p;
                return EditOutcome::Changed;
            }
            "cmd-backspace" | "ctrl-u" => {
                self.snap(Snap::Other);
                self.text.replace_range(..self.cursor, "");
                self.cursor = 0;
                return EditOutcome::Changed;
            }
            "delete" => {
                let n = self.next();
                self.snap(Snap::Deleting);
                self.text.replace_range(self.cursor..n, "");
                return EditOutcome::Changed;
            }
            _ => {}
        }
        // A plain movement: collapse any selection to the side moved toward.
        if let Some(r) = self.selection() {
            match key {
                "left" | "up" => {
                    self.cursor = r.start;
                    self.anchor = None;
                    return EditOutcome::Moved;
                }
                "right" | "down" => {
                    self.cursor = r.end;
                    self.anchor = None;
                    return EditOutcome::Moved;
                }
                _ => {}
            }
        }
        if self.movement(key) {
            self.anchor = None;
            return EditOutcome::Moved;
        }
        EditOutcome::Ignored
    }
}

/// On Windows and Linux, Ctrl does what Cmd does on the Mac: a
/// `ctrl-…` token becomes its `cmd-…` twin, so the keymap (written for
/// the Mac) needs no second copy. A few Ctrl keys keep their own meaning:
/// vim's `Ctrl-R` (redo) and `Ctrl-O` (jump back) on the map, and the
/// word keys and `Ctrl-W` (delete word) in text. `Ctrl-Y` is redo.
/// `text` is true while a text field has the keyboard.
pub fn pc_keys(tok: &str, text: bool) -> String {
    let Some(rest) = tok.strip_prefix("ctrl-") else { return tok.to_string() };
    if rest == "y" {
        return "cmd-shift-z".into();
    }
    let keep: &[&str] = if text {
        &["left", "right", "backspace", "delete", "w", "shift-left", "shift-right"]
    } else {
        &["r", "o"]
    };
    if keep.contains(&rest) || rest.starts_with("alt-") {
        return tok.to_string();
    }
    format!("cmd-{rest}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctrl_is_cmd_on_a_pc() {
        assert_eq!(pc_keys("ctrl-b", true), "cmd-b");
        assert_eq!(pc_keys("ctrl-shift-z", true), "cmd-shift-z");
        assert_eq!(pc_keys("ctrl-y", false), "cmd-shift-z");
        assert_eq!(pc_keys("ctrl-left", true), "ctrl-left");
        assert_eq!(pc_keys("ctrl-w", true), "ctrl-w");
        assert_eq!(pc_keys("ctrl-w", false), "cmd-w");
        assert_eq!(pc_keys("ctrl-o", false), "ctrl-o");
        assert_eq!(pc_keys("ctrl-o", true), "cmd-o");
        assert_eq!(pc_keys("ctrl-r", false), "ctrl-r");
        assert_eq!(pc_keys("j", false), "j");
        assert_eq!(pc_keys("shift-enter", true), "shift-enter");
        // Every Cmd binding on the map is reachable with Ctrl.
        for (k, _, _) in NORMAL {
            if let Some(rest) = k.strip_prefix("cmd-") {
                assert_eq!(pc_keys(&format!("ctrl-{rest}"), false), *k);
            }
        }
    }

    #[test]
    fn note_editing_moves_by_line_and_continues_lists() {
        let mut e = TextEdit::new("abc\nde\nfghij", false, true);
        e.cursor = 2;
        e.key("down");
        assert_eq!(e.cursor, 6); // end of "de"
        e.key("down");
        assert_eq!(&e.text[e.cursor..], "hij");
        e.key("up");
        e.key("up");
        assert_eq!(e.cursor, 2);
        e.key("up");
        assert_eq!(e.cursor, 0);
        e.cursor = 5;
        e.key("end");
        assert_eq!(e.cursor, 6);
        e.key("home");
        assert_eq!(e.cursor, 4);

        let mut e = TextEdit::new("- one", true, true);
        e.key("enter");
        assert_eq!(e.text, "- one\n- ");
        e.key("enter");
        assert_eq!(e.text, "- one\n");
        let mut e = TextEdit::new("  9. nine", true, true);
        e.key("enter");
        assert_eq!(e.text, "  9. nine\n  10. ");
        let mut e = TextEdit::new("- [x] done", true, true);
        e.key("enter");
        assert_eq!(e.text, "- [x] done\n- [ ] ");
        let mut e = TextEdit::new("plain", true, true);
        e.key("enter");
        e.key("shift-enter");
        assert_eq!(e.text, "plain\n\n");
        // Titles are single-line and unchanged.
        let mut e = TextEdit::new("- title", true, false);
        assert!(matches!(e.key("enter"), EditOutcome::CommitSibling));
    }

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
        for menu in [&LEADER, &COLOR_MENU, &EXPORT_MENU, &LAYOUT_MENU, &ROLE_MENU] {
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
        assert!(matches!(t.key("x"), EditOutcome::Ignored), "plain keys are left to the input method");
        t.insert(",");
        t.insert(" pinned first");
        assert_eq!(t.text, "Recent files, pinned first");
        t.key("alt-backspace");
        assert_eq!(t.text, "Recent files, pinned ");
        t.key("home");
        t.key("delete");
        assert_eq!(t.text, "ecent files, pinned ");
        t.key("end");
        t.key("backspace");
        assert_eq!(t.text, "ecent files, pinned");
        // multibyte safety
        let mut u = TextEdit::new("café", true, false);
        u.key("backspace");
        assert_eq!(u.text, "caf");
        assert!(matches!(u.key("tab"), EditOutcome::CommitChild));
        let mut n = TextEdit::new("a", true, true);
        n.key("enter");
        assert_eq!(n.text, "a\n");
    }

    #[test]
    fn composition_and_utf16() {
        // Typing é with a dead key: the accent is composed first, then replaced.
        let mut t = TextEdit::new("caf", true, false);
        let at = t.cursor;
        t.replace(at..at, "´", true);
        assert_eq!(t.marked, Some(3..5));
        t.insert("é");
        assert_eq!(t.text, "café");
        assert_eq!(t.marked, None);
        // UTF-16 offsets around a character outside the BMP
        let t = TextEdit::new("a😀b", true, false);
        assert_eq!(t.to_utf16(t.text.len()), 4);
        assert_eq!(t.from_utf16(3), "a😀".len());
        // pasted newlines become spaces in single-line text
        let mut s = TextEdit::new("", true, false);
        s.insert("two\nlines");
        assert_eq!(s.text, "two lines");
    }
}
