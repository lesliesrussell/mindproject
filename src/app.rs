//! Application state and behaviour, independent of the UI toolkit. The GPUI
//! view feeds it key tokens and timer ticks and renders what it holds.

use crate::doc::{self, Doc, LayoutKind, NodeId, Ref, RefTarget, Subtree};
use crate::keys::{self, Action, EditOutcome, ExportFormat, PaletteKind, Resolve, Resolver, TextEdit};
use crate::layout::{self, Dir, Flow, Layout, Measure, Side};
use crate::search::{self, NodeHit};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Mode {
    Normal,
    Insert,
    Palette,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum EditTarget {
    Title(NodeId),
    Note(NodeId),
}

/// Editing a named field is tracked separately because the name is a String.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldEdit {
    pub node: NodeId,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Ex(Action, String),
    Command(usize, Vec<usize>),
    Node(NodeHit),
    Path(PathBuf, Vec<usize>),
    Template(usize, Vec<usize>),
    /// A field of the palette's node: name, marks, current value.
    Field(String, Vec<usize>, String),
    /// A theme (index, or theme::AUTO) and marks on its name.
    Theme(usize, Vec<usize>),
    /// A bundled example: file, marks on its title, title, map type name.
    Example(PathBuf, Vec<usize>, String, &'static str),
    /// Something outside this map (a node in another map, a file, a URL),
    /// with marks on its label.
    Ext(ExtTarget, Vec<usize>),
}

/// Something outside the current map that `Space L` can link a node to,
/// or that `g f` follows.
#[derive(Clone, Debug, PartialEq)]
pub struct ExtTarget {
    /// The ref as stored (`../b.mind#uid`, `spec.pdf`, a URL).
    pub to: String,
    pub label: String,
    /// Where it is, for the palette: the map or folder, or "web".
    pub place: String,
    pub kind: ExtKind,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ExtKind {
    MapNode,
    File,
    Url,
    /// A node (here or in another map) that links to the selected one.
    Backlink,
}

impl ExtTarget {
    pub fn from_ref(r: &Ref, map: Option<&Path>) -> Self {
        let (kind, place) = match r.target(map) {
            RefTarget::Url(_) => (ExtKind::Url, "web".to_string()),
            RefTarget::Map(..) => (ExtKind::MapNode, r.to.split('#').next().unwrap_or("").to_string()),
            RefTarget::File(_) => (ExtKind::File, r.to.rsplit_once('/').map(|(d, _)| d.to_string()).unwrap_or_else(|| ".".into())),
        };
        let label = if r.label.is_empty() { r.to.clone() } else { r.label.clone() };
        ExtTarget { to: r.to.clone(), label, place, kind }
    }
}


pub struct Palette {
    pub kind: PaletteKind,
    pub input: TextEdit,
    pub rows: Vec<Row>,
    pub sel: usize,
    origin: NodeId,
    /// Theme choice when the palette opened, restored on Esc after previews.
    origin_theme: usize,
    folds: Vec<(NodeId, bool)>,
    /// Tab completion in progress, vim style.
    pub wild: Option<Wild>,
    /// Outside targets, gathered when a link palette opens.
    pub ext: Vec<ExtTarget>,
}

/// Vim-style completion: Tab puts the next candidate in the input, Shift+Tab
/// the previous one; past either end it comes back to what you typed. Any
/// other key keeps the current text and ends the cycle.
#[derive(Clone, Debug, PartialEq)]
pub struct Wild {
    /// What was typed before the first Tab.
    pub original: String,
    pub items: Vec<String>,
    /// The candidate in the input; None means the original.
    pub pos: Option<usize>,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Tone {
    Info,
    Error,
}

pub struct Search {
    pub query: String,
    pub hits: Vec<NodeId>,
    pub idx: usize,
}

/// Tallest the note panel's text area gets before it scrolls, for a window
/// `vh` pixels high.
pub fn note_body_max(vh: f32) -> f32 {
    (vh * 0.42).clamp(160.0, 400.0)
}

pub struct App {
    pub doc: Doc,
    pub path: Option<PathBuf>,
    pub selected: NodeId,
    pub mode: Mode,
    pub resolver: Resolver,
    pub edit: Option<(EditTarget, TextEdit)>,
    /// Set while editing a field; `edit` then holds a placeholder target.
    pub field_edit: Option<FieldEdit>,
    /// Tree table: 0 is the title column, 1.. are field columns.
    pub col: usize,
    edit_is_new: bool,
    edit_original: String,
    undo: Vec<(Doc, NodeId)>,
    redo: Vec<(Doc, NodeId)>,
    clipboard: Option<Subtree>,
    pub palette: Option<Palette>,
    pub help: bool,
    pub outline: bool,
    /// The note being edited fills the window instead of the bottom panel.
    pub note_page: bool,
    pub zoom: f32,
    /// Map coordinate shown at the viewport center.
    pub camera: (f32, f32),
    pub follow: bool,
    /// The node the view was last arranged around. When the selection moves
    /// to another node by keys, search or palette, the view centres on it;
    /// edits to the same node only scroll as far as needed.
    pub placed: Option<NodeId>,
    pub fit_pending: bool,
    pub layout: Layout,
    pub dirty: bool,
    last_edit: Instant,
    saved_json: String,
    disk_mtime: Option<SystemTime>,
    pub conflict: bool,
    pub banner: Option<String>,
    /// A question to Claude in flight.
    pub ai_job: Option<crate::ai::Job>,
    /// A reply that arrived while you were typing; applied when you finish.
    ai_pending: Option<(crate::ai::Job, String)>,
    /// Claude's last edits, waiting for Enter (keep) or Esc (undo).
    pub ai_review: Option<AiReview>,
    /// What Claude said, shown in a panel until Esc.
    pub ai_reply: Option<String>,
    pub message: Option<(String, Tone, Instant)>,
    pub search: Option<Search>,
    pub recent: Vec<PathBuf>,
    /// Close this window.
    pub quit: bool,
    /// Quit the whole app (every window saves first).
    pub quit_app: bool,
    /// The theme changed: every window must redraw.
    pub theme_changed: bool,
    /// Ask the view to open another window, optionally with a file.
    pub new_window: Option<Option<PathBuf>>,
    /// Where `g f` came from, for `Ctrl-O`: map (None: never saved) and node id.
    jumps: Vec<(Option<PathBuf>, String)>,
    /// Links into this map from other maps, kept current by `tick`.
    backlinks: Vec<doc::Backlink>,
    /// Per other map: (modified time, size) when read, and its links into
    /// `bl_for`. Only maps whose file changed are read again.
    bl_cache: std::collections::HashMap<PathBuf, BacklinkCache>,
    bl_for: Option<PathBuf>,
    bl_checked: Option<Instant>,
    /// Files and URLs handed to the system to open (tests read this; the
    /// real opening is skipped under test).
    pub opened: Vec<String>,
    pub visual_job: Option<VisualJob>,
    config_dir: Option<PathBuf>,
    /// Bundled examples (None when the app has none, e.g. a bare binary).
    pub examples: Option<PathBuf>,
    /// Where example copies go.
    pub example_copies: PathBuf,
}

/// Starting points offered by "New map".
pub struct Template {
    pub name: &'static str,
    pub detail: &'static str,
    pub kind: LayoutKind,
    pub branches: &'static [&'static str],
    /// Field columns (tree table, board cards).
    pub columns: &'static [&'static str],
    /// Deeper starting structure, when branches are not enough.
    pub build: Option<fn(&mut Doc)>,
}

fn bracket_template(d: &mut Doc) {
    for (s, qs) in [("Semi-final A", [1, 2]), ("Semi-final B", [3, 4])] {
        let semi = d.add_child(d.root, s);
        for q in qs {
            let qf = d.add_child(semi, &format!("Quarter-final {q}"));
            d.add_child(qf, &format!("Entrant {}", q * 2 - 1));
            d.add_child(qf, &format!("Entrant {}", q * 2));
        }
    }
}

pub static TEMPLATES: &[Template] = &[
    Template { name: "Mind map", detail: "Ideas branching from a central topic", kind: LayoutKind::Balanced, branches: &[], columns: &[], build: None },
    Template { name: "Logic chart", detail: "A tree that reads left to right", kind: LayoutKind::RightTree, branches: &[], columns: &[], build: None },
    Template { name: "Org chart", detail: "Teams and reporting lines, top down", kind: LayoutKind::OrgChart, branches: &[], columns: &[], build: None },
    Template { name: "Timeline", detail: "Events in order along an axis, details above and below", kind: LayoutKind::Timeline, branches: &[], columns: &[], build: None },
    Template {
        name: "Fishbone",
        detail: "Causes of a problem, grouped by category",
        kind: LayoutKind::Fishbone,
        branches: &["People", "Methods", "Machines", "Materials", "Measurements", "Environment"],
        columns: &[],
        build: None,
    },
    Template { name: "Board", detail: "Columns of cards", kind: LayoutKind::Board, branches: &["To do", "In progress", "Done"], columns: &[], build: None },
    Template { name: "SWOT", detail: "Strengths, weaknesses, opportunities, threats", kind: LayoutKind::Matrix, branches: &["Strengths", "Weaknesses", "Opportunities", "Threats"], columns: &[], build: None },
    Template {
        name: "Priority matrix",
        detail: "Sort tasks by urgency and importance",
        kind: LayoutKind::Matrix,
        branches: &["Urgent and important", "Important, not urgent", "Urgent, not important", "Neither"],
        columns: &[],
        build: None,
    },
    Template { name: "Matrix", detail: "An empty grid of cells", kind: LayoutKind::Matrix, branches: &[], columns: &[], build: None },
    Template {
        name: "Document",
        detail: "Headings, points and notes as paragraphs; exports as Markdown or PDF",
        kind: LayoutKind::Document,
        branches: &["Background", "Proposal", "Next steps"],
        columns: &[],
        build: None,
    },
    Template {
        name: "Project tracker",
        detail: "Tree table of tasks with status, owner and due date",
        kind: LayoutKind::TreeTable,
        branches: &["Plan", "Build", "Launch"],
        columns: &["Status", "Owner", "Due"],
        build: None,
    },
    Template { name: "Bracket", detail: "Eight entrants, quarter-finals to final", kind: LayoutKind::Bracket, branches: &[], columns: &[], build: Some(bracket_template) },
    Template { name: "Radial map", detail: "Ideas on rings around a central topic", kind: LayoutKind::Radial, branches: &[], columns: &[], build: None },
    Template { name: "Graph", detail: "Ideas as a floating network of dots and links", kind: LayoutKind::Graph, branches: &[], columns: &[], build: None },
    Template {
        name: "Sentence diagram",
        detail: "Reed–Kellogg: type the sentence as the root, then its words",
        kind: LayoutKind::Sentence,
        branches: &["", ""],
        columns: &[],
        build: None,
    },
];

/// Where a dragged node lands relative to the node it is dropped on.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum DropPos {
    Before,
    After,
    Child,
}

/// A diagram export the view must render (it owns text measurement).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct VisualJob {
    pub format: ExportFormat,
    pub print: bool,
}

const AUTOSAVE_AFTER: Duration = Duration::from_millis(1200);
/// A map's (modified time, size) when last read, and its links into the open map.
type BacklinkCache = (Option<(SystemTime, u64)>, Vec<doc::Backlink>);

/// How often other maps are checked for new or removed links into this one.
const BACKLINKS_EVERY: Duration = Duration::from_secs(2);
const MESSAGE_FOR: Duration = Duration::from_secs(4);
const UNDO_LIMIT: usize = 300;

pub fn expand_path(s: &str) -> PathBuf {
    let s = s.trim();
    if let Some(rest) = s.strip_prefix("~/").or_else(|| s.strip_prefix("~\\")) {
        if let Some(home) = doc::home_dir() {
            return home.join(rest);
        }
    }
    let p = PathBuf::from(s);
    if p.is_relative() {
        if let Ok(cwd) = std::env::current_dir() {
            return cwd.join(p);
        }
    }
    p
}

pub fn display_path(p: &Path) -> String {
    if let Some(home) = doc::home_dir() {
        if let Ok(rest) = p.strip_prefix(home) {
            return format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display());
        }
    }
    p.display().to_string()
}

/// Where the bundled example maps are: next to the binary inside a macOS
/// app bundle (Contents/Resources/examples), beside it (the Windows zip),
/// in a Unix-style install (share/mind/examples), or in the source tree
/// when run with cargo.
pub fn examples_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("MIND_EXAMPLES_DIR") {
        return Some(PathBuf::from(d));
    }
    let exe = std::env::current_exe().ok()?;
    let bin = exe.parent()?;
    [bin.join("../Resources/examples"), bin.join("examples"), bin.join("../share/mind/examples"), bin.join("../../examples")]
        .into_iter()
        .find(|p| p.is_dir())
        .and_then(|p| p.canonicalize().ok())
}

/// Where opened examples are copied so they can be edited and autosaved.
pub fn example_copies_dir() -> PathBuf {
    let home = doc::home_dir().unwrap_or_else(|| PathBuf::from("."));
    let docs = home.join("Documents");
    if docs.is_dir() {
        docs.join("mind examples")
    } else {
        home.join("mind examples")
    }
}

/// Example files with their title and map type, sorted by title.
pub fn list_examples(dir: &Path) -> Vec<(PathBuf, String, LayoutKind)> {
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    let mut out: Vec<(PathBuf, String, LayoutKind)> = rd
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().map(|x| x == "mind").unwrap_or(false))
        .filter_map(|p| {
            let d = Doc::load(&p).ok()?;
            let title = d.get(d.root).text.clone();
            Some((p, title, d.layout))
        })
        .collect();
    out.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
    out
}

/// Ex commands offered by Tab when nothing in the list matches better.
const EX_COMMANDS: &[&str] = &[
    "write", "saveas", "edit", "quit", "wq", "qall", "new", "window", "column", "delcolumn", "theme", "colorscheme", "style", "role", "ask", "claude",
    "focus", "motion", "version",
];

fn dedup_keep_order(v: &mut Vec<String>) {
    let mut seen = std::collections::HashSet::new();
    v.retain(|s| seen.insert(s.clone()));
}

/// The text that names a palette row (what Tab puts in the input).
fn row_text(doc: &Doc, r: &Row) -> Option<String> {
    Some(match r {
        Row::Ex(..) => return None,
        Row::Command(i, _) => keys::COMMANDS[*i].name.to_string(),
        Row::Node(h) => doc.contains(h.id).then(|| doc.get(h.id).text.replace('\n', " "))?,
        Row::Path(p, _) => display_path(p),
        Row::Template(i, _) => TEMPLATES[*i].name.to_string(),
        Row::Field(name, ..) => name.clone(),
        Row::Theme(i, _) => {
            if *i == crate::theme::AUTO {
                "Auto".to_string()
            } else {
                crate::theme::THEMES[*i].name.to_string()
            }
        }
        Row::Example(_, _, title, _) => title.clone(),
        Row::Ext(t, _) => t.label.clone(),
    })
}

/// File-name completion like vim's: entries of the typed folder that start
/// with the typed name (any case), folders first and ending in "/", hidden
/// ones only when the name starts with ".". Keeps a leading ~ as typed.
pub fn path_completions(typed: &str) -> Vec<String> {
    // Windows paths may use either separator.
    let (dir_part, name) = match typed.rfind(|c| c == '/' || (cfg!(windows) && c == '\\')) {
        Some(i) => (&typed[..=i], &typed[i + 1..]),
        None => ("", typed),
    };
    let dir = if dir_part.is_empty() { std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")) } else { expand_path(dir_part) };
    let Ok(entries) = std::fs::read_dir(&dir) else { return vec![] };
    let low = name.to_lowercase();
    let mut dirs = vec![];
    let mut files = vec![];
    for e in entries.flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if n.starts_with('.') && !name.starts_with('.') {
            continue;
        }
        if !n.to_lowercase().starts_with(&low) {
            continue;
        }
        let is_dir = e.path().is_dir();
        if is_dir {
            dirs.push(format!("{dir_part}{n}/"));
        } else if n.ends_with(".mind") {
            files.push(format!("{dir_part}{n}"));
        }
    }
    dirs.sort_by_key(|s| s.to_lowercase());
    files.sort_by_key(|s| s.to_lowercase());
    dirs.extend(files);
    dirs
}

/// Claude's edits under review: the nodes it added or changed.
#[derive(Clone, Debug, PartialEq)]
pub struct AiReview {
    pub nodes: Vec<NodeId>,
}

