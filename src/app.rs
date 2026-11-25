//! Application state and behaviour, independent of the UI toolkit. The GPUI
//! view feeds it key tokens and timer ticks and renders what it holds.

use crate::doc::{self, Doc, NodeId, Subtree};
use crate::keys::{self, Action, EditOutcome, ExportFormat, PaletteKind, Resolve, Resolver, TextEdit};
use crate::layout::{self, Dir, Layout, Measure, Side};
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

#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Ex(Action, String),
    Command(usize, Vec<usize>),
    Node(NodeHit),
    Path(PathBuf, Vec<usize>),
}

pub struct Palette {
    pub kind: PaletteKind,
    pub input: TextEdit,
    pub rows: Vec<Row>,
    pub sel: usize,
    origin: NodeId,
    folds: Vec<(NodeId, bool)>,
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

pub struct App {
    pub doc: Doc,
    pub path: Option<PathBuf>,
    pub selected: NodeId,
    pub mode: Mode,
    pub resolver: Resolver,
    pub edit: Option<(EditTarget, TextEdit)>,
    edit_is_new: bool,
    edit_original: String,
    undo: Vec<(Doc, NodeId)>,
    redo: Vec<(Doc, NodeId)>,
    clipboard: Option<Subtree>,
    pub palette: Option<Palette>,
    pub help: bool,
    pub outline: bool,
    pub zoom: f32,
    /// Map coordinate shown at the viewport center.
    pub camera: (f32, f32),
    pub follow: bool,
    pub fit_pending: bool,
    pub layout: Layout,
    pub dirty: bool,
    last_edit: Instant,
    saved_json: String,
    disk_mtime: Option<SystemTime>,
    pub conflict: bool,
    pub banner: Option<String>,
    pub message: Option<(String, Tone, Instant)>,
    pub search: Option<Search>,
    pub recent: Vec<PathBuf>,
    pub quit: bool,
    config_dir: Option<PathBuf>,
}

const AUTOSAVE_AFTER: Duration = Duration::from_millis(1200);
const MESSAGE_FOR: Duration = Duration::from_secs(4);
const UNDO_LIMIT: usize = 300;

pub fn expand_path(s: &str) -> PathBuf {
    let s = s.trim();
    if let Some(rest) = s.strip_prefix("~/") {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(rest);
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
    if let Some(home) = std::env::var_os("HOME") {
        if let Ok(rest) = p.strip_prefix(PathBuf::from(home)) {
            return format!("~/{}", rest.display());
        }
    }
    p.display().to_string()
}

pub fn default_config_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("MIND_CONFIG_DIR") {
        return Some(PathBuf::from(d));
    }
    let home = PathBuf::from(std::env::var_os("HOME")?);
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
            edit_is_new: false,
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
            fit_pending: false,
            layout: Layout::default(),
            dirty: false,
            last_edit: Instant::now(),
            saved_json: String::new(),
            disk_mtime: None,
            conflict: false,
            banner: None,
            message: None,
            search: None,
            recent: vec![],
            quit: false,
            config_dir,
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

    /// Handle one normalized key token. `typed` is the text it produces.
    pub fn key(&mut self, key: &str, typed: Option<&str>) {
        if self.help {
            self.help = false;
            return;
        }
        match self.mode {
            Mode::Insert => self.key_insert(key, typed),
            Mode::Palette => self.key_palette(key, typed),
            Mode::Normal => self.key_normal(key),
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

    fn key_insert(&mut self, key: &str, typed: Option<&str>) {
        let Some((target, ed)) = self.edit.as_mut() else {
            self.mode = Mode::Normal;
            return;
        };
        let target = *target;
        let outcome = ed.key(key, typed);
        let text = ed.text.clone();
        match outcome {
            EditOutcome::Changed => {
                match target {
                    EditTarget::Title(id) => self.doc.get_mut(id).text = text,
                    EditTarget::Note(id) => self.doc.get_mut(id).note = text,
                }
                self.follow = true;
            }
            EditOutcome::Moved | EditOutcome::Ignored => {}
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

    /// The edit session was preceded by a checkpoint; drop it if nothing changed.
    fn commit_edit(&mut self) {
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
        self.edit = None;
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

    pub fn select(&mut self, id: NodeId) {
        self.selected = id;
        self.follow = true;
    }

    fn side_of(&self, id: NodeId) -> Side {
        self.layout.get(id).map(|p| p.side).unwrap_or(Side::Right)
    }

    pub fn apply(&mut self, a: Action) {
        let sel = self.selected;
        match a {
            Action::Move(dir) => {
                if self.outline {
                    match dir {
                        Dir::Down => self.visible_order_move(1),
                        Dir::Up => self.visible_order_move(-1),
                        Dir::Left => {
                            let n = self.doc.get(sel);
                            if !n.children.is_empty() && !n.folded {
                                self.doc.get_mut(sel).folded = true;
                                self.touched();
                            } else if let Some(p) = n.parent {
                                self.select(p);
                            }
                        }
                        Dir::Right => {
                            let n = self.doc.get(sel);
                            if n.folded {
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
                let side = if self.outline { Side::Right } else { self.side_of(sel) };
                self.checkpoint();
                let moved = match (dir, side) {
                    (Dir::Up, _) => self.doc.shift(sel, -1),
                    (Dir::Down, _) => self.doc.shift(sel, 1),
                    (Dir::Right, Side::Left) | (Dir::Left, Side::Right) | (Dir::Left, Side::Root) => {
                        if self.doc.get(sel).parent == Some(self.doc.root) {
                            false
                        } else {
                            self.doc.outdent(sel)
                        }
                    }
                    (Dir::Right, _) | (Dir::Left, Side::Left) => self.doc.indent(sel),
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
            Action::EditEnd | Action::EditStart | Action::EditReplace => {
                self.checkpoint();
                self.begin_edit(EditTarget::Title(sel), a != Action::EditStart, a == Action::EditReplace);
            }
            Action::EditNote => {
                self.checkpoint();
                self.begin_edit(EditTarget::Note(sel), true, false);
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
                self.doc.get_mut(sel).folded = to;
                self.touched();
            }
            Action::FoldAll => {
                self.doc.set_fold_all(true);
                // Keep the selection visible: climb to the first visible ancestor.
                let path = self.doc.path(sel);
                let first_folded = path.iter().position(|n| self.doc.get(*n).folded).map(|i| path[i]).unwrap_or(sel);
                self.select(first_folded);
                self.touched();
            }
            Action::UnfoldAll => {
                self.doc.set_fold_all(false);
                self.touched();
            }
            Action::FoldOthers => {
                self.doc.fold_others(sel);
                self.touched();
            }
            Action::Center => {
                if let Some(p) = self.layout.get(sel) {
                    self.camera = (p.cx(), p.cy());
                }
            }
            Action::ZoomIn => self.zoom = (self.zoom * 1.2).min(3.0),
            Action::ZoomOut => self.zoom = (self.zoom / 1.2).max(0.25),
            Action::ZoomReset => {
                self.zoom = 1.0;
                self.follow = true;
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
            Action::Export(f) => self.export(f),
            Action::NewMap { force } => {
                if !force && !self.can_leave() {
                    return;
                }
                self.cancel_edit();
                self.doc = Doc::new("");
                self.path = None;
                self.undo.clear();
                self.redo.clear();
                self.dirty = false;
                self.conflict = false;
                self.disk_mtime = None;
                self.saved_json.clear();
                self.selected = self.doc.root;
                self.camera = (0.0, 0.0);
                self.begin_edit(EditTarget::Title(self.doc.root), true, false);
            }
            Action::ToggleOutline => {
                self.outline = !self.outline;
                self.follow = true;
            }
            Action::SetLayout(k) => {
                self.doc.layout = k;
                self.touched();
                self.fit_pending = true;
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
        let (ext, body) = match f {
            ExportFormat::Markdown => ("md", doc::to_markdown(&self.doc)),
            ExportFormat::Opml => ("opml", doc::to_opml(&self.doc)),
        };
        let out = p.with_extension(ext);
        match doc::write_atomic(&out, body.as_bytes()) {
            Ok(()) => self.info(format!("Exported to {}", display_path(&out))),
            Err(e) => self.error(format!("Export failed: {e:#}")),
        }
    }

    /// Periodic work: autosave, external change detection, message expiry.
    pub fn tick(&mut self, now: Instant) {
        if let Some((_, _, at)) = &self.message {
            if now.duration_since(*at) > MESSAGE_FOR {
                self.message = None;
            }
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
        self.palette = Some(Palette { kind, input: TextEdit::new(&prefill, true, false), rows: vec![], sel: 0, origin: self.selected, folds });
        self.mode = Mode::Palette;
        self.resolver.reset();
        self.refresh_palette();
    }

    fn refresh_palette(&mut self) {
        let Some(pal) = self.palette.as_mut() else { return };
        let q = pal.input.text.clone();
        let mut rows = vec![];
        match pal.kind {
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

    fn key_palette(&mut self, key: &str, typed: Option<&str>) {
        let Some(pal) = self.palette.as_mut() else {
            self.mode = Mode::Normal;
            return;
        };
        let n = pal.rows.len();
        match key {
            "escape" => return self.close_palette(true),
            "down" | "ctrl-n" | "ctrl-j" => {
                if n > 0 {
                    pal.sel = (pal.sel + 1) % n;
                }
                return self.preview_palette();
            }
            "up" | "ctrl-p" | "ctrl-k" => {
                if n > 0 {
                    pal.sel = (pal.sel + n - 1) % n;
                }
                return self.preview_palette();
            }
            "tab" => {
                if let Some(Row::Command(i, _)) = pal.rows.get(pal.sel) {
                    let name = keys::COMMANDS[*i].name;
                    pal.input = TextEdit::new(name, true, false);
                    self.refresh_palette();
                }
                return;
            }
            "enter" => return self.run_palette_row(),
            _ => {}
        }
        if pal.kind == PaletteKind::Command && key == "backspace" && pal.input.text.is_empty() {
            return self.close_palette(true);
        }
        match pal.input.key(key, typed) {
            EditOutcome::Changed => self.refresh_palette(),
            _ => {}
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
    pub fn editing_note(&self) -> Option<(NodeId, &TextEdit)> {
        match &self.edit {
            Some((EditTarget::Note(id), ed)) => Some((*id, ed)),
            _ => None,
        }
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
        for ch in s.chars() {
            let t = ch.to_string();
            let key = if ch == ' ' { "space".to_string() } else { t.clone() };
            app.key(&key, Some(&t));
            app.relayout(&Stub);
        }
    }
    fn k(app: &mut App, keys: &str) {
        for key in keys.split(' ') {
            app.key(key, None);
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