/// App-wide settings (settings.json in the config folder): theme and node style.
pub fn load_settings(dir: Option<&Path>) {
    let Some(dir) = dir else { return };
    let Ok(s) = std::fs::read_to_string(dir.join("settings.json")) else { return };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&s) else { return };
    if let Some(t) = v.get("theme").and_then(|t| t.as_str()).and_then(crate::theme::parse_choice) {
        crate::theme::set_choice(t);
    }
    if let Some(n) = v.get("node_style").and_then(|t| t.as_str()).and_then(crate::theme::NodeStyle::parse) {
        crate::theme::set_node_style(n);
    }
    if let Some(b) = v.get("focus").and_then(|t| t.as_bool()) {
        crate::theme::set_focus_mode(b);
    }
    if let Some(b) = v.get("motion").and_then(|t| t.as_bool()) {
        crate::theme::set_motion(b);
    }
    if let Some(c) = v.get("claude") {
        let mut s = crate::ai::Settings::default();
        if let Some(v) = c.get("via").and_then(|t| t.as_str()).and_then(crate::ai::Via::parse) {
            s.via = v;
        }
        s.model = c.get("model").and_then(|t| t.as_str()).map(String::from);
        s.claude_path = c.get("path").and_then(|t| t.as_str()).map(String::from);
        crate::ai::set_settings(s);
    }
}

pub fn save_settings(dir: Option<&Path>) {
    let Some(dir) = dir else { return };
    let path = dir.join("settings.json");
    let mut v = std::fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok()).unwrap_or_else(|| serde_json::json!({}));
    v["theme"] = serde_json::Value::String(crate::theme::choice_slug().to_string());
    v["node_style"] = serde_json::Value::String(crate::theme::node_style().slug().to_string());
    v["focus"] = serde_json::Value::Bool(crate::theme::focus_mode());
    v["motion"] = serde_json::Value::Bool(crate::theme::motion());
    let c = crate::ai::settings();
    let mut cj = serde_json::json!({ "via": c.via.slug() });
    if let Some(m) = c.model {
        cj["model"] = m.into();
    }
    if let Some(p) = c.claude_path {
        cj["path"] = p.into();
    }
    v["claude"] = cj;
    let _ = doc::write_atomic(&path, format!("{}\n", serde_json::to_string_pretty(&v).unwrap_or_default()).as_bytes());
}

pub fn default_config_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("MIND_CONFIG_DIR") {
        return Some(PathBuf::from(d));
    }
    if cfg!(windows) {
        if let Some(d) = std::env::var_os("APPDATA") {
            return Some(PathBuf::from(d).join("mindproject"));
        }
    }
    let home = doc::home_dir()?;
    if cfg!(target_os = "macos") {
        Some(home.join("Library/Application Support/mindproject"))
    } else if let Some(x) = std::env::var_os("XDG_CONFIG_HOME") {
        Some(PathBuf::from(x).join("mindproject"))
    } else {
        Some(home.join(".config/mindproject"))
    }
}

fn mtime(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

impl App {
    pub fn new(config_dir: Option<PathBuf>) -> App {
        let doc = Doc::new("");
        let root = doc.root;
        let mut app = App {
            doc,
            path: None,
            selected: root,
            mode: Mode::Normal,
            resolver: Resolver::default(),
            edit: None,
            field_edit: None,
            col: 0,
            edit_is_new: false,
            note_page: false,
            edit_original: String::new(),
            undo: vec![],
            redo: vec![],
            clipboard: None,
            palette: None,
            help: false,
            outline: false,
            zoom: 1.0,
            camera: (0.0, 0.0),
            follow: true,
            placed: None,
            fit_pending: false,
            layout: Layout::default(),
            dirty: false,
            last_edit: Instant::now(),
            saved_json: String::new(),
            disk_mtime: None,
            conflict: false,
            banner: None,
            ai_job: None,
            ai_pending: None,
            ai_review: None,
            ai_reply: None,
            message: None,
            search: None,
            recent: vec![],
            quit: false,
            quit_app: false,
            theme_changed: false,
            new_window: None,
            jumps: vec![],
            backlinks: vec![],
            bl_cache: Default::default(),
            bl_for: None,
            bl_checked: None,
            opened: vec![],
            visual_job: None,
            config_dir,
            examples: examples_dir(),
            example_copies: example_copies_dir(),
        };
        app.load_recent();
        app.begin_edit(EditTarget::Title(root), true, false);
        app
    }

    /// Open `path` at startup. A missing file starts a new map that will be
    /// created there on first save.
    pub fn open_initial(&mut self, path: &Path) {
        if path.exists() {
            self.open(path);
        } else {
            let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            self.cancel_edit();
            self.doc = Doc::new(&stem);
            self.selected = self.doc.root;
            self.path = Some(path.to_path_buf());
            self.dirty = false;
            self.info(format!("New map. It will be created at {} when you save.", display_path(path)));
        }
    }

    pub fn title(&self) -> String {
        match &self.path {
            Some(p) => p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(),
            None => "untitled.mind".into(),
        }
    }

    pub fn relayout(&mut self, m: &dyn Measure) {
        self.layout = layout::layout(&self.doc, m);
    }

    // ---- messages ----------------------------------------------------------

    pub fn info(&mut self, s: impl Into<String>) {
        self.message = Some((s.into(), Tone::Info, Instant::now()));
    }
    pub fn error(&mut self, s: impl Into<String>) {
        self.message = Some((s.into(), Tone::Error, Instant::now()));
    }

    // ---- undo --------------------------------------------------------------

    fn checkpoint(&mut self) {
        self.undo.push((self.doc.clone(), self.selected));
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    fn touched(&mut self) {
        self.dirty = true;
        self.last_edit = Instant::now();
        self.follow = true;
    }

    // ---- key input ---------------------------------------------------------

    /// Handle one normalized key token. Returns false when the key was not
    /// used and should go to the platform input method as text (only in
    /// Insert mode and the palette).
    pub fn key(&mut self, key: &str) -> bool {
        if self.help {
            self.help = false;
            return true;
        }
        if self.mode == Mode::Normal {
            if self.ai_review.is_some() {
                match key {
                    "enter" | "y" => {
                        self.ai_review = None;
                        self.info("Kept Claude's changes.");
                        return true;
                    }
                    "escape" | "n" => {
                        self.ai_review = None;
                        self.apply(Action::Undo);
                        self.info("Undid Claude's changes (u to redo them).");
                        return true;
                    }
                    // Carrying on keeps them.
                    _ => self.ai_review = None,
                }
            }
            if key == "escape" {
                if let Some(job) = self.ai_job.take() {
                    job.cancel();
                    self.info("Stopped asking Claude.");
                    return true;
                }
                if self.ai_reply.take().is_some() {
                    return true;
                }
            }
        }
        match self.mode {
            Mode::Insert => self.key_insert(key),
            Mode::Palette => self.key_palette(key),
            Mode::Normal => {
                self.key_normal(key);
                true
            }
        }
    }

    /// The active text field, if any (node text, note or palette input).
    pub fn text_field(&mut self) -> Option<&mut TextEdit> {
        match self.mode {
            Mode::Insert => self.edit.as_mut().map(|(_, e)| e),
            Mode::Palette => self.palette.as_mut().map(|p| &mut p.input),
            Mode::Normal => None,
        }
    }

    /// Text typed through the input method (the view goes through
    /// `text_field` for ranged replacement; tests use this).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn insert_text(&mut self, s: &str) {
        if let Some(f) = self.text_field() {
            f.insert(s);
            self.text_changed();
        }
    }

    /// Call after the active text field changed from outside `key`.
    pub fn text_changed(&mut self) {
        match self.mode {
            Mode::Insert => {
                if let Some((target, ed)) = &self.edit {
                    let text = ed.text.clone();
                    if let Some(f) = self.field_edit.clone() {
                        self.doc.set_field(f.node, &f.name, &text);
                    } else {
                        match *target {
                            EditTarget::Title(id) => self.doc.get_mut(id).text = text,
                            EditTarget::Note(id) => self.doc.get_mut(id).note = text,
                        }
                    }
                    self.follow = true;
                }
            }
            Mode::Palette => self.refresh_palette(),
            Mode::Normal => {}
        }
    }

    fn key_normal(&mut self, key: &str) {
        if self.resolver.is_idle() {
            if self.conflict {
                match key {
                    "r" => return self.apply(Action::Reload),
                    "K" => {
                        self.conflict = false;
                        self.save();
                        return;
                    }
                    _ => {}
                }
            }
            if key == "escape" {
                if self.banner.take().is_some() {
                    return;
                }
                self.message = None;
                self.search = None;
                return;
            }
        }
        match self.resolver.feed(key) {
            Resolve::Action(a) => self.apply(a),
            Resolve::Pending | Resolve::Leader(_) | Resolve::Unbound => {}
        }
    }

    fn key_insert(&mut self, key: &str) -> bool {
        let Some((target, ed)) = self.edit.as_mut() else {
            self.mode = Mode::Normal;
            return true;
        };
        let target = *target;
        let outcome = ed.key(key);
        let text = ed.text.clone();
        if self.field_edit.is_some() {
            // Field cells behave like a spreadsheet: Enter goes down, Tab goes right.
            match outcome {
                EditOutcome::Changed => self.text_changed(),
                EditOutcome::Moved => {}
                EditOutcome::Ignored => return false,
                EditOutcome::Commit => self.commit_edit(),
                EditOutcome::CommitSibling => {
                    self.commit_edit();
                    self.visible_order_move(if key == "shift-enter" { -1 } else { 1 });
                }
                EditOutcome::CommitChild => {
                    self.commit_edit();
                    self.col = (self.col + 1).min(self.doc.columns.len());
                }
            }
            return true;
        }
        match outcome {
            EditOutcome::Changed => {
                match target {
                    EditTarget::Title(id) => self.doc.get_mut(id).text = text,
                    EditTarget::Note(id) => self.doc.get_mut(id).note = text,
                }
                self.follow = true;
            }
            EditOutcome::Moved => {}
            EditOutcome::Ignored => return false,
            EditOutcome::Commit => self.commit_edit(),
            EditOutcome::CommitSibling => {
                let empty_new = self.edit_is_new && text.trim().is_empty();
                self.commit_edit();
                if !empty_new {
                    self.apply(Action::AddSibling { after: key != "shift-enter" });
                }
            }
            EditOutcome::CommitChild => {
                let empty_new = self.edit_is_new && text.trim().is_empty() && !self.doc.is_root(self.selected);
                self.commit_edit();
                if !empty_new {
                    self.apply(Action::AddChild);
                }
            }
        }
        true
    }

    fn begin_edit(&mut self, target: EditTarget, at_end: bool, replace: bool) {
        let (orig, multiline) = match target {
            EditTarget::Title(id) => (self.doc.get(id).text.clone(), false),
            EditTarget::Note(id) => (self.doc.get(id).note.clone(), true),
        };
        let text = if replace { String::new() } else { orig.clone() };
        if replace {
            if let EditTarget::Title(id) = target {
                self.doc.get_mut(id).text.clear();
            }
        }
        self.edit_original = orig;
        self.edit = Some((target, TextEdit::new(&text, at_end, multiline)));
        self.mode = Mode::Insert;
        self.resolver.reset();
        self.follow = true;
    }

    /// Edit a named field of `node` (checkpoint first).
    fn begin_field_edit(&mut self, node: NodeId, name: &str, replace: bool) {
        let orig = self.doc.get(node).fields.get(name).cloned().unwrap_or_default();
        self.edit_original = orig.clone();
        let text = if replace { String::new() } else { orig };
        self.field_edit = Some(FieldEdit { node, name: name.to_string() });
        self.edit = Some((EditTarget::Note(node), TextEdit::new(&text, true, false)));
        self.mode = Mode::Insert;
        self.resolver.reset();
        self.follow = true;
    }

    /// The edit session was preceded by a checkpoint; drop it if nothing changed.
    fn commit_edit(&mut self) {
        self.note_page = false;
        if let Some(f) = self.field_edit.take() {
            let Some((_, ed)) = self.edit.take() else { return };
            self.mode = Mode::Normal;
            let v = ed.text.trim().to_string();
            self.doc.set_field(f.node, &f.name, &v);
            if v != self.edit_original {
                self.touched();
            } else if !self.undo.is_empty() {
                self.undo.pop();
            }
            return;
        }
        let Some((target, ed)) = self.edit.take() else { return };
        self.mode = Mode::Normal;
        let new_text = ed.text.trim_end().to_string();
        match target {
            EditTarget::Title(id) => {
                if self.edit_is_new && new_text.trim().is_empty() && !self.doc.is_root(id) {
                    // An empty new node is discarded, as if it was never added.
                    if let Some((d, s)) = self.undo.pop() {
                        self.doc = d;
                        self.selected = s;
                    }
                    self.edit_is_new = false;
                    return;
                }
                if new_text != self.edit_original {
                    // Rewritten by hand: no longer Claude's.
                    self.doc.get_mut(id).ai = false;
                }
                self.doc.get_mut(id).text = new_text.clone();
            }
            EditTarget::Note(id) => self.doc.get_mut(id).note = new_text.clone(),
        }
        let changed = self.edit_is_new || new_text != self.edit_original;
        self.edit_is_new = false;
        if changed {
            self.touched();
        } else if !self.undo.is_empty() {
            self.undo.pop();
        }
    }

    fn cancel_edit(&mut self) {
        self.note_page = false;
        self.edit = None;
        self.field_edit = None;
        self.edit_is_new = false;
        self.mode = Mode::Normal;
    }

    // ---- actions -----------------------------------------------------------

    fn visible_order_move(&mut self, delta: isize) {
        let vis = self.doc.visible();
        if let Some(i) = vis.iter().position(|n| *n == self.selected) {
            let j = (i as isize + delta).clamp(0, vis.len() as isize - 1) as usize;
            self.select(vis[j]);
        }
    }

    /// Fit the map, centre a newly selected node, or keep the node being
    /// edited in view. `vw`×`vh` is the map area in pixels.
    pub fn update_camera(&mut self, vw: f32, vh: f32) {
        if self.fit_pending {
            self.fit_pending = false;
            let (x0, y0, x1, y1) = self.layout.bounds();
            let (bw, bh) = ((x1 - x0).max(1.0), (y1 - y0).max(1.0));
            // Fit never enlarges past 100%; + zooms further when wanted.
            self.zoom = ((vw - 96.0) / bw).min((vh - 96.0) / bh).clamp(0.25, 1.0);
            self.camera = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
            self.follow = false;
            self.placed = Some(self.selected);
            return;
        }
        if !self.follow {
            return;
        }
        self.follow = false;
        let Some(p) = self.layout.get(self.selected) else { return };
        let z = self.zoom;
        // Keep clear of whatever is open at the bottom edge, and only that.
        let bottom_reserved = if self.palette.is_some() || self.help || !self.resolver.is_idle() {
            (vh * 0.4).min(320.0)
        } else if self.editing_note().is_some() {
            note_body_max(vh) + 60.0
        } else if self.editing_field().is_some() && self.doc.layout != LayoutKind::TreeTable {
            170.0
        } else if self.banner.is_some() || self.conflict {
            40.0
        } else {
            0.0
        };
        if self.placed != Some(self.selected) {
            // Moved to another node: put it in the middle of the free area.
            self.placed = Some(self.selected);
            self.camera = (p.cx(), p.cy() + bottom_reserved / 2.0 / z);
            return;
        }
        // Same node (typing, folding): scroll only as far as needed.
        let margin = 64.0;
        let sx0 = (p.x - self.camera.0) * z + vw / 2.0;
        let sx1 = (p.x + p.w - self.camera.0) * z + vw / 2.0;
        let sy0 = (p.y - self.camera.1) * z + vh / 2.0;
        let sy1 = (p.y + p.h - self.camera.1) * z + vh / 2.0;
        if sx1 - sx0 > vw - 2.0 * margin || sx0 < margin {
            self.camera.0 -= (margin - sx0) / z;
        } else if sx1 > vw - margin {
            self.camera.0 += (sx1 - (vw - margin)) / z;
        }
        if sy0 < margin {
            self.camera.1 -= (margin - sy0) / z;
        } else if sy1 > vh - margin - bottom_reserved {
            self.camera.1 += (sy1 - (vh - margin - bottom_reserved)) / z;
        }
    }

    pub fn select(&mut self, id: NodeId) {
        self.selected = id;
        self.follow = true;
    }

    fn flow_of(&self, id: NodeId) -> Flow {
        // A mind-map root sends children both ways; its children's own side decides.
        if let Some(p) = self.layout.get(id) {
            if p.side == Side::Root && matches!(self.doc.layout, LayoutKind::Balanced | LayoutKind::RightTree) {
                return match self.layout.get(self.selected).map(|c| c.side) {
                    Some(Side::Left) => Flow::Left,
                    _ => Flow::Right,
                };
            }
            return p.flow;
        }
        Flow::Right
    }

    pub fn apply(&mut self, a: Action) {
        let sel = self.selected;
        match a {
            Action::Move(dir) if self.doc.layout == LayoutKind::TreeTable && !self.outline => match dir {
                Dir::Down => self.visible_order_move(1),
                Dir::Up => self.visible_order_move(-1),
                Dir::Right => self.col = (self.col + 1).min(self.doc.columns.len()),
                Dir::Left => {
                    if self.col > 0 {
                        self.col -= 1;
                    } else if let Some(p) = self.doc.get(sel).parent {
                        self.select(p);
                    }
                }
            },
            Action::Move(dir) => {
                if self.outline {
                    match dir {
                        Dir::Down => self.visible_order_move(1),
                        Dir::Up => self.visible_order_move(-1),
                        Dir::Left => {
                            let n = self.doc.get(sel);
                            if !n.children.is_empty() && !n.folded {
                                self.checkpoint();
                                self.doc.get_mut(sel).folded = true;
                                self.touched();
                            } else if let Some(p) = n.parent {
                                self.select(p);
                            }
                        }
                        Dir::Right => {
                            let n = self.doc.get(sel);
                            if n.folded {
                                self.checkpoint();
                                self.doc.get_mut(sel).folded = false;
                                self.touched();
                            } else if let Some(c) = n.children.first() {
                                self.select(*c);
                            }
                        }
                    }
                } else if let Some(n) = layout::neighbour(&self.doc, &self.layout, sel, dir) {
                    self.select(n);
                }
            }
            Action::GoRoot => self.select(self.doc.root),
            Action::MoveNode(dir) => {
                if self.doc.is_root(sel) {
                    return;
                }
                // Siblings of a node are laid out along one axis: moving along
                // it reorders, moving across it indents (away from the parent)
                // or outdents (toward it). The axis comes from the parent's flow.
                let parent = self.doc.get(sel).parent.unwrap();
                let flow = if self.outline { Flow::Right } else { self.flow_of(parent) };
                let (back, fwd, out, into) = match flow {
                    Flow::Right => (Dir::Up, Dir::Down, Dir::Left, Dir::Right),
                    Flow::Left => (Dir::Up, Dir::Down, Dir::Right, Dir::Left),
                    Flow::Down => (Dir::Left, Dir::Right, Dir::Up, Dir::Down),
                };
                self.checkpoint();
                let moved = if dir == back {
                    self.doc.shift(sel, -1)
                } else if dir == fwd {
                    self.doc.shift(sel, 1)
                } else if dir == out {
                    parent != self.doc.root && self.doc.outdent(sel)
                } else if dir == into {
                    self.doc.indent(sel)
                } else {
                    false
                };
                if moved {
                    self.touched();
                } else {
                    self.undo.pop();
                }
            }
            Action::AddChild => {
                self.checkpoint();
                let id = self.doc.add_child(sel, "");
                self.selected = id;
                self.edit_is_new = true;
                self.begin_edit(EditTarget::Title(id), true, false);
                self.edit_is_new = true;
                self.touched();
            }
            Action::AddSibling { after } => {
                self.checkpoint();
                let id = self.doc.add_sibling(sel, "", after);
                self.selected = id;
                self.begin_edit(EditTarget::Title(id), true, false);
                self.edit_is_new = true;
                self.touched();
            }
            Action::EditEnd | Action::EditStart | Action::EditReplace if self.table_field().is_some() => {
                let name = self.table_field().unwrap();
                self.checkpoint();
                self.begin_field_edit(sel, &name, a == Action::EditReplace);
            }
            Action::EditEnd | Action::EditStart | Action::EditReplace => {
                self.checkpoint();
                self.begin_edit(EditTarget::Title(sel), a != Action::EditStart, a == Action::EditReplace);
            }
            Action::EditNote => {
                self.checkpoint();
                self.begin_edit(EditTarget::Note(sel), true, false);
            }
            Action::EditNotePage => {
                self.checkpoint();
                self.begin_edit(EditTarget::Note(sel), true, false);
                self.note_page = true;
            }
            Action::Cut => {
                if self.doc.is_root(sel) {
                    self.error("The root can't be deleted. Use S to replace its text.");
                    return;
                }
                self.checkpoint();
                let count = 1 + self.doc.descendant_count(sel);
                self.clipboard = Some(self.doc.subtree(sel));
                if let Some(next) = self.doc.delete(sel) {
                    self.select(next);
                }
                self.touched();
                self.info(format!("Cut {count} node{}. p pastes it as a child.", if count == 1 { "" } else { "s" }));
            }
            Action::Yank => {
                let count = 1 + self.doc.descendant_count(sel);
                self.clipboard = Some(self.doc.subtree(sel));
                self.info(format!("Copied {count} node{}.", if count == 1 { "" } else { "s" }));
            }
            Action::Paste { as_child } => {
                let Some(t) = self.clipboard.clone() else {
                    self.error("Nothing to paste. dd cuts and yy copies a branch.");
                    return;
                };
                self.checkpoint();
                let id = if as_child || self.doc.is_root(sel) {
                    self.doc.insert_subtree(sel, None, &t)
                } else {
                    let parent = self.doc.get(sel).parent.unwrap();
                    let at = self.doc.index_in_parent(sel).unwrap() + 1;
                    self.doc.insert_subtree(parent, Some(at), &t)
                };
                self.select(id);
                self.touched();
            }
            Action::Undo => match self.undo.pop() {
                Some((d, s)) => {
                    self.redo.push((std::mem::replace(&mut self.doc, d), self.selected));
                    self.select(s);
                    self.touched();
                }
                None => self.info("Nothing to undo."),
            },
            Action::Redo => match self.redo.pop() {
                Some((d, s)) => {
                    self.undo.push((std::mem::replace(&mut self.doc, d), self.selected));
                    self.select(s);
                    self.touched();
                }
                None => self.info("Nothing to redo."),
            },
            Action::ToggleFold | Action::Fold | Action::Unfold => {
                let n = self.doc.get(sel);
                if n.children.is_empty() || self.doc.is_root(sel) {
                    return;
                }
                let to = match a {
                    Action::Fold => true,
                    Action::Unfold => false,
                    _ => !n.folded,
                };
                if to == n.folded {
                    return;
                }
                self.checkpoint();
                self.doc.get_mut(sel).folded = to;
                self.touched();
            }
            Action::FoldAll => {
                self.checkpoint();
                self.doc.set_fold_all(true);
                // Keep the selection visible: climb to the first visible ancestor.
                let path = self.doc.path(sel);
                let first_folded = path.iter().position(|n| self.doc.get(*n).folded).map(|i| path[i]).unwrap_or(sel);
                self.select(first_folded);
                self.touched();
            }
            Action::UnfoldAll => {
                self.checkpoint();
                self.doc.set_fold_all(false);
                self.touched();
            }
            Action::FoldOthers => {
                self.checkpoint();
                self.doc.fold_others(sel);
                self.touched();
            }
            Action::Center => {
                if let Some(p) = self.layout.get(sel) {
                    self.camera = (p.cx(), p.cy());
                }
            }
            // Zoom keeps the selected node in the middle, so + and - zoom into it.
            ref z @ (Action::ZoomIn | Action::ZoomOut | Action::ZoomReset) => {
                self.zoom = match z {
                    Action::ZoomIn => (self.zoom * 1.25).min(4.0),
                    Action::ZoomOut => (self.zoom / 1.25).max(0.2),
                    _ => 1.0,
                };
                if let Some(p) = self.layout.get(sel) {
                    self.camera = (p.cx(), p.cy());
                    self.placed = Some(sel);
                }
            }
            Action::ZoomFit => self.fit_pending = true,
            Action::OpenPalette(kind) => self.open_palette(kind),
            Action::SearchNext | Action::SearchPrev => {
                let Some(s) = self.search.as_mut() else {
                    self.info("No search yet. / finds a node, Space / searches all text.");
                    return;
                };
                if s.hits.is_empty() {
                    return;
                }
                let n = s.hits.len();
                s.idx = if a == Action::SearchNext { (s.idx + 1) % n } else { (s.idx + n - 1) % n };
                let (id, idx, q) = (s.hits[s.idx], s.idx, s.query.clone());
                self.reveal(id);
                self.select(id);
                self.info(format!("\"{q}\" {} of {n}", idx + 1));
            }
            Action::Save => {
                if self.path.is_some() {
                    self.conflict = false;
                    self.save();
                } else {
                    self.open_palette(PaletteKind::SaveAs);
                }
            }
            Action::SaveAs(p) => self.save_as(&p),
            Action::Open(p) => {
                let p = expand_path(&p);
                if !self.can_leave() {
                    return;
                }
                if p.exists() {
                    self.open(&p);
                } else {
                    self.error(format!("{} does not exist.", display_path(&p)));
                }
            }
            Action::Export(f) if f.is_visual() => {
                if self.path.is_none() {
                    self.error("Save the map first (:w path) so the export has a folder to go in.");
                    return;
                }
                self.visual_job = Some(VisualJob { format: f, print: false });
            }
            Action::Export(f) => self.export(f),
            Action::Print => self.visual_job = Some(VisualJob { format: ExportFormat::Pdf, print: true }),
            Action::NewMap { force } => {
                if !force && !self.can_leave() {
                    return;
                }
                self.open_palette(PaletteKind::NewMap);
            }
            Action::NewWindow(p) => self.new_window = Some(p.map(|p| expand_path(&p))),
            Action::FollowLink => self.follow_link(),
            Action::GoBacklink => self.go_backlink(),
            Action::JumpBack => self.jump_back(),
            Action::QuitApp => self.quit_app = true,
            Action::ToggleOutline => {
                self.outline = !self.outline;
                self.follow = true;
            }
            Action::AskClaude(q) => self.ask_claude(&q),
            Action::Version => self.info(format!("mind {}", env!("CARGO_PKG_VERSION"))),
            Action::ClaudeSetting(arg) => self.claude_setting(&arg),
            Action::SetFocus(on) => {
                let on = on.unwrap_or(!crate::theme::focus_mode());
                crate::theme::set_focus_mode(on);
                self.theme_changed = true;
                save_settings(self.config_dir.as_deref());
                self.info(if on { "Focus on: the selected branch stays lit" } else { "Focus off" });
            }
            Action::SetMotion(on) => {
                let on = on.unwrap_or(!crate::theme::motion());
                crate::theme::set_motion(on);
                save_settings(self.config_dir.as_deref());
                self.info(if on { "Animation on" } else { "Animation off" });
            }
            Action::SetNodeStyle(name) => match crate::theme::NodeStyle::parse(&name) {
                Some(s) => self.set_node_style(s),
                None => {
                    let all: Vec<&str> = crate::theme::NodeStyle::ALL.iter().map(|s| s.slug()).collect();
                    self.error(format!("No node style called \"{}\". Styles: {}.", name.trim(), all.join(", ")));
                }
            },
            Action::SetTheme(name) => match crate::theme::parse_choice(&name) {
                Some(i) => self.set_theme(i),
                None => self.error(format!("No theme called \"{}\". :theme lists them.", name.trim())),
            },
            Action::AddField(name) => {
                let name = name.trim().to_string();
                if name.is_empty() {
                    return;
                }
                self.checkpoint();
                if !self.doc.columns.contains(&name) {
                    self.doc.columns.push(name.clone());
                    self.touched();
                }
                self.begin_field_edit(sel, &name, false);
            }
            Action::DelColumn(name) => {
                let Some(i) = self.doc.columns.iter().position(|c| c.eq_ignore_ascii_case(name.trim())) else {
                    self.error(format!("No column named \"{}\".", name.trim()));
                    return;
                };
                self.checkpoint();
                let removed = self.doc.columns.remove(i);
                self.col = self.col.min(self.doc.columns.len());
                self.touched();
                self.info(format!("Removed the {removed} column. Values stay on the nodes; :column {removed} brings it back."));
            }
            Action::SetLayout(k) => {
                if k == LayoutKind::TreeTable && self.doc.columns.is_empty() {
                    self.doc.columns = vec!["Status".into(), "Owner".into(), "Due".into()];
                }
                self.doc.layout = k;
                self.touched();
                self.fit_pending = true;
            }
            Action::SetRole(name) => {
                use crate::doc::{Role, ROLE_FIELD};
                if self.doc.is_root(sel) {
                    self.info("The root holds the whole sentence. Select a word to give it a role.");
                    return;
                }
                let name = name.trim();
                let role = if name.is_empty() || name.eq_ignore_ascii_case("auto") {
                    None
                } else {
                    match Role::parse(name) {
                        Some(r) => Some(r),
                        None => {
                            let all: Vec<&str> = Role::ALL.iter().map(|r| r.key()).collect();
                            self.error(format!("No role \"{name}\". Roles: {}, auto.", all.join(", ")));
                            return;
                        }
                    }
                };
                self.checkpoint();
                self.doc.set_field(sel, ROLE_FIELD, role.map(|r| r.key()).unwrap_or(""));
                self.touched();
                let shown = self.doc.role_label(sel);
                match role {
                    Some(_) => self.info(format!("Role: {shown}.")),
                    None => self.info(format!("Role from position: {shown}.")),
                }
                if self.doc.layout != LayoutKind::Sentence {
                    self.info(format!("Role: {shown}. Roles are drawn in the sentence diagram (Space l S)."));
                }
            }
            Action::SetColor(c) => {
                if self.doc.is_root(sel) {
                    self.info("The root has no branch color. Select a branch first.");
                    return;
                }
                self.checkpoint();
                self.doc.get_mut(sel).color = c;
                self.touched();
            }
            Action::Help => self.help = true,
            Action::Quit { force } => {
                if force || !self.dirty {
                    self.quit = true;
                } else if self.path.is_some() && !self.conflict {
                    if self.save() {
                        self.quit = true;
                    }
                } else if self.conflict {
                    self.error("The file changed on disk. Press r or K first, or :q! to discard your changes.");
                } else {
                    self.error("This map has never been saved. :w path saves it, :q! discards it.");
                }
            }
            Action::SaveQuit => {
                if self.path.is_none() {
                    self.open_palette(PaletteKind::SaveAs);
                } else if self.save() {
                    self.quit = true;
                }
            }
            Action::Reload => {
                let Some(p) = self.path.clone() else {
                    self.error("This map has no file to reload from.");
                    return;
                };
                self.checkpoint();
                self.reload_from(&p);
                self.info("Reloaded from disk. u restores your version.");
            }
        }
    }

    /// Open an example by copying it out of the app first, so the bundled
    /// original is never modified. An existing copy is reopened, not replaced.
    pub fn open_example(&mut self, src: &Path) {
        if !self.can_leave() {
            return;
        }
        let Some(name) = src.file_name() else { return };
        let dest = self.example_copies.join(name);
        if !dest.exists() {
            let copied = std::fs::create_dir_all(&self.example_copies).and_then(|_| std::fs::copy(src, &dest));
            if let Err(e) = copied {
                self.error(format!("Could not copy the example to {}: {e}", display_path(&self.example_copies)));
                return;
            }
        }
        self.open(&dest);
        if self.path.as_deref() == Some(dest.as_path()) {
            self.info(format!("Opened your copy in {}. Changes save there.", display_path(&self.example_copies)));
        }
    }

    /// True for a fresh untitled window nobody has typed in yet.
    pub fn is_blank(&self) -> bool {
        self.path.is_none() && !self.dirty && self.doc.len() == 1 && self.doc.get(self.doc.root).text.trim().is_empty()
    }

    /// Replace the map with a fresh one from a template, root in Insert mode.
    pub fn start_from_template(&mut self, t: &Template) {
        self.cancel_edit();
        let mut doc = Doc::new("");
        doc.layout = t.kind;
        for b in t.branches {
            doc.add_child(doc.root, b);
        }
        if let Some(build) = t.build {
            build(&mut doc);
        }
        doc.columns = t.columns.iter().map(|c| c.to_string()).collect();
        if t.kind == LayoutKind::TreeTable && doc.columns.is_empty() {
            doc.columns = vec!["Status".into(), "Owner".into(), "Due".into()];
        }
        self.col = 0;
        self.doc = doc;
        // A path given for a file that does not exist yet is kept: that is
        // where the new map should be saved.
        if self.path.as_ref().map(|p| p.exists()).unwrap_or(true) {
            self.path = None;
        }
        self.undo.clear();
        self.redo.clear();
        self.dirty = false;
        self.conflict = false;
        self.banner = None;
        self.disk_mtime = None;
        self.saved_json.clear();
        self.selected = self.doc.root;
        self.camera = (0.0, 0.0);
        self.zoom = 1.0;
        self.fit_pending = !t.branches.is_empty() || t.build.is_some();
        self.begin_edit(EditTarget::Title(self.doc.root), true, false);
    }

    /// On app quit: save maps that have a file; put unsaved untitled work in
    /// the recovery folder (listed under Open recent) instead of losing it.
    pub fn save_for_quit(&mut self) -> Option<PathBuf> {
        if self.mode == Mode::Insert {
            self.commit_edit();
        }
        let blank = self.doc.len() == 1 && self.doc.get(self.doc.root).text.trim().is_empty();
        if !self.dirty || blank {
            return None;
        }
        if self.path.is_some() && !self.conflict {
            self.save();
            return None;
        }
        let dir = self.config_dir.clone()?.join("recovered");
        let stamp = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let name = match &self.path {
            Some(p) => format!("{}-{stamp}.mind", p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()),
            None => format!("untitled-{stamp}.mind"),
        };
        let p = dir.join(name);
        self.doc.save(&p).ok()?;
        self.push_recent(&p);
        Some(p)
    }

    // ---- mouse -------------------------------------------------------------

    /// A click on the map. `node` is what was under the pointer.
    pub fn click(&mut self, node: Option<NodeId>, count: usize, on_badge: bool) {
        if self.mode == Mode::Insert {
            let editing = self.editing_title().map(|(id, _)| id);
            if node.is_some() && node == editing {
                return;
            }
            self.commit_edit();
        }
        if self.mode == Mode::Palette {
            self.close_palette(false);
        }
        self.resolver.reset();
        self.help = false;
        let Some(id) = node else { return };
        if !self.doc.contains(id) {
            return;
        }
        if on_badge {
            self.selected = id;
            self.apply(Action::ToggleFold);
            self.follow = false;
            return;
        }
        self.selected = id;
        if count >= 2 {
            self.apply(Action::EditEnd);
        }
        // The clicked node is on screen: moving the view under the pointer
        // would make the next click land somewhere else.
        self.follow = false;
        self.placed = Some(id);
    }

    /// Drag-and-drop of `dragged` onto `target`.
    pub fn drop_node(&mut self, dragged: NodeId, target: NodeId, pos: DropPos) {
        if dragged == target || self.doc.is_root(dragged) || self.doc.is_ancestor(dragged, target) {
            if dragged != target {
                self.error("Can't move a branch inside itself.");
            }
            return;
        }
        self.checkpoint();
        let ok = if pos == DropPos::Child || self.doc.is_root(target) {
            self.doc.reparent(dragged, target, None)
        } else {
            let parent = self.doc.get(target).parent.unwrap();
            // Index after removal of `dragged` from its old place.
            let same_parent = self.doc.get(dragged).parent == Some(parent);
            let old_idx = self.doc.index_in_parent(dragged).unwrap();
            let mut at = self.doc.index_in_parent(target).unwrap() + usize::from(pos == DropPos::After);
            if same_parent && old_idx < at {
                at -= 1;
            }
            self.doc.reparent(dragged, parent, Some(at))
        };
        if ok {
            self.select(dragged);
            self.touched();
        } else {
            self.undo.pop();
        }
    }

    /// Activate a palette row by index (mouse).
    pub fn palette_pick(&mut self, i: usize) {
        if let Some(p) = self.palette.as_mut() {
            if i < p.rows.len() {
                p.sel = i;
                self.run_palette_row();
            }
        }
    }

    /// Called when the window is about to close. Saves a map that has a file;
    /// keeps the window open for an unsaved untitled map.
    pub fn prepare_close(&mut self) -> bool {
        if self.mode == Mode::Insert {
            self.commit_edit();
        }
        let blank = self.doc.len() == 1 && self.doc.get(self.doc.root).text.trim().is_empty();
        if !self.dirty || blank {
            return true;
        }
        if self.conflict {
            self.error("The file changed on disk. Press r or K first, or :q! to discard your changes.");
            return false;
        }
        if self.path.is_some() {
            return self.save();
        }
        self.error("This map has never been saved. :w path saves it, :q! discards it.");
        false
    }

    /// Whether the current map may be replaced. Saves files that have a path.
    fn can_leave(&mut self) -> bool {
        if !self.dirty {
            return true;
        }
        if self.path.is_some() && !self.conflict {
            return self.save();
        }
        if self.conflict {
            self.error("Resolve the change on disk first: r reloads, K keeps yours.");
        } else {
            self.error("This map has never been saved. :w path saves it, :new! discards it.");
        }
        false
    }

    fn reveal(&mut self, id: NodeId) {
        let path = self.doc.path(id);
        for p in &path[..path.len() - 1] {
            if self.doc.get(*p).folded {
                self.doc.get_mut(*p).folded = false;
                self.dirty = true;
            }
        }
    }

    // ---- files -------------------------------------------------------------

    pub fn open(&mut self, p: &Path) {
        match Doc::load(p) {
            Ok(d) => {
                self.cancel_edit();
                self.doc = d;
                self.path = Some(p.to_path_buf());
                self.selected = self.doc.root;
                self.undo.clear();
                self.redo.clear();
                self.dirty = false;
                self.conflict = false;
                self.banner = None;
                self.saved_json = self.doc.to_json();
                self.disk_mtime = mtime(p);
                self.camera = (0.0, 0.0);
                self.follow = true;
                // Large maps open fitted to the window; small ones stay at 100%.
                self.zoom = 1.0;
                self.fit_pending = true;
                self.push_recent(p);
                self.scan_backlinks();
            }
            Err(e) => {
                self.banner = Some(format!("Could not open {}: {e}. The file was not changed.", display_path(p)));
            }
        }
    }

    fn reload_from(&mut self, p: &Path) {
        match Doc::load(p) {
            Ok(d) => {
                let uid = self.doc.get(self.selected).uid.clone();
                self.cancel_edit();
                self.doc = d;
                self.selected = self.doc.preorder().into_iter().find(|n| self.doc.get(*n).uid == uid).unwrap_or(self.doc.root);
                self.dirty = false;
                self.conflict = false;
                self.saved_json = self.doc.to_json();
                self.disk_mtime = mtime(p);
            }
            Err(e) => self.banner = Some(format!("Could not reload {}: {e}. Your version is kept.", display_path(p))),
        }
    }

    pub fn save(&mut self) -> bool {
        let Some(p) = self.path.clone() else { return false };
        match self.doc.save(&p) {
            Ok(json) => {
                self.saved_json = json;
                self.disk_mtime = mtime(&p);
                self.dirty = false;
                self.conflict = false;
                self.push_recent(&p);
                true
            }
            Err(e) => {
                self.banner = Some(format!("Could not save {}: {e:#}. Your changes are still in this window.", display_path(&p)));
                false
            }
        }
    }

    fn save_as(&mut self, input: &str) {
        let mut p = expand_path(input);
        if p.extension().is_none() {
            p.set_extension("mind");
        }
        let old = self.path.replace(p.clone());
        if self.save() {
            self.scan_backlinks();
            self.info(format!("Saved to {}", display_path(&p)));
        } else {
            self.path = old;
        }
    }

    fn export(&mut self, f: ExportFormat) {
        let Some(p) = self.path.clone() else {
            self.error("Save the map first (:w path) so the export has a folder to go in.");
            return;
        };
        let body: Vec<u8> = match f {
            ExportFormat::Opml => doc::to_opml(&self.doc).into_bytes(),
            ExportFormat::Text => crate::outline::to_text(&self.doc).into_bytes(),
            ExportFormat::Rtf => crate::outline::to_rtf(&self.doc).into_bytes(),
            ExportFormat::Docx => crate::outline::to_docx(&self.doc),
            _ => doc::to_markdown(&self.doc).into_bytes(),
        };
        let out = p.with_extension(f.ext());
        match doc::write_atomic(&out, &body) {
            Ok(()) => self.info(format!("Exported to {}", display_path(&out))),
            Err(e) => self.error(format!("Export failed: {e:#}")),
        }
    }

    // ---- Claude ---------------------------------------------------------------

    fn ask_claude(&mut self, question: &str) {
        if question.trim().is_empty() {
            self.open_palette(PaletteKind::AskClaude);
            return;
        }
        if self.ai_job.is_some() {
            self.error("Claude is still answering the last question (Esc stops it).");
            return;
        }
        let sel = self.selected;
        let s = crate::ai::settings();
        let msg = crate::ai::user_message(&self.doc, sel, question);
        match crate::ai::ask(&s, crate::ai::SYSTEM, msg, question) {
            Ok(job) => {
                self.ai_reply = None;
                self.ai_job = Some(job);
                self.info("Asking Claude… · Esc stops");
            }
            Err(e) => self.error(e),
        }
    }

    fn claude_setting(&mut self, arg: &str) {
        let mut s = crate::ai::settings();
        let (word, rest) = match arg.trim().split_once(char::is_whitespace) {
            Some((w, r)) => (w, r.trim()),
            None => (arg.trim(), ""),
        };
        match word {
            "" => {}
            "model" => s.model = (!rest.is_empty() && rest != "default").then(|| rest.to_string()),
            "path" => s.claude_path = (!rest.is_empty()).then(|| rest.to_string()),
            w => match crate::ai::Via::parse(w) {
                Some(v) => s.via = v,
                None => {
                    self.error("Use :claude code, :claude api, :claude model NAME, or :claude path PATH.");
                    return;
                }
            },
        }
        crate::ai::set_settings(s.clone());
        save_settings(self.config_dir.as_deref());
        let via = match s.via {
            crate::ai::Via::Code => "Claude Code (your Claude plan)",
            crate::ai::Via::Api => if cfg!(target_os = "macos") { "the Claude API (key from the Keychain)" } else { "the Claude API (key from MIND_ANTHROPIC_API_KEY)" },
        };
        let model = s.model.clone().unwrap_or_else(|| "default model".into());
        self.info(format!("Claude via {via}, {model}"));
    }

    /// Apply Claude's reply as one undoable change, for review.
    fn receive_ai(&mut self, text: &str) {
        self.checkpoint();
        let r = crate::ai::apply(&mut self.doc, text);
        if r.edits() == 0 {
            self.undo.pop();
        } else {
            self.touched();
            // Keep the asked-about node in view; new nodes grow out of it.
            self.placed = Some(self.selected);
            self.ai_review = Some(AiReview { nodes: r.touched.clone() });
        }
        let mut said = r.say.join("\n");
        if !r.skipped.is_empty() {
            if !said.is_empty() {
                said.push_str("\n\n");
            }
            said.push_str(&format!("({} line{} I couldn't apply: {})", r.skipped.len(), if r.skipped.len() == 1 { "" } else { "s" }, r.skipped.join("; ")));
        }
        self.ai_reply = (!said.is_empty()).then_some(said);
        if r.edits() > 0 {
            let mut parts = vec![];
            for (n, what) in [(r.added, "added"), (r.changed, "changed"), (r.removed, "removed")] {
                if n > 0 {
                    parts.push(format!("{what} {n}"));
                }
            }
            self.info(format!("Claude {} · Enter keeps · Esc undoes", parts.join(", ")));
        } else if self.ai_reply.is_none() {
            self.info("Claude had nothing to add.");
        } else {
            self.message = None;
        }
    }

    /// Periodic work: Claude's reply, autosave, external change detection, message expiry.
    pub fn tick(&mut self, now: Instant) {
        if let Some(job) = &self.ai_job {
            match job.poll() {
                Some(Ok(text)) => {
                    let job = self.ai_job.take().unwrap();
                    if self.mode == Mode::Normal {
                        self.receive_ai(&text);
                    } else {
                        self.ai_pending = Some((job, text));
                    }
                }
                Some(Err(e)) => {
                    self.ai_job = None;
                    if e != "cancelled" {
                        self.error(format!("Claude: {e}"));
                    }
                }
                None => {
                    let secs = now.duration_since(job.started).as_secs();
                    let q: String = job.question.chars().take(60).collect();
                    self.info(format!("Asking Claude: \u{201c}{q}\u{201d} … {secs}s · Esc stops"));
                }
            }
        }
        if self.mode == Mode::Normal {
            if let Some((_, text)) = self.ai_pending.take() {
                self.receive_ai(&text);
            }
        }
        if let Some((_, _, at)) = &self.message {
            if now.duration_since(*at) > MESSAGE_FOR {
                self.message = None;
            }
        }
        if self.bl_checked.is_none_or(|t| now.duration_since(t) >= BACKLINKS_EVERY) {
            self.bl_checked = Some(now);
            self.scan_backlinks();
        }
        let Some(p) = self.path.clone() else { return };
        let disk = mtime(&p);
        if disk.is_some() && disk != self.disk_mtime && self.disk_mtime.is_some() {
            match std::fs::read_to_string(&p) {
                Ok(s) if s == self.saved_json => self.disk_mtime = disk,
                Ok(_) => {
                    if self.dirty || self.mode == Mode::Insert {
                        self.conflict = true;
                    } else {
                        self.reload_from(&p);
                        self.info(format!("Reloaded: {} changed on disk.", self.title()));
                    }
                }
                Err(_) => {}
            }
        }
        if self.dirty && !self.conflict && self.mode != Mode::Insert && now.duration_since(self.last_edit) >= AUTOSAVE_AFTER {
            if self.banner.is_none() || self.disk_mtime.is_none() {
                self.save();
            }
        }
    }

    fn load_recent(&mut self) {
        let Some(dir) = &self.config_dir else { return };
        if let Ok(s) = std::fs::read_to_string(dir.join("recent.json")) {
            if let Ok(v) = serde_json::from_str::<Vec<PathBuf>>(&s) {
                self.recent = v;
            }
        }
    }

    fn push_recent(&mut self, p: &Path) {
        self.recent.retain(|x| x != p);
        self.recent.insert(0, p.to_path_buf());
        self.recent.truncate(20);
        if let Some(dir) = &self.config_dir {
            let json = serde_json::to_string_pretty(&self.recent).unwrap_or_default();
            let _ = doc::write_atomic(&dir.join("recent.json"), json.as_bytes());
        }
    }

    // ---- links out ---------------------------------------------------------

    /// Nodes of other maps (this map's folder tree, then recent maps) and
    /// other files in the folder tree, for `Space L`.
    fn link_targets(&self) -> Vec<ExtTarget> {
        let here = self.path.as_deref();
        let (mut maps, files) = here.map(doc::nearby).unwrap_or_default();
        for r in &self.recent {
            if !maps.contains(r) && r.is_file() {
                maps.push(r.clone());
            }
        }
        maps.retain(|m| Some(m.as_path()) != here);
        let mut out = vec![];
        for m in maps.iter().take(100) {
            let Ok(d) = Doc::load(m) else { continue };
            let rel = doc::ref_path(here, m);
            for id in d.preorder().into_iter().take(2000) {
                let n = d.get(id);
                let label = n.text.lines().next().unwrap_or("").trim().to_string();
                let label = if label.is_empty() { "Untitled".to_string() } else { label };
                out.push(ExtTarget { to: format!("{rel}#{}", n.uid), label, place: rel.clone(), kind: ExtKind::MapNode });
            }
        }
        for f in files {
            let r = Ref { to: doc::ref_path(here, &f), label: f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default() };
            out.push(ExtTarget::from_ref(&r, here));
        }
        out
    }

    /// Look through nearby and recent maps for links into this one. Maps
    /// whose file has not changed since the last look are not read again.
    fn scan_backlinks(&mut self) {
        let Some(here) = self.path.clone() else {
            self.backlinks.clear();
            self.bl_cache.clear();
            self.bl_for = None;
            return;
        };
        if self.bl_for.as_ref() != Some(&here) {
            self.bl_cache.clear();
            self.bl_for = Some(here.clone());
        }
        let (mut maps, _) = doc::nearby(&here);
        for r in &self.recent {
            if !maps.contains(r) && r.is_file() {
                maps.push(r.clone());
            }
        }
        maps.retain(|m| *m != here);
        maps.truncate(200);
        let stamp = |m: &Path| std::fs::metadata(m).ok().and_then(|md| Some((md.modified().ok()?, md.len())));
        let mut cache = std::collections::HashMap::new();
        for m in maps {
            let now = stamp(&m);
            let entry = match self.bl_cache.remove(&m) {
                Some((was, links)) if was.is_some() && was == now => (was, links),
                _ => (now, Doc::load(&m).map(|d| doc::backlinks_in(&d, &m, &here)).unwrap_or_default()),
            };
            cache.insert(m, entry);
        }
        self.bl_cache = cache;
        let mut from: Vec<&PathBuf> = self.bl_cache.keys().collect();
        from.sort();
        self.backlinks = from.into_iter().flat_map(|m| self.bl_cache[m].1.clone()).collect();
    }

    /// What links to `id`: nodes in other maps, and in this map by a ref
    /// (in-map links are drawn, so they are not repeated here). The root
    /// also gets links to the map as a whole.
    pub fn backlinks_of(&self, id: NodeId) -> Vec<ExtTarget> {
        let Some(here) = self.path.as_deref() else { return vec![] };
        let uid = &self.doc.get(id).uid;
        let is_root = id == self.doc.root;
        let mut own = doc::backlinks_in(&self.doc, here, here);
        own.retain(|b| self.find_uid(&b.uid).is_some_and(|n| n != id));
        own.iter()
            .chain(self.backlinks.iter())
            .filter(|b| b.to.as_deref() == Some(uid.as_str()) || (is_root && b.to.is_none()))
            .map(|b| {
                let rel = doc::ref_path(Some(here), &b.map);
                let place = if b.map == here { "this map".to_string() } else { rel.clone() };
                let label = if b.text.trim().is_empty() { "Untitled".to_string() } else { b.text.clone() };
                ExtTarget { to: format!("{rel}#{}", b.uid), label, place, kind: ExtKind::Backlink }
            })
            .collect()
    }

    /// `g b`: go to a node that links here (pick one when there are several).
    fn go_backlink(&mut self) {
        let list = self.backlinks_of(self.selected);
        match list.len() {
            0 => self.info("Nothing links here. (Backlinks come from maps in this folder and recent maps.)"),
            1 => self.follow_ref(&Ref { to: list[0].to.clone(), label: list[0].label.clone() }),
            _ => self.open_palette(PaletteKind::LinkedFrom),
        }
    }

    fn find_uid(&self, uid: &str) -> Option<NodeId> {
        self.doc.preorder().into_iter().find(|n| self.doc.get(*n).uid == uid)
    }

    fn push_jump(&mut self) {
        self.jumps.push((self.path.clone(), self.doc.get(self.selected).uid.clone()));
        if self.jumps.len() > 100 {
            self.jumps.remove(0);
        }
    }

    fn jump_to_node(&mut self, id: NodeId) {
        self.push_jump();
        self.reveal(id);
        self.select(id);
    }

    /// `g f`: follow the selected node's link. With several, pick one.
    fn follow_link(&mut self) {
        let id = self.selected;
        let local: Vec<NodeId> = self.doc.links.iter().filter_map(|l| if l.from == id { Some(l.to) } else if l.to == id { Some(l.from) } else { None }).collect();
        let refs = self.doc.get(id).refs.clone();
        match (local.len(), refs.len()) {
            (0, 0) => self.info("This node has no links. Space L adds one."),
            (1, 0) => self.jump_to_node(local[0]),
            (0, 1) => self.follow_ref(&refs[0]),
            _ => self.open_palette(PaletteKind::Follow),
        }
    }

    /// Follow one link (a click in the note panel).
    pub fn follow_ref_pub(&mut self, r: &Ref) {
        self.follow_ref(r);
    }

    fn follow_ref(&mut self, r: &Ref) {
        match r.target(self.path.as_deref()) {
            RefTarget::Url(u) => self.open_external(&u),
            RefTarget::File(p) => {
                if p.exists() {
                    self.open_external(&p.to_string_lossy());
                } else {
                    self.error(format!("{} is not there any more.", display_path(&p)));
                }
            }
            RefTarget::Map(p, uid) => {
                if self.path.as_deref() == Some(p.as_path()) {
                    match uid.as_deref().and_then(|u| self.find_uid(u)) {
                        Some(n) => self.jump_to_node(n),
                        None => self.error("That node is no longer in this map."),
                    }
                    return;
                }
                if !p.is_file() {
                    self.error(format!("{} is not there any more.", display_path(&p)));
                    return;
                }
                if !self.can_leave() {
                    return;
                }
                let back = (self.path.clone(), self.doc.get(self.selected).uid.clone());
                self.open(&p);
                if self.path.as_deref() != Some(p.as_path()) {
                    return;
                }
                self.jumps.push(back);
                let name = p.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
                match uid.as_deref().map(|u| self.find_uid(u)) {
                    Some(Some(n)) => {
                        self.reveal(n);
                        self.select(n);
                        // Land on the node at 100% rather than fitting the whole map.
                        self.fit_pending = false;
                        self.info(format!("In {name}. Ctrl-O goes back."));
                    }
                    Some(None) => self.info(format!("That node is no longer in {name}; showing the map. Ctrl-O goes back.")),
                    None => self.info(format!("In {name}. Ctrl-O goes back.")),
                }
            }
        }
    }

    /// `Ctrl-O`: back to where the last `g f` started.
    fn jump_back(&mut self) {
        let Some((path, uid)) = self.jumps.pop() else {
            self.info("Nothing to go back to.");
            return;
        };
        if path != self.path {
            let Some(p) = path.clone().filter(|p| p.is_file()) else {
                self.error("The map you came from is not there any more.");
                return;
            };
            if !self.can_leave() {
                self.jumps.push((path, uid));
                return;
            }
            self.open(&p);
            if self.path.as_ref() != Some(&p) {
                return;
            }
            self.fit_pending = false;
        }
        if let Some(n) = self.find_uid(&uid) {
            self.reveal(n);
            self.select(n);
        }
    }

    /// Hand a file or URL to the system (Finder's default app, the browser).
    fn open_external(&mut self, what: &str) {
        self.opened.push(what.to_string());
        if cfg!(test) {
            return;
        }
        let spawned = if cfg!(target_os = "macos") {
            std::process::Command::new("open").arg(what).spawn()
        } else if cfg!(target_os = "windows") {
            std::process::Command::new("cmd").args(["/C", "start", ""]).arg(what).spawn()
        } else {
            std::process::Command::new("xdg-open").arg(what).spawn()
        };
        match spawned {
            Ok(_) => self.info(format!("Opened {what}")),
            Err(e) => self.error(format!("Could not open {what}: {e}")),
        }
    }

    // ---- palette -----------------------------------------------------------

    pub fn open_palette(&mut self, kind: PaletteKind) {
        let prefill = match kind {
            PaletteKind::SaveAs => {
                let stem: String = self.doc.get(self.doc.root).text.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
                let stem = stem.trim_matches('-').to_lowercase();
                let stem = if stem.is_empty() { "untitled".to_string() } else { stem };
                match &self.path {
                    Some(p) => display_path(p),
                    None => format!("~/Documents/{stem}.mind"),
                }
            }
            _ => String::new(),
        };
        let folds = self.doc.preorder().into_iter().map(|n| (n, self.doc.get(n).folded)).collect();
        if self.mode == Mode::Insert {
            self.commit_edit();
        }
        let ext = if kind == PaletteKind::LinkTo { self.link_targets() } else { vec![] };
        self.palette = Some(Palette {
            ext,
            kind,
            input: TextEdit::new(&prefill, true, false),
            rows: vec![],
            sel: 0,
            origin: self.selected,
            origin_theme: crate::theme::choice(),
            folds,
            wild: None,
        });
        self.mode = Mode::Palette;
        self.resolver.reset();
        self.refresh_palette();
    }

    fn refresh_palette(&mut self) {
        let backs = match self.palette.as_ref() {
            Some(p) if p.kind == PaletteKind::LinkedFrom => self.backlinks_of(p.origin),
            _ => vec![],
        };
        let Some(pal) = self.palette.as_mut() else { return };
        let q = pal.input.text.clone();
        let mut rows = vec![];
        let asked_about = self.doc.get(pal.origin).text.replace('\n', " ");
        match pal.kind {
            PaletteKind::AskClaude => {
                if !q.trim().is_empty() {
                    rows.push(Row::Ex(Action::AskClaude(q.trim().to_string()), format!("Ask Claude about \u{201c}{asked_about}\u{201d}")));
                }
            }
            PaletteKind::Command => {
                if let Some(a) = keys::parse_ex(&q) {
                    rows.push(Row::Ex(a, format!(":{}", q.trim())));
                }
                let mut cmds: Vec<(i32, usize, Vec<usize>)> = keys::COMMANDS
                    .iter()
                    .enumerate()
                    .filter_map(|(i, c)| search::fuzzy(&q, c.name).map(|f| (f.score, i, f.indices)))
                    .collect();
                if !q.is_empty() {
                    cmds.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
                    cmds.truncate(6);
                }
                rows.extend(cmds.into_iter().map(|(_, i, m)| Row::Command(i, m)));
                if !q.trim().is_empty() {
                    rows.extend(search::find_nodes(&self.doc, &q, 4).into_iter().map(Row::Node));
                }
            }
            PaletteKind::NewMap => {
                let mut t: Vec<(i32, usize, Vec<usize>)> =
                    TEMPLATES.iter().enumerate().filter_map(|(i, t)| search::fuzzy(&q, t.name).map(|f| (f.score, i, f.indices))).collect();
                if !q.is_empty() {
                    t.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
                }
                rows.extend(t.into_iter().map(|(_, i, m)| Row::Template(i, m)));
            }
            PaletteKind::Fields => {
                let node = self.doc.get(pal.origin);
                let mut names: Vec<String> = self.doc.columns.clone();
                for k in node.fields.keys() {
                    if !names.contains(k) {
                        names.push(k.clone());
                    }
                }
                let exact = names.iter().any(|n| n.eq_ignore_ascii_case(q.trim()));
                for name in names {
                    if let Some(f) = search::fuzzy(&q, &name) {
                        let v = node.fields.get(&name).cloned().unwrap_or_default();
                        rows.push(Row::Field(name, f.indices, v));
                    }
                }
                if !q.trim().is_empty() && !exact {
                    rows.push(Row::Ex(Action::AddField(q.trim().to_string()), format!("Add field \"{}\"", q.trim())));
                }
            }
            PaletteKind::Themes => {
                use crate::theme::{Kind, AUTO, THEMES};
                if let Some(f) = search::fuzzy(&q, "Auto (follow system)") {
                    rows.push(Row::Theme(AUTO, f.indices));
                }
                for kind in [Kind::Light, Kind::Dark, Kind::Care] {
                    for (i, t) in THEMES.iter().enumerate().filter(|(_, t)| t.kind == kind) {
                        if let Some(f) = search::fuzzy(&q, t.name) {
                            rows.push(Row::Theme(i, f.indices));
                        }
                    }
                }
                // Start on the theme in use, so arrows move from there.
                let current = pal.origin_theme;
                if q.is_empty() {
                    if let Some(i) = rows.iter().position(|r| matches!(r, Row::Theme(t, _) if *t == current)) {
                        pal.rows = rows;
                        pal.sel = i;
                        return;
                    }
                }
            }
            PaletteKind::Examples => {
                if let Some(dir) = &self.examples {
                    for (p, title, kind) in list_examples(dir) {
                        if let Some(f) = search::fuzzy(&q, &format!("{title} {}", kind.name())) {
                            let marks = f.indices.into_iter().filter(|i| *i < title.chars().count()).collect();
                            rows.push(Row::Example(p, marks, title, kind.name()));
                        }
                    }
                }
            }
            PaletteKind::LinkTo => {
                let hits = if q.trim().is_empty() {
                    self.doc.preorder().into_iter().take(200).map(|id| NodeHit { id, score: 0, title_marks: vec![], snippet: None }).collect()
                } else {
                    search::find_nodes(&self.doc, &q, 200)
                };
                // A URL or the path of an existing file, typed in, comes first.
                let typed = q.trim();
                if doc::is_url(typed) {
                    rows.push(Row::Ext(ExtTarget { to: typed.to_string(), label: typed.to_string(), place: "web".into(), kind: ExtKind::Url }, vec![]));
                } else if typed.starts_with(['/', '~', '.']) {
                    let p = expand_path(typed);
                    if p.is_file() {
                        let to = doc::ref_path(self.path.as_deref(), &p);
                        let r = Ref { to, label: p.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default() };
                        rows.push(Row::Ext(ExtTarget::from_ref(&r, self.path.as_deref()), vec![]));
                    }
                }
                rows.extend(hits.into_iter().filter(|h| h.id != pal.origin).map(Row::Node));
                let mut found: Vec<(i32, Row)> = vec![];
                for t in &pal.ext {
                    if let Some(f) = search::fuzzy(&q, &format!("{} {}", t.label, t.place)) {
                        let n = t.label.chars().count();
                        found.push((f.score, Row::Ext(t.clone(), f.indices.into_iter().filter(|i| *i < n).collect())));
                    }
                }
                // Best matches first, other maps before files; stable within a kind.
                found.sort_by_key(|(score, r)| (matches!(r, Row::Ext(t, _) if t.kind == ExtKind::File), -score));
                rows.extend(found.into_iter().take(300).map(|(_, r)| r));
            }
            PaletteKind::LinkedFrom => {
                for t in backs {
                    if let Some(f) = search::fuzzy(&q, &t.label) {
                        rows.push(Row::Ext(t, f.indices));
                    }
                }
            }
            PaletteKind::Follow => {
                let id = pal.origin;
                for other in self.doc.links.iter().filter_map(|l| if l.from == id { Some(l.to) } else if l.to == id { Some(l.from) } else { None }) {
                    if search::fuzzy(&q, &self.doc.get(other).text).is_some() {
                        rows.push(Row::Node(NodeHit { id: other, score: 0, title_marks: vec![], snippet: None }));
                    }
                }
                for r in &self.doc.get(id).refs {
                    let t = ExtTarget::from_ref(r, self.path.as_deref());
                    if let Some(f) = search::fuzzy(&q, &t.label) {
                        rows.push(Row::Ext(t, f.indices));
                    }
                }
            }
            PaletteKind::FindNode | PaletteKind::MoveTo => {
                let hits = if q.trim().is_empty() {
                    self.doc.preorder().into_iter().take(200).map(|id| NodeHit { id, score: 0, title_marks: vec![], snippet: None }).collect()
                } else {
                    search::find_nodes(&self.doc, &q, 200)
                };
                let moving = pal.origin;
                rows.extend(hits.into_iter().filter(|h| pal.kind != PaletteKind::MoveTo || !self.doc.is_ancestor(moving, h.id)).map(Row::Node));
            }
            PaletteKind::FullText => {
                rows.extend(search::full_text(&self.doc, &q, 200).into_iter().map(Row::Node));
            }
            PaletteKind::OpenRecent | PaletteKind::Open => {
                if pal.kind == PaletteKind::Open && !q.trim().is_empty() {
                    rows.push(Row::Ex(Action::Open(q.trim().to_string()), format!("Open {}", display_path(&expand_path(&q)))));
                }
                for p in &self.recent {
                    let s = display_path(p);
                    if let Some(f) = search::fuzzy(&q, &s) {
                        rows.push(Row::Path(p.clone(), f.indices));
                    }
                }
            }
            PaletteKind::SaveAs => {
                if !q.trim().is_empty() {
                    let mut p = expand_path(&q);
                    if p.extension().is_none() {
                        p.set_extension("mind");
                    }
                    rows.push(Row::Ex(Action::SaveAs(q.trim().to_string()), format!("Save to {}", display_path(&p))));
                }
            }
        }
        pal.rows = rows;
        pal.sel = 0;
        self.preview_palette();
    }

    fn preview_palette(&mut self) {
        let Some(pal) = &self.palette else { return };
        if pal.kind == PaletteKind::Themes {
            if let Some(Row::Theme(i, _)) = pal.rows.get(pal.sel) {
                crate::theme::set_choice(*i);
                self.theme_changed = true;
            }
            return;
        }
        if !matches!(pal.kind, PaletteKind::FindNode | PaletteKind::FullText) {
            return;
        }
        if let Some(Row::Node(h)) = pal.rows.get(pal.sel) {
            let id = h.id;
            self.reveal(id);
            self.select(id);
        }
    }

    fn close_palette(&mut self, restore: bool) {
        if let Some(pal) = self.palette.take() {
            if restore && pal.kind == PaletteKind::Themes {
                crate::theme::set_choice(pal.origin_theme);
                self.theme_changed = true;
            }
            if restore {
                for (id, f) in pal.folds {
                    if self.doc.contains(id) {
                        self.doc.get_mut(id).folded = f;
                    }
                }
                if self.doc.contains(pal.origin) {
                    self.select(pal.origin);
                }
            }
        }
        if self.mode == Mode::Palette {
            self.mode = Mode::Normal;
        }
    }

    fn key_palette(&mut self, key: &str) -> bool {
        let Some(pal) = self.palette.as_mut() else {
            self.mode = Mode::Normal;
            return true;
        };
        let n = pal.rows.len();
        if key != "tab" && key != "shift-tab" {
            pal.wild = None;
        }
        match key {
            "escape" => {
                self.close_palette(true);
                return true;
            }
            "down" | "ctrl-n" | "ctrl-j" => {
                if n > 0 {
                    pal.sel = (pal.sel + 1) % n;
                }
                self.preview_palette();
                return true;
            }
            "up" | "ctrl-p" | "ctrl-k" => {
                if n > 0 {
                    pal.sel = (pal.sel + n - 1) % n;
                }
                self.preview_palette();
                return true;
            }
            "tab" => {
                self.complete(1);
                return true;
            }
            "shift-tab" => {
                self.complete(-1);
                return true;
            }
            "enter" => {
                self.run_palette_row();
                return true;
            }
            _ => {}
        }
        if pal.kind == PaletteKind::Command && key == "backspace" && pal.input.text.is_empty() {
            self.close_palette(true);
            return true;
        }
        match pal.input.key(key) {
            EditOutcome::Changed => {
                self.refresh_palette();
                true
            }
            EditOutcome::Ignored => false,
            _ => true,
        }
    }

    // ---- tab completion ------------------------------------------------------

    /// Step through completions (+1 Tab, -1 Shift+Tab).
    fn complete(&mut self, dir: i32) {
        let Some(pal) = self.palette.as_ref() else { return };
        let mut wild = match pal.wild.clone() {
            Some(w) => w,
            None => {
                let items = self.completions();
                if items.is_empty() {
                    return;
                }
                Wild { original: pal.input.text.clone(), items, pos: None }
            }
        };
        let n = wild.items.len();
        wild.pos = match (wild.pos, dir > 0) {
            (None, true) => Some(0),
            (None, false) => Some(n - 1),
            (Some(i), true) => (i + 1 < n).then_some(i + 1),
            (Some(i), false) => i.checked_sub(1),
        };
        let text = wild.pos.map(|i| wild.items[i].clone()).unwrap_or_else(|| wild.original.clone());
        // A single match is simply completed; the next Tab starts afresh
        // (inside the folder, when it was a folder).
        let keep = n > 1;
        let Some(pal) = self.palette.as_mut() else { return };
        pal.input = TextEdit::new(&text, true, false);
        self.refresh_palette();
        let Some(pal) = self.palette.as_mut() else { return };
        pal.wild = keep.then_some(wild);
        // Point the list at the row the text names, so Enter acts on it.
        if let Some(i) = pal.rows.iter().position(|r| row_text(&self.doc, r).as_deref() == Some(text.as_str())) {
            pal.sel = i;
        }
        self.preview_palette();
    }

    /// Candidates for what is in the dialog's input now.
    fn completions(&self) -> Vec<String> {
        let Some(pal) = self.palette.as_ref() else { return vec![] };
        let q = pal.input.text.clone();
        let from_rows = || -> Vec<String> {
            let mut v: Vec<String> = pal.rows.iter().filter_map(|r| row_text(&self.doc, r)).collect();
            dedup_keep_order(&mut v);
            v
        };
        match pal.kind {
            PaletteKind::SaveAs => path_completions(&q),
            // Recent maps by name, or the file system once it looks like a path.
            PaletteKind::Open | PaletteKind::OpenRecent => {
                if q.starts_with(['/', '~', '.']) || q.contains('/') {
                    path_completions(&q)
                } else {
                    from_rows()
                }
            }
            PaletteKind::AskClaude => vec![],
            PaletteKind::Command => {
                let trimmed = q.trim_start();
                match trimmed.split_once(char::is_whitespace) {
                    Some((cmd, arg)) => {
                        let arg = arg.trim_start();
                        let fields: Vec<String> = {
                            let mut f: Vec<String> = self.doc.columns.clone();
                            for id in self.doc.preorder() {
                                f.extend(self.doc.get(id).fields.keys().cloned());
                            }
                            dedup_keep_order(&mut f);
                            f
                        };
                        let pick = |cands: Vec<String>, part: &str| -> Vec<String> {
                            let low = part.to_lowercase();
                            cands.into_iter().filter(|c| c.to_lowercase().starts_with(&low)).collect()
                        };
                        let (cands, prefix) = match cmd {
                            "e" | "edit" | "o" | "open" | "w" | "write" | "saveas" | "sav" | "win" | "window" => {
                                (path_completions(arg), String::new())
                            }
                            "theme" | "colorscheme" | "colo" => {
                                let mut t = vec!["auto".to_string()];
                                t.extend(crate::theme::THEMES.iter().map(|t| t.slug.to_string()));
                                (pick(t, arg), String::new())
                            }
                            "style" => (pick(crate::theme::NodeStyle::ALL.iter().map(|s| s.slug().to_string()).collect(), arg), String::new()),
                            "focus" | "motion" | "animation" => (pick(vec!["on".into(), "off".into()], arg), String::new()),
                            "role" => (pick(crate::doc::Role::ALL.iter().map(|r| r.key().to_string()).collect(), arg), String::new()),
                            "column" | "col" | "field" | "delcolumn" | "delcol" => (pick(fields, arg), String::new()),
                            "claude" => match arg.split_once(char::is_whitespace) {
                                Some(("model", m)) => (pick(vec!["sonnet".into(), "opus".into(), "haiku".into(), "fable".into(), "default".into()], m.trim_start()), "model ".to_string()),
                                Some(("path", p)) => (path_completions(p.trim_start()), "path ".to_string()),
                                _ => (pick(vec!["code".into(), "api".into(), "model".into(), "path".into()], arg), String::new()),
                            },
                            _ => (vec![], String::new()),
                        };
                        cands.into_iter().map(|c| format!("{cmd} {prefix}{c}")).collect()
                    }
                    None => {
                        // Command names in the list, then ex commands that start with what was typed.
                        let mut v = from_rows();
                        let low = trimmed.to_lowercase();
                        for ex in EX_COMMANDS {
                            if !low.is_empty() && ex.starts_with(&low) {
                                v.push(ex.to_string());
                            }
                        }
                        dedup_keep_order(&mut v);
                        v
                    }
                }
            }
            _ => from_rows(),
        }
    }

    fn run_palette_row(&mut self) {
        let Some(pal) = self.palette.as_ref() else { return };
        let kind = pal.kind;
        let query = pal.input.text.clone();
        let row = pal.rows.get(pal.sel).cloned();
        let hits: Vec<NodeId> = pal.rows.iter().filter_map(|r| if let Row::Node(h) = r { Some(h.id) } else { None }).collect();
        let origin = pal.origin;
        match row {
            None => {
                if kind == PaletteKind::Command && !query.trim().is_empty() {
                    self.error(format!("Not a command: {}", query.trim()));
                }
                // Esc-equivalent on an empty New map list keeps the current map.
                self.close_palette(true);
            }
            Some(Row::Ex(a, _)) => {
                self.close_palette(false);
                self.apply(a);
            }
            Some(Row::Command(i, _)) => {
                self.close_palette(false);
                self.apply((keys::COMMANDS[i].action)());
            }
            Some(Row::Path(p, _)) => {
                self.close_palette(false);
                if self.can_leave() {
                    self.open(&p);
                }
            }
            Some(Row::Field(name, _, _)) => {
                self.close_palette(false);
                self.selected = origin;
                self.checkpoint();
                self.begin_field_edit(origin, &name, false);
            }
            Some(Row::Theme(i, _)) => {
                self.close_palette(false);
                self.set_theme(i);
            }
            Some(Row::Example(p, ..)) => {
                self.close_palette(false);
                self.open_example(&p);
            }
            Some(Row::Template(i, _)) => {
                self.close_palette(false);
                self.start_from_template(&TEMPLATES[i]);
            }
            Some(Row::Ext(t, _)) => {
                if matches!(kind, PaletteKind::Follow | PaletteKind::LinkedFrom) {
                    self.close_palette(false);
                    self.follow_ref(&Ref { to: t.to, label: t.label });
                    return;
                }
                self.close_palette(true);
                self.checkpoint();
                let where_ = match t.kind {
                    ExtKind::MapNode => format!(" in {}", t.place),
                    _ => String::new(),
                };
                let added = self.doc.toggle_ref(origin, Ref { to: t.to, label: t.label.clone() });
                self.touched();
                self.info(if added {
                    format!("Linked to \"{}\"{where_}. g f follows it; Space L and the same target removes it.", t.label)
                } else {
                    format!("Removed the link to \"{}\".", t.label)
                });
            }
            Some(Row::Node(h)) if kind == PaletteKind::Follow => {
                self.close_palette(false);
                self.jump_to_node(h.id);
            }
            Some(Row::Node(h)) if kind == PaletteKind::LinkTo => {
                self.close_palette(true);
                self.checkpoint();
                let added = self.doc.toggle_link(origin, h.id);
                self.touched();
                let name = self.doc.get(h.id).text.clone();
                self.info(if added { format!("Linked to \"{name}\". Space L and the same node removes it.") } else { format!("Removed the link to \"{name}\".") });
            }
            Some(Row::Node(h)) => {
                if kind == PaletteKind::MoveTo {
                    self.close_palette(true);
                    self.checkpoint();
                    if self.doc.reparent(origin, h.id, None) {
                        self.select(origin);
                        self.touched();
                        self.info(format!("Moved under \"{}\"", self.doc.get(h.id).text));
                    } else {
                        self.undo.pop();
                        self.error("Can't move a branch under itself.");
                    }
                    return;
                }
                self.close_palette(false);
                self.reveal(h.id);
                self.select(h.id);
                if matches!(kind, PaletteKind::FindNode | PaletteKind::FullText) && !query.trim().is_empty() {
                    let idx = hits.iter().position(|x| *x == h.id).unwrap_or(0);
                    if hits.len() > 1 {
                        self.info(format!("\"{}\" {} of {}. n next, N previous.", query.trim(), idx + 1, hits.len()));
                    }
                    self.search = Some(Search { query: query.trim().to_string(), hits, idx });
                }
            }
        }
    }

    // ---- view helpers ------------------------------------------------------

    pub fn editing_title(&self) -> Option<(NodeId, &TextEdit)> {
        match &self.edit {
            Some((EditTarget::Title(id), ed)) => Some((*id, ed)),
            _ => None,
        }
    }
    /// The note open full-window, if any.
    pub fn note_page_edit(&self) -> Option<(NodeId, &TextEdit)> {
        self.editing_note().filter(|_| self.note_page)
    }

    pub fn editing_note(&self) -> Option<(NodeId, &TextEdit)> {
        if self.field_edit.is_some() {
            return None;
        }
        match &self.edit {
            Some((EditTarget::Note(id), ed)) => Some((*id, ed)),
            _ => None,
        }
    }

    /// Where a visual export of this map goes.
    pub fn export_path(&self, f: ExportFormat) -> Option<PathBuf> {
        self.path.as_ref().map(|p| p.with_extension(f.ext()))
    }

    /// Tree table with a field column selected: that field's name.
    pub fn table_field(&self) -> Option<String> {
        if self.doc.layout != LayoutKind::TreeTable || self.outline || self.col == 0 {
            return None;
        }
        self.doc.columns.get(self.col - 1).cloned()
    }

    /// Move the caret of the active text field (mouse click inside the text).
    pub fn set_cursor(&mut self, byte: usize) {
        if let Some(f) = self.text_field() {
            let mut b = byte.min(f.text.len());
            while !f.text.is_char_boundary(b) {
                b -= 1;
            }
            f.cursor = b;
            f.marked = None;
            f.anchor = None;
        }
    }

    /// Move the caret to `byte`, extending the selection (shift-click, drag).
    pub fn extend_to(&mut self, byte: usize) {
        let Some(f) = self.text_field() else { return };
        let anchor = f.anchor.unwrap_or(f.cursor);
        self.set_cursor(byte);
        if let Some(f) = self.text_field() {
            f.anchor = Some(anchor);
        }
    }

    pub fn editing_field(&self) -> Option<(&FieldEdit, &TextEdit)> {
        match (&self.field_edit, &self.edit) {
            (Some(f), Some((_, ed))) => Some((f, ed)),
            _ => None,
        }
    }

    /// Use node style `s` in every window, and remember it.
    pub fn set_node_style(&mut self, s: crate::theme::NodeStyle) {
        crate::theme::set_node_style(s);
        self.theme_changed = true;
        save_settings(self.config_dir.as_deref());
        let note = match self.doc.layout {
            LayoutKind::Board | LayoutKind::Matrix | LayoutKind::Document | LayoutKind::TreeTable | LayoutKind::Sentence => " (this map type keeps its own layout; the style shows on node maps)",
            _ => "",
        };
        self.info(format!("Node style: {}{note}", s.name()));
    }

    /// Use theme `i` (or theme::AUTO) in every window, and remember it.
    pub fn set_theme(&mut self, i: usize) {
        crate::theme::set_choice(i);
        self.theme_changed = true;
        save_settings(self.config_dir.as_deref());
        let name = if i == crate::theme::AUTO { "Auto (follows the system)" } else { crate::theme::THEMES[i].name };
        self.info(format!("Theme: {name}"));
    }

    /// The node the open palette acts on (for Move to and Link to).
    pub fn palette_origin(&self) -> Option<NodeId> {
        self.palette.as_ref().map(|p| p.origin)
    }

    pub fn is_linked(&self, a: NodeId, b: NodeId) -> bool {
        self.doc.links.iter().any(|l| (l.from == a && l.to == b) || (l.from == b && l.to == a))
    }

    pub fn is_search_hit(&self, id: NodeId) -> bool {
        self.search.as_ref().map(|s| s.hits.contains(&id)).unwrap_or(false)
    }

    pub fn breadcrumb(&self) -> Vec<String> {
        self.doc.path(self.selected).into_iter().map(|n| {
            let t = &self.doc.get(n).text;
            if t.is_empty() { "Untitled".to_string() } else { t.clone() }
        }).collect()
    }

    /// Unsaved work, including an edit in progress.
    pub fn has_unsaved(&self) -> bool {
        self.dirty || self.edit.as_ref().map(|(_, e)| e.text != self.edit_original || self.edit_is_new).unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::tests::Stub;

    fn typ(app: &mut App, s: &str) {
        // Like the platform: try the key first, and insert text if it was not used.
        for ch in s.chars() {
            let t = ch.to_string();
            let key = if ch == ' ' { "space".to_string() } else { t.clone() };
            if !app.key(&key) {
                app.insert_text(&t);
            }
            app.relayout(&Stub);
        }
    }
    fn k(app: &mut App, keys: &str) {
        for key in keys.split(' ') {
            app.key(key);
            app.relayout(&Stub);
        }
    }

    fn tmpdir() -> PathBuf {
        let d = std::env::temp_dir().join(format!("mindapp-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn built() -> App {
        let mut a = App::new(None);
        typ(&mut a, "Plan");
        k(&mut a, "tab");
        typ(&mut a, "Storage");
        k(&mut a, "tab");
        typ(&mut a, "Autosave");
        k(&mut a, "enter");
        typ(&mut a, "Recent files");
        k(&mut a, "escape");
        a
    }

    #[test]
    fn new_map_starts_in_insert_and_builds_tree() {
        let a = built();
        assert_eq!(a.mode, Mode::Normal);
        let root = a.doc.root;
        assert_eq!(a.doc.get(root).text, "Plan");
        let storage = a.doc.get(root).children[0];
        let kids: Vec<_> = a.doc.get(storage).children.iter().map(|c| a.doc.get(*c).text.clone()).collect();
        assert_eq!(kids, vec!["Autosave", "Recent files"]);
    }

    #[test]
    fn empty_new_node_is_discarded_and_undo_is_clean() {
        let mut a = built();
        let before = a.doc.len();
        k(&mut a, "o escape");
        assert_eq!(a.doc.len(), before);
        k(&mut a, "u");
        // the undo took back the last real edit (adding "Recent files")
        assert_eq!(a.doc.len(), before - 1);
    }

    #[test]
    fn modal_navigation_and_fold() {
        let mut a = built();
        k(&mut a, "g g");
        assert!(a.doc.is_root(a.selected));
        k(&mut a, "l");
        assert_eq!(a.doc.get(a.selected).text, "Storage");
        k(&mut a, "z a");
        assert!(a.doc.get(a.selected).folded);
        k(&mut a, "l");
        assert_eq!(a.doc.get(a.selected).text, "Storage", "folded branch blocks descent");
        k(&mut a, "z R l");
        assert_eq!(a.doc.get(a.selected).text, "Autosave");
    }

    #[test]
    fn rename_undo_redo() {
        let mut a = built();
        k(&mut a, "g g S");
        typ(&mut a, "Plan v2");
        k(&mut a, "escape");
        assert_eq!(a.doc.get(a.doc.root).text, "Plan v2");
        k(&mut a, "u");
        assert_eq!(a.doc.get(a.doc.root).text, "Plan");
        k(&mut a, "ctrl-r");
        assert_eq!(a.doc.get(a.doc.root).text, "Plan v2");
        // entering and leaving insert without changes records nothing
        let depth = a.undo.len();
        k(&mut a, "i escape");
        assert_eq!(a.undo.len(), depth);
    }

    #[test]
    fn cut_paste_and_root_protected() {
        let mut a = built();
        k(&mut a, "g g d d");
        assert!(matches!(a.message, Some((_, Tone::Error, _))));
        k(&mut a, "l d d");
        assert_eq!(a.doc.len(), 1);
        k(&mut a, "p");
        assert_eq!(a.doc.len(), 4);
    }

    #[test]
    fn leader_color_and_export_without_path() {
        let mut a = built();
        k(&mut a, "g g l space c 5");
        assert_eq!(a.doc.get(a.selected).color, Some(4));
        k(&mut a, "space e m");
        assert!(matches!(&a.message, Some((m, Tone::Error, _)) if m.contains("Save the map first")));
    }

    #[test]
    fn fuzzy_find_previews_and_esc_restores() {
        let mut a = built();
        k(&mut a, "g g");
        let root = a.selected;
        k(&mut a, "/");
        assert_eq!(a.mode, Mode::Palette);
        typ(&mut a, "rcnt");
        assert_eq!(a.doc.get(a.selected).text, "Recent files", "live preview");
        k(&mut a, "escape");
        assert_eq!(a.selected, root);
        k(&mut a, "/");
        typ(&mut a, "auto");
        k(&mut a, "enter");
        assert_eq!(a.doc.get(a.selected).text, "Autosave");
        assert_eq!(a.mode, Mode::Normal);
    }

    #[test]
    fn backlinks_from_other_maps() {
        let d = tmpdir();
        std::fs::write(d.join("a.mind"), r#"{"format":"mindproject/1","root":{"id":"a0","text":"Alpha","children":[{"id":"a1","text":"Goal"},{"id":"a2","text":"Also here","refs":[{"to":"a.mind#a1"}]}]}}"#).unwrap();
        std::fs::create_dir_all(d.join("sub")).unwrap();
        std::fs::write(
            d.join("sub/b.mind"),
            r#"{"format":"mindproject/1","root":{"id":"b0","text":"Beta","children":[{"id":"b1","text":"Why it matters","refs":[{"to":"../a.mind#a1","label":"Goal"}]},{"id":"b2","text":"See Alpha","refs":[{"to":"../a.mind"}]}]}}"#,
        )
        .unwrap();
        let mut a = App::new(None);
        a.open(&d.join("a.mind"));
        let goal = a.find_uid("a1").unwrap();
        let back = a.backlinks_of(goal);
        let labels: Vec<(&str, &str)> = back.iter().map(|t| (t.label.as_str(), t.place.as_str())).collect();
        assert_eq!(labels, vec![("Also here", "this map"), ("Why it matters", "sub/b.mind")]);
        // A link to the map as a whole is a backlink of its root.
        assert_eq!(a.backlinks_of(a.doc.root).iter().map(|t| t.label.as_str()).collect::<Vec<_>>(), vec!["See Alpha"]);
        assert!(a.backlinks_of(a.find_uid("a2").unwrap()).is_empty());

        // g b with two backlinks asks which; picking the other map goes there.
        a.select(goal);
        k(&mut a, "g b");
        assert_eq!(a.palette.as_ref().map(|p| p.kind), Some(PaletteKind::LinkedFrom));
        k(&mut a, "down enter");
        assert_eq!(a.path.as_deref(), Some(d.join("sub/b.mind").as_path()));
        assert_eq!(a.doc.get(a.selected).uid, "b1");
        k(&mut a, "ctrl-o");
        assert_eq!(a.selected, a.find_uid("a1").unwrap());
        // With one backlink, g b goes straight there.
        a.select(a.doc.root);
        k(&mut a, "g b");
        assert_eq!(a.doc.get(a.selected).uid, "b2");
        // Backlinks keep up with other maps changing while this one is open.
        assert_eq!(a.path.as_deref(), Some(d.join("sub/b.mind").as_path()));
        std::fs::write(d.join("sub/c.mind"), r#"{"format":"mindproject/1","root":{"id":"c0","text":"Gamma","refs":[{"to":"b.mind#b1"}]}}"#).unwrap();
        let t0 = Instant::now();
        a.tick(t0 + Duration::from_secs(60));
        assert_eq!(a.backlinks_of(a.find_uid("b1").unwrap()).iter().map(|t| t.label.as_str()).collect::<Vec<_>>(), vec!["Gamma"]);
        std::fs::write(d.join("sub/c.mind"), r#"{"format":"mindproject/1","root":{"id":"c0","text":"Gamma, unlinked"}}"#).unwrap();
        a.tick(t0 + Duration::from_secs(61));
        assert_eq!(a.backlinks_of(a.find_uid("b1").unwrap()).len(), 1, "too soon: not checked again yet");
        a.tick(t0 + Duration::from_secs(63));
        assert!(a.backlinks_of(a.find_uid("b1").unwrap()).is_empty(), "the removed link is gone");
        // And from b, linking back to a shows up in a's backlinks once a reopens.
        k(&mut a, "space L");
        typ(&mut a, "also here");
        k(&mut a, "enter");
        k(&mut a, "ctrl-o");
        let n = a.find_uid("a2").unwrap();
        assert_eq!(a.backlinks_of(n).iter().map(|t| t.label.as_str()).collect::<Vec<_>>(), vec!["See Alpha"]);
    }

    #[test]
    fn links_to_other_maps_files_and_urls() {
        let d = tmpdir();
        let map = |root: (&str, &str), kid: (&str, &str)| {
            format!(r#"{{"format":"mindproject/1","root":{{"id":"{}","text":"{}","children":[{{"id":"{}","text":"{}"}}]}}}}"#, root.0, root.1, kid.0, kid.1)
        };
        std::fs::write(d.join("a.mind"), map(("a0", "Alpha"), ("a1", "Here"))).unwrap();
        std::fs::write(d.join("b.mind"), map(("b0", "Beta"), ("bt", "Target node"))).unwrap();
        std::fs::create_dir_all(d.join("sub")).unwrap();
        std::fs::write(d.join("sub/c.mind"), map(("c0", "Gamma"), ("c1", "Deep idea"))).unwrap();
        std::fs::write(d.join("spec.txt"), "a spec").unwrap();
        let mut a = App::new(None);
        a.open(&d.join("a.mind"));
        let here = a.find_uid("a1").unwrap();
        a.select(here);

        // Space L lists nodes of other maps in the folder tree, and files.
        k(&mut a, "space L");
        typ(&mut a, "target");
        let first = a.palette.as_ref().unwrap().rows.first().cloned();
        assert!(matches!(&first, Some(Row::Ext(t, _)) if t.label == "Target node" && t.to == "b.mind#bt" && t.kind == ExtKind::MapNode), "{first:?}");
        k(&mut a, "enter");
        assert_eq!(a.doc.get(here).refs, vec![Ref { to: "b.mind#bt".into(), label: "Target node".into() }]);
        k(&mut a, "space L");
        typ(&mut a, "deep");
        assert!(a.palette.as_ref().unwrap().rows.iter().any(|r| matches!(r, Row::Ext(t, _) if t.to == "sub/c.mind#c1")));
        k(&mut a, "escape");

        // g f follows into the other map (saving this one); Ctrl-O comes back.
        k(&mut a, "g f");
        assert_eq!(a.path.as_deref(), Some(d.join("b.mind").as_path()));
        assert_eq!(a.doc.get(a.selected).uid, "bt");
        assert!(Doc::load(&d.join("a.mind")).unwrap().preorder().len() == 2, "a.mind was saved");
        k(&mut a, "ctrl-o");
        assert_eq!(a.path.as_deref(), Some(d.join("a.mind").as_path()));
        assert_eq!(a.selected, a.find_uid("a1").unwrap());
        let here = a.selected;
        assert_eq!(a.doc.get(here).refs.len(), 1, "the link was saved with the map");

        // A typed URL and a file; with several links g f asks which.
        k(&mut a, "space L");
        typ(&mut a, "https://example.com/x");
        k(&mut a, "enter");
        k(&mut a, "space L");
        typ(&mut a, "spec");
        assert!(matches!(a.palette.as_ref().unwrap().rows.first(), Some(Row::Ext(t, _)) if t.kind == ExtKind::File && t.to == "spec.txt"));
        k(&mut a, "enter");
        assert_eq!(a.doc.get(here).refs.len(), 3);
        k(&mut a, "g f");
        assert_eq!(a.palette.as_ref().map(|p| p.kind), Some(PaletteKind::Follow));
        assert_eq!(a.palette.as_ref().unwrap().rows.len(), 3);
        k(&mut a, "down enter");
        assert_eq!(a.opened, vec!["https://example.com/x".to_string()]);
        a.follow_ref(&Ref { to: "spec.txt".into(), label: String::new() });
        assert_eq!(a.opened.last().map(|s| s.ends_with("spec.txt")), Some(true));
        a.follow_ref(&Ref { to: "gone.pdf".into(), label: String::new() });
        assert_eq!(a.opened.len(), 2, "a missing file is not opened");

        // The same target again removes the link; undo brings it back.
        k(&mut a, "space L");
        typ(&mut a, "target");
        k(&mut a, "enter");
        assert_eq!(a.doc.get(here).refs.len(), 2);
        k(&mut a, "u");
        assert_eq!(a.doc.get(here).refs.len(), 3);
        // Pasting a copied node keeps its links.
        k(&mut a, "y y p");
        assert_eq!(a.doc.get(a.selected).refs.len(), 3);
        // Nothing to go back to now.
        k(&mut a, "ctrl-o");
        assert_eq!(a.path.as_deref(), Some(d.join("a.mind").as_path()));
    }

    #[test]
    fn e_opens_the_note_full_window_and_esc_returns() {
        let mut a = built();
        k(&mut a, "g g l e");
        assert!(a.note_page_edit().is_some());
        typ(&mut a, "# Hi");
        k(&mut a, "enter");
        typ(&mut a, "- x");
        k(&mut a, "enter");
        assert_eq!(a.note_page_edit().unwrap().1.text, "# Hi\n- x\n- ");
        k(&mut a, "escape");
        assert!(a.note_page_edit().is_none());
        assert_eq!(a.mode, Mode::Normal);
        assert_eq!(a.doc.get(a.selected).note, "# Hi\n- x\n-");
        // Space t still opens the small panel.
        k(&mut a, "space t");
        assert!(a.editing_note().is_some() && a.note_page_edit().is_none());
    }

    #[test]
    fn full_text_search_hits_notes_and_n_cycles() {
        let mut a = built();
        // add notes
        k(&mut a, "g g l space t");
        typ(&mut a, "Write a temp file then rename it");
        k(&mut a, "escape");
        assert_eq!(a.doc.get(a.selected).note, "Write a temp file then rename it");
        k(&mut a, "l space t");
        typ(&mut a, "Debounce the temp write");
        k(&mut a, "escape g g space /");
        typ(&mut a, "temp");
        let pal = a.palette.as_ref().unwrap();
        assert_eq!(pal.rows.len(), 2);
        k(&mut a, "enter");
        let first = a.selected;
        k(&mut a, "n");
        assert_ne!(a.selected, first);
        k(&mut a, "n");
        assert_eq!(a.selected, first);
    }

    #[test]
    fn command_palette_ex_and_commands() {
        let dir = tmpdir();
        let mut a = built();
        k(&mut a, ":");
        let target = dir.join("plan.mind");
        typ(&mut a, &format!("w {}", target.display()));
        k(&mut a, "enter");
        assert!(target.exists());
        assert!(!a.dirty);
        k(&mut a, ":");
        typ(&mut a, "exp mark");
        k(&mut a, "enter");
        assert!(dir.join("plan.md").exists(), "{:?}", a.message);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn move_to_reparents() {
        let mut a = built();
        // select "Recent files", move it under the root
        k(&mut a, "/");
        typ(&mut a, "recent");
        k(&mut a, "enter space m");
        typ(&mut a, "plan");
        k(&mut a, "enter");
        assert_eq!(a.doc.get(a.selected).parent, Some(a.doc.root));
    }

    #[test]
    fn autosave_and_external_change() {
        let dir = tmpdir();
        let p = dir.join("m.mind");
        let mut a = built();
        a.apply(Action::SaveAs(p.display().to_string()));
        // edit, then autosave after the idle delay
        k(&mut a, "g g S");
        typ(&mut a, "Changed");
        k(&mut a, "escape");
        assert!(a.dirty);
        a.tick(Instant::now() + Duration::from_secs(2));
        assert!(!a.dirty);
        assert!(std::fs::read_to_string(&p).unwrap().contains("Changed"));

        // external edit with no local changes reloads silently
        std::thread::sleep(Duration::from_millis(20));
        let mut other = Doc::load(&p).unwrap();
        let r = other.root;
        other.get_mut(r).text = "From elsewhere".into();
        other.save(&p).unwrap();
        a.tick(Instant::now());
        assert_eq!(a.doc.get(a.doc.root).text, "From elsewhere");

        // external edit while dirty raises the conflict; K keeps mine
        k(&mut a, "S");
        typ(&mut a, "Mine");
        k(&mut a, "escape");
        std::thread::sleep(Duration::from_millis(20));
        other.get_mut(r).text = "Theirs".into();
        other.save(&p).unwrap();
        a.tick(Instant::now());
        assert!(a.conflict);
        a.tick(Instant::now() + Duration::from_secs(5));
        assert!(std::fs::read_to_string(&p).unwrap().contains("Theirs"), "no autosave during conflict");
        k(&mut a, "K");
        assert!(!a.conflict);
        assert!(std::fs::read_to_string(&p).unwrap().contains("Mine"));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn corrupt_file_shows_banner_and_keeps_file() {
        let dir = tmpdir();
        let p = dir.join("bad.mind");
        std::fs::write(&p, "{ not json").unwrap();
        let mut a = App::new(None);
        a.open_initial(&p);
        assert!(a.banner.as_ref().unwrap().contains("Could not open"));
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "{ not json");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn quit_guard_for_unsaved_untitled() {
        let mut a = built();
        k(&mut a, ":");
        typ(&mut a, "q");
        k(&mut a, "enter");
        assert!(!a.quit);
        k(&mut a, ":");
        typ(&mut a, "q!");
        k(&mut a, "enter");
        assert!(a.quit);
    }

    #[test]
    fn insert_mode_leaves_plain_keys_to_the_input_method() {
        let mut a = App::new(None);
        assert_eq!(a.mode, Mode::Insert);
        assert!(!a.key("x"), "plain characters are not consumed");
        assert!(!a.key("alt-e"), "option-key characters are not consumed");
        assert!(a.key("backspace"));
        a.insert_text("é");
        assert_eq!(a.doc.get(a.doc.root).text, "é");
        k(&mut a, "escape");
        assert!(a.key("x"), "Normal mode consumes everything");
    }

    #[test]
    fn templates_set_type_and_branches() {
        let mut a = App::new(None);
        k(&mut a, "escape space n");
        assert_eq!(a.palette.as_ref().unwrap().kind, PaletteKind::NewMap);
        typ(&mut a, "fishb");
        k(&mut a, "enter");
        assert_eq!(a.doc.layout, LayoutKind::Fishbone);
        assert_eq!(a.doc.get(a.doc.root).children.len(), 6);
        assert_eq!(a.mode, Mode::Insert, "root ready for the problem statement");
        typ(&mut a, "Late deliveries");
        k(&mut a, "escape space l k");
        assert_eq!(a.doc.layout, LayoutKind::Board, "switch type in place");
    }

    #[test]
    fn template_keeps_a_new_file_path() {
        let dir = tmpdir();
        let p = dir.join("plan.mind");
        let mut a = App::new(None);
        a.open_initial(&p);
        k(&mut a, "escape space n");
        typ(&mut a, "board");
        k(&mut a, "enter");
        assert_eq!(a.path.as_deref(), Some(p.as_path()));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn links_via_palette() {
        let mut a = built();
        k(&mut a, "g g l space L");
        typ(&mut a, "recent");
        k(&mut a, "enter");
        assert_eq!(a.doc.links.len(), 1);
        k(&mut a, "space L");
        typ(&mut a, "recent");
        k(&mut a, "enter");
        assert!(a.doc.links.is_empty(), "same target again removes it");
        k(&mut a, "u");
        assert_eq!(a.doc.links.len(), 1, "undoable");
    }

    #[test]
    fn moving_centres_the_new_node_and_clicks_do_not() {
        let mut a = built();
        let cam = |a: &mut App| {
            a.relayout(&Stub);
            a.update_camera(1200.0, 800.0);
            a.camera
        };
        let centre = |a: &App, id: NodeId| a.layout.get(id).map(|p| (p.cx(), p.cy())).unwrap();
        cam(&mut a);
        // Arrow-key moves centre each node they land on.
        for key in ["g g", "l", "j", "h"] {
            k(&mut a, key);
            assert_eq!(cam(&mut a), centre(&a, a.selected), "after {key}");
        }
        // Search: jumping to a match centres it too.
        let target = a.doc.preorder().into_iter().find(|id| a.doc.get(*id).text == "Recent files").unwrap();
        k(&mut a, "/");
        typ(&mut a, "recent");
        k(&mut a, "enter");
        assert_eq!(a.selected, target);
        assert_eq!(cam(&mut a), centre(&a, target), "search result centred");
        // Typing in the same node does not re-centre on every key.
        k(&mut a, "A");
        let before = cam(&mut a);
        typ(&mut a, " x");
        assert_eq!(cam(&mut a), before, "editing keeps the view still");
        k(&mut a, "escape");
        // A click selects without moving the view; the next edit keeps it still.
        let root = a.doc.root;
        let before = cam(&mut a);
        a.click(Some(root), 1, false);
        assert_eq!(cam(&mut a), before);
        k(&mut a, "space a");
        assert_ne!(a.selected, root, "added a child");
        assert_eq!(cam(&mut a), centre(&a, a.selected), "the new node is a new place: centred");
    }

    #[test]
    fn claude_edits_are_reviewed_then_kept_or_undone() {
        let mut a = built();
        let ids = crate::ai::short_ids(&a.doc);
        let root = ids[&a.doc.root].clone();
        let before = a.doc.len();
        a.receive_ai(&format!("say Two ideas.\nadd {root} Ideas\nadd $ More"));
        assert_eq!(a.doc.len(), before + 2);
        assert_eq!(a.ai_reply.as_deref(), Some("Two ideas."));
        assert_eq!(a.ai_review.as_ref().map(|r| r.nodes.len()), Some(2));
        k(&mut a, "escape");
        assert_eq!(a.doc.len(), before, "Esc undoes the whole reply");
        assert!(a.ai_review.is_none());
        a.receive_ai(&format!("add {root} Kept"));
        k(&mut a, "enter");
        assert_eq!(a.doc.len(), before + 1, "Enter keeps");
        let kept = a.doc.preorder().into_iter().find(|id| a.doc.get(*id).text == "Kept").unwrap();
        assert!(a.doc.get(kept).ai, "marked as Claude's");
        // Renaming it by hand makes it yours.
        a.select(kept);
        k(&mut a, "S");
        typ(&mut a, "Mine");
        k(&mut a, "escape");
        assert!(!a.doc.get(kept).ai);
        // The reply panel closes with Esc.
        a.ai_reply = Some("hello".into());
        k(&mut a, "escape");
        assert!(a.ai_reply.is_none());
        // Space q opens the question box; a question with no Claude to reach reports an error.
        k(&mut a, "space q");
        assert_eq!(a.palette.as_ref().map(|p| p.kind), Some(PaletteKind::AskClaude));
        k(&mut a, "escape");
        crate::ai::set_settings(crate::ai::Settings { via: crate::ai::Via::Code, model: None, claude_path: Some("/nonexistent/claude".into()) });
        a.apply(Action::AskClaude("anything".into()));
        assert!(matches!(a.message, Some((_, Tone::Error, _))));
        crate::ai::set_settings(crate::ai::Settings::default());
    }

    #[test]
    fn version_command() {
        let mut a = built();
        k(&mut a, ":");
        typ(&mut a, "version");
        k(&mut a, "enter");
        match &a.message {
            Some((m, Tone::Info, _)) => assert_eq!(m, &format!("mind {}", env!("CARGO_PKG_VERSION"))),
            other => panic!("{other:?}"),
        }
        assert_eq!(keys::parse_ex("ver"), Some(Action::Version));
    }

    #[test]
    fn tab_completes_like_vim() {
        let mut a = built();
        let input = |a: &App| a.palette.as_ref().unwrap().input.text.clone();
        // Ex command arguments: cycle forward, back, and round to what was typed.
        k(&mut a, ":");
        typ(&mut a, "theme gr");
        k(&mut a, "tab");
        assert_eq!(input(&a), "theme gruvbox-light");
        k(&mut a, "tab");
        assert_eq!(input(&a), "theme gruvbox-dark");
        k(&mut a, "tab");
        assert_eq!(input(&a), "theme gr", "past the end: back to what was typed");
        k(&mut a, "shift-tab");
        assert_eq!(input(&a), "theme gruvbox-dark");
        // Typing keeps the choice and ends the cycle.
        typ(&mut a, "x");
        assert_eq!(input(&a), "theme gruvbox-darkx");
        assert!(a.palette.as_ref().unwrap().wild.is_none());
        k(&mut a, "escape");
        // A single match completes and the cycle ends.
        k(&mut a, ":");
        typ(&mut a, "style sk");
        k(&mut a, "tab");
        assert_eq!(input(&a), "style sketch");
        assert!(a.palette.as_ref().unwrap().wild.is_none());
        k(&mut a, "escape");
        // File names: folders first with a slash; a lone folder opens on the next Tab.
        let dir = tmpdir();
        std::fs::create_dir_all(dir.join("maps")).unwrap();
        for f in ["a.mind", "ab.mind", "notes.txt", "maps/inner.mind"] {
            std::fs::write(dir.join(f), "{}").unwrap();
        }
        let d = dir.to_string_lossy().to_string();
        k(&mut a, ":");
        typ(&mut a, &format!("e {d}/a"));
        k(&mut a, "tab");
        assert_eq!(input(&a), format!("e {d}/a.mind"));
        k(&mut a, "tab");
        assert_eq!(input(&a), format!("e {d}/ab.mind"));
        k(&mut a, "escape");
        k(&mut a, ":");
        typ(&mut a, &format!("e {d}/m"));
        k(&mut a, "tab");
        assert_eq!(input(&a), format!("e {d}/maps/"));
        k(&mut a, "tab");
        assert_eq!(input(&a), format!("e {d}/maps/inner.mind"), "next Tab looks inside");
        k(&mut a, "escape");
        assert_eq!(path_completions(&format!("{d}/")).len(), 3, "txt files are left out: {:?}", path_completions(&format!("{d}/")));
        // Find: Tab fills the node's name and Enter goes there.
        k(&mut a, "/");
        typ(&mut a, "auto");
        k(&mut a, "tab");
        assert_eq!(input(&a), "Autosave");
        k(&mut a, "enter");
        assert_eq!(a.doc.get(a.selected).text, "Autosave");
        // Command names still complete from the list.
        k(&mut a, ":");
        typ(&mut a, "export p");
        k(&mut a, "tab");
        assert!(input(&a).starts_with("export p"), "{}", input(&a));
        k(&mut a, "escape");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn zoom_keys_zoom_on_the_selection() {
        let mut a = built();
        k(&mut a, "g g j l");
        a.update_camera(1200.0, 800.0);
        let sel = a.selected;
        let c = a.layout.get(sel).map(|p| (p.cx(), p.cy())).unwrap();
        a.camera = (0.0, 0.0);
        k(&mut a, "+");
        assert!(a.zoom > 1.0);
        assert_eq!(a.camera, c, "zoomed in on the node");
        k(&mut a, "- - -");
        assert!(a.zoom < 1.0);
        assert_eq!(a.camera, c);
        k(&mut a, "cmd-=");
        k(&mut a, "0");
        assert_eq!(a.zoom, 1.0);
        for _ in 0..30 {
            k(&mut a, "+");
        }
        assert_eq!(a.zoom, 4.0, "capped");
    }

    #[test]
    fn mouse_click_double_click_and_badge() {
        let mut a = built();
        let storage = a.doc.get(a.doc.root).children[0];
        a.click(Some(storage), 1, false);
        assert_eq!(a.selected, storage);
        a.click(Some(storage), 1, true);
        assert!(a.doc.get(storage).folded);
        a.follow = false;
        a.click(Some(storage), 2, false);
        assert_eq!(a.mode, Mode::Insert);
        assert!(!a.follow, "mouse selection never scrolls the view");
        // clicking elsewhere commits the edit
        a.insert_text("!");
        a.click(None, 1, false);
        assert_eq!(a.mode, Mode::Normal);
        assert_eq!(a.doc.get(storage).text, "Storage!");
    }

    #[test]
    fn drag_and_drop() {
        let mut a = built();
        let storage = a.doc.get(a.doc.root).children[0];
        let kids = a.doc.get(storage).children.clone(); // Autosave, Recent files
        a.drop_node(kids[1], kids[0], DropPos::Before);
        assert_eq!(a.doc.get(storage).children, vec![kids[1], kids[0]]);
        a.drop_node(kids[1], kids[0], DropPos::After);
        assert_eq!(a.doc.get(storage).children, vec![kids[0], kids[1]]);
        a.drop_node(kids[1], kids[0], DropPos::Child);
        assert_eq!(a.doc.get(kids[1]).parent, Some(kids[0]));
        a.drop_node(storage, kids[1], DropPos::Child);
        assert!(matches!(a.message, Some((_, Tone::Error, _))), "no dropping into own branch");
        k(&mut a, "u");
        assert_eq!(a.doc.get(kids[1]).parent, Some(storage));
    }

    #[test]
    fn alt_keys_follow_the_diagram_axis() {
        let mut a = built();
        a.doc.layout = LayoutKind::OrgChart;
        a.relayout(&Stub);
        let storage = a.doc.get(a.doc.root).children[0];
        let kids = a.doc.get(storage).children.clone();
        a.select(kids[0]);
        a.relayout(&Stub);
        // kids of Storage are stacked leaves (vertical) in an org chart
        k(&mut a, "alt-j");
        assert_eq!(a.doc.get(storage).children, vec![kids[1], kids[0]]);
        // top-level boxes sit side by side: alt-l reorders them
        let other = a.doc.add_child(a.doc.root, "Other");
        a.relayout(&Stub);
        a.select(storage);
        k(&mut a, "alt-l");
        assert_eq!(a.doc.get(a.doc.root).children, vec![other, storage]);
    }

    #[test]
    fn visual_export_requests_and_print() {
        let mut a = built();
        k(&mut a, "space e p");
        assert!(a.visual_job.is_none(), "needs a file first");
        a.path = Some(PathBuf::from("/tmp/x.mind"));
        k(&mut a, "space e p");
        assert_eq!(a.visual_job, Some(VisualJob { format: ExportFormat::Png, print: false }));
        assert_eq!(a.export_path(ExportFormat::Png), Some(PathBuf::from("/tmp/x.png")));
        a.visual_job = None;
        k(&mut a, "space P");
        assert_eq!(a.visual_job, Some(VisualJob { format: ExportFormat::Pdf, print: true }));
    }

    #[test]
    fn windows_and_quit_all() {
        let mut a = built();
        k(&mut a, ":");
        typ(&mut a, "win ~/maps/other.mind");
        k(&mut a, "enter");
        assert!(a.new_window.as_ref().unwrap().as_ref().unwrap().ends_with("maps/other.mind"));
        k(&mut a, "cmd-q");
        assert!(a.quit_app);
    }

    #[test]
    fn unsaved_untitled_work_is_recovered_on_quit() {
        let dir = tmpdir();
        let mut a = App::new(Some(dir.clone()));
        typ(&mut a, "Keep me");
        k(&mut a, "tab");
        typ(&mut a, "child");
        let p = a.save_for_quit().expect("recovered");
        assert!(p.starts_with(dir.join("recovered")));
        assert_eq!(Doc::load(&p).unwrap().get(NodeId(0)).text, "Keep me");
        assert_eq!(a.recent.first(), Some(&p));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn folding_is_undoable() {
        let mut a = built();
        k(&mut a, "g g l z a");
        let storage = a.selected;
        assert!(a.doc.get(storage).folded);
        k(&mut a, "u");
        assert!(!a.doc.get(storage).folded);
        k(&mut a, "ctrl-r");
        assert!(a.doc.get(storage).folded);
        k(&mut a, "z R u");
        assert!(a.doc.get(storage).folded, "unfold-all undoes as one step");
        // folding a leaf records nothing
        let depth = a.undo.len();
        k(&mut a, "z R l z c");
        assert_eq!(a.undo.len(), depth + 1, "only zR counted");
    }

    #[test]
    fn tree_table_cells_edit_like_a_spreadsheet() {
        let mut a = built();
        k(&mut a, "space l T");
        assert_eq!(a.doc.columns, vec!["Status", "Owner", "Due"]);
        k(&mut a, "g g j");
        let storage = a.selected;
        k(&mut a, "l i");
        assert_eq!(a.editing_field().map(|(f, _)| f.name.clone()), Some("Status".into()));
        typ(&mut a, "Doing");
        k(&mut a, "tab");
        assert_eq!(a.col, 2, "Tab moves right");
        assert_eq!(a.doc.get(storage).fields["Status"], "Doing");
        k(&mut a, "i");
        typ(&mut a, "Sam");
        k(&mut a, "enter");
        let next = a.selected;
        assert_ne!(next, storage, "Enter moves down a row");
        assert_eq!(a.doc.get(storage).fields["Owner"], "Sam");
        k(&mut a, "u");
        assert!(!a.doc.get(storage).fields.contains_key("Owner"));
        // h at the title column goes to the parent
        k(&mut a, "h h h");
        assert_eq!(a.col, 0);
    }

    #[test]
    fn fields_palette_and_columns() {
        let mut a = built();
        k(&mut a, "g g l space v");
        assert_eq!(a.palette.as_ref().unwrap().kind, PaletteKind::Fields);
        typ(&mut a, "Due");
        k(&mut a, "enter");
        assert_eq!(a.doc.columns, vec!["Due"]);
        typ(&mut a, "Dec 1");
        k(&mut a, "escape");
        assert_eq!(a.doc.get(a.selected).fields["Due"], "Dec 1");
        k(&mut a, ":");
        typ(&mut a, "delcolumn due");
        k(&mut a, "enter");
        assert!(a.doc.columns.is_empty());
        assert_eq!(a.doc.get(a.selected).fields["Due"], "Dec 1", "values are kept");
    }

    #[test]
    fn new_templates() {
        for (name, kind, kids) in [("bracket", LayoutKind::Bracket, 2), ("project", LayoutKind::TreeTable, 3), ("document", LayoutKind::Document, 3), ("radial", LayoutKind::Radial, 0)] {
            let mut a = App::new(None);
            k(&mut a, "escape space n");
            typ(&mut a, name);
            k(&mut a, "enter");
            assert_eq!(a.doc.layout, kind, "{name}");
            assert_eq!(a.doc.get(a.doc.root).children.len(), kids, "{name}");
        }
        let mut a = App::new(None);
        k(&mut a, "escape space n");
        typ(&mut a, "bracket");
        k(&mut a, "enter");
        assert_eq!(a.doc.len(), 1 + 2 + 4 + 8);
    }

    #[test]
    fn click_places_the_caret() {
        let mut a = built();
        k(&mut a, "g g i");
        a.set_cursor(2);
        a.insert_text("X");
        assert_eq!(a.doc.get(a.doc.root).text, "PlXan");
        a.set_cursor(999);
        a.insert_text("!");
        assert_eq!(a.doc.get(a.doc.root).text, "PlXan!");
    }

    #[test]
    fn examples_open_as_copies() {
        let src = tmpdir();
        let copies = tmpdir().join("copies");
        let mut d = Doc::new("Example board");
        d.layout = LayoutKind::Board;
        d.save(&src.join("board.mind")).unwrap();
        std::fs::write(src.join("notes.txt"), "not a map").unwrap();
        let mut a = App::new(None);
        a.examples = Some(src.clone());
        a.example_copies = copies.clone();
        k(&mut a, "escape space x");
        let pal = a.palette.as_ref().unwrap();
        assert_eq!(pal.rows.len(), 1, "only .mind files are listed");
        assert!(matches!(&pal.rows[0], Row::Example(_, _, t, "Board") if t == "Example board"));
        k(&mut a, "enter");
        assert_eq!(a.path.as_deref(), Some(copies.join("board.mind").as_path()));
        // edit and save the copy; reopening keeps the edit and the original is untouched
        k(&mut a, "g g S");
        typ(&mut a, "Mine");
        k(&mut a, "escape");
        a.save();
        a.apply(Action::NewMap { force: true });
        k(&mut a, "escape");
        a.open_example(&src.join("board.mind"));
        assert_eq!(a.doc.get(a.doc.root).text, "Mine");
        assert_eq!(Doc::load(&src.join("board.mind")).unwrap().get(NodeId(0)).text, "Example board");
        std::fs::remove_dir_all(src).ok();
    }

    #[test]
    fn node_style_by_keys_and_command_persists() {
        use crate::theme::{self, NodeStyle};
        let dir = tmpdir();
        theme::set_node_style(NodeStyle::Classic);
        let mut a = App::new(Some(dir.clone()));
        k(&mut a, "escape space S h");
        assert_eq!(theme::node_style(), NodeStyle::Sketch);
        assert!(a.theme_changed, "every window redraws");
        k(&mut a, ":");
        typ(&mut a, "style bubbles");
        k(&mut a, "enter");
        assert_eq!(theme::node_style(), NodeStyle::Bubbles);
        let saved = std::fs::read_to_string(dir.join("settings.json")).unwrap();
        assert!(saved.contains("\"node_style\": \"bubbles\""), "{saved}");
        theme::set_node_style(NodeStyle::Classic);
        load_settings(Some(&dir));
        assert_eq!(theme::node_style(), NodeStyle::Bubbles);
        k(&mut a, ":");
        typ(&mut a, "style nope");
        k(&mut a, "enter");
        assert!(matches!(a.message, Some((_, Tone::Error, _))));
        theme::set_node_style(NodeStyle::Classic);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn theme_palette_previews_and_persists() {
        use crate::theme::{self, AUTO};
        let _g = theme::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tmpdir();
        theme::set_choice(AUTO);
        let mut a = App::new(Some(dir.clone()));
        k(&mut a, "escape space T");
        assert_eq!(a.palette.as_ref().unwrap().kind, PaletteKind::Themes);
        k(&mut a, "down");
        assert_ne!(theme::choice(), AUTO, "moving previews");
        k(&mut a, "escape");
        assert_eq!(theme::choice(), AUTO, "Esc restores");
        k(&mut a, ":");
        typ(&mut a, "colo dracula");
        k(&mut a, "enter");
        assert_eq!(theme::choice_slug(), "dracula");
        let saved = std::fs::read_to_string(dir.join("settings.json")).unwrap();
        assert!(saved.contains("\"theme\": \"dracula\""));
        theme::set_choice(AUTO);
        load_settings(Some(&dir));
        assert_eq!(theme::choice_slug(), "dracula");
        k(&mut a, ":");
        typ(&mut a, "theme nope");
        k(&mut a, "enter");
        assert!(matches!(a.message, Some((_, Tone::Error, _))));
        theme::set_choice(AUTO);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn outline_navigation() {
        let mut a = built();
        k(&mut a, "space o g g j");
        assert_eq!(a.doc.get(a.selected).text, "Storage");
        k(&mut a, "j j");
        assert_eq!(a.doc.get(a.selected).text, "Recent files");
        k(&mut a, "h h");
        assert!(a.doc.get(a.selected).folded, "h on an open parent folds it");
    }
}
