//! Document model and the `.mind` JSON file format.
//!
//! On disk a map is one pretty-printed JSON file holding a nested tree:
//!
//! ```json
//! {
//!   "format": "mindproject/1",
//!   "layout": "balanced",
//!   "root": {
//!     "id": "3f9a1c2e",
//!     "text": "Mindmap app — v0.1",
//!     "children": [
//!       { "id": "8b1d…", "text": "Editing", "folded": true, "children": [] }
//!     ]
//!   }
//! }
//! ```
//!
//! Empty fields (`note`, `folded: false`, `color`, `children: []`) are omitted
//! so files stay small and diff cleanly. In memory the tree is a flat arena
//! with parent links, which keeps editing operations simple.

use anyhow::{bail, Context as _, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Component, Path, PathBuf};

pub const FORMAT: &str = "mindproject/1";

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(pub u32);

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    /// Stable id written to disk.
    pub uid: String,
    pub text: String,
    pub note: String,
    pub folded: bool,
    /// Index into the branch palette; `None` inherits from the parent.
    pub color: Option<u8>,
    /// Named values (status, owner, due…), shown as tree-table columns and on board cards.
    pub fields: BTreeMap<String, String>,
    /// Written by Claude and not yet edited by hand (shown with a small mark).
    pub ai: bool,
    /// Links out of this map: to nodes in other maps, files and URLs.
    pub refs: Vec<Ref>,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
}

/// What kind of diagram a map is drawn as. The tree is the same; only the
/// layout and node styling change, so a map can switch kinds at any time.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum LayoutKind {
    /// Mind map: branches on both sides of the root.
    #[default]
    Balanced,
    /// Logic chart: everything flows to the right.
    RightTree,
    /// Org chart: top-down tree with boxed nodes.
    OrgChart,
    /// Timeline: top-level nodes are events along an axis.
    Timeline,
    /// Fishbone (Ishikawa): the root is the effect, top-level nodes are cause categories.
    Fishbone,
    /// Board: top-level nodes are columns, their children are cards.
    Board,
    /// Matrix: top-level nodes are cells in a grid (SWOT, 2x2).
    Matrix,
    /// Outline document: headings, bullets and notes as paragraphs.
    Document,
    /// Tree table: the outline with a column per field.
    TreeTable,
    /// Bracket: a mirrored tree with aligned rounds (tournaments, playoffs).
    Bracket,
    /// Radial tree: levels on rings around the root.
    Radial,
    /// Sentence diagram (Reed–Kellogg): the root is the sentence, its
    /// children sit on the baseline and each word's children hang below it.
    Sentence,
    /// Graph: a force-directed network of dots, like Obsidian's graph view.
    Graph,
}

impl LayoutKind {
    #[cfg_attr(not(test), allow(dead_code))]
    pub const ALL: [LayoutKind; 13] = [
        LayoutKind::Balanced,
        LayoutKind::RightTree,
        LayoutKind::OrgChart,
        LayoutKind::Timeline,
        LayoutKind::Fishbone,
        LayoutKind::Board,
        LayoutKind::Matrix,
        LayoutKind::Document,
        LayoutKind::TreeTable,
        LayoutKind::Bracket,
        LayoutKind::Radial,
        LayoutKind::Sentence,
        LayoutKind::Graph,
    ];
    pub fn name(self) -> &'static str {
        match self {
            LayoutKind::Balanced => "Mind map",
            LayoutKind::RightTree => "Logic chart",
            LayoutKind::OrgChart => "Org chart",
            LayoutKind::Timeline => "Timeline",
            LayoutKind::Fishbone => "Fishbone",
            LayoutKind::Board => "Board",
            LayoutKind::Matrix => "Matrix",
            LayoutKind::Document => "Document",
            LayoutKind::TreeTable => "Tree table",
            LayoutKind::Bracket => "Bracket",
            LayoutKind::Radial => "Radial",
            LayoutKind::Sentence => "Sentence diagram",
            LayoutKind::Graph => "Graph",
        }
    }
}

/// Grammatical role of a word in a sentence diagram. Stored in the node's
/// `role` field so it saves, copies and searches like any other field; a
/// node without one gets a role from where it sits (see `Doc::role_of`).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Role {
    Subject,
    Verb,
    Object,
    Indirect,
    Complement,
    Modifier,
    Preposition,
    Conjunction,
}

pub const ROLE_FIELD: &str = "role";

impl Role {
    pub const ALL: [Role; 8] =
        [Role::Subject, Role::Verb, Role::Object, Role::Indirect, Role::Complement, Role::Modifier, Role::Preposition, Role::Conjunction];
    /// The value written to the file.
    pub fn key(self) -> &'static str {
        match self {
            Role::Subject => "subject",
            Role::Verb => "verb",
            Role::Object => "direct object",
            Role::Indirect => "indirect object",
            Role::Complement => "subject complement",
            Role::Modifier => "modifier",
            Role::Preposition => "preposition",
            Role::Conjunction => "conjunction",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Role::Subject => "Subject",
            Role::Verb => "Verb",
            Role::Object => "Direct object",
            Role::Indirect => "Indirect object",
            Role::Complement => "Subject complement",
            Role::Modifier => "Modifier",
            Role::Preposition => "Preposition",
            Role::Conjunction => "Conjunction",
        }
    }
    /// Accepts the stored value plus common names and abbreviations.
    pub fn parse(s: &str) -> Option<Role> {
        let s = s.trim().to_ascii_lowercase().replace(['-', '_'], " ");
        Some(match s.as_str() {
            "subject" | "s" | "subj" => Role::Subject,
            "verb" | "v" | "predicate" => Role::Verb,
            "direct object" | "object" | "do" | "o" | "obj" => Role::Object,
            "indirect object" | "indirect" | "io" | "i" => Role::Indirect,
            "subject complement" | "complement" | "predicate nominative" | "predicate adjective" | "sc" | "c" => Role::Complement,
            "modifier" | "adjective" | "adverb" | "article" | "m" | "adj" | "adv" => Role::Modifier,
            "preposition" | "prep" | "p" => Role::Preposition,
            "conjunction" | "compound" | "conj" | "j" => Role::Conjunction,
            _ => return None,
        })
    }
}

/// A link from a node to something outside its map. `to` is one of
/// `other.mind#node-id` (a node in another map), `other.mind` (a whole map),
/// a path to any other file, or a URL. Paths are relative to the map's
/// folder (absolute for maps never saved), so a folder of maps can move.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ref {
    pub to: String,
    /// What it pointed at when linked (node text or file name), for showing
    /// without opening the target.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RefTarget {
    Url(String),
    /// A map, and a node in it (`None`: the map itself).
    Map(PathBuf, Option<String>),
    File(PathBuf),
}

pub fn is_url(s: &str) -> bool {
    let s = s.trim();
    s.starts_with("mailto:") || s.split_once("://").is_some_and(|(scheme, rest)| !scheme.is_empty() && scheme.chars().all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '-' || c == '.') && !rest.is_empty())
}

impl Ref {
    /// What `to` points at, with paths resolved against the map at `map`.
    pub fn target(&self, map: Option<&Path>) -> RefTarget {
        if is_url(&self.to) {
            return RefTarget::Url(self.to.trim().to_string());
        }
        let (path, frag) = match self.to.rsplit_once('#') {
            Some((p, f)) if p.ends_with(".mind") => (p, Some(f.to_string()).filter(|f| !f.is_empty())),
            _ => (self.to.as_str(), None),
        };
        let p = resolve_ref_path(map, path);
        if path.ends_with(".mind") {
            RefTarget::Map(p, frag)
        } else {
            RefTarget::File(p)
        }
    }
}

/// The user's home folder: `HOME`, or `USERPROFILE` on Windows.
pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).filter(|h| !h.is_empty()).map(PathBuf::from)
}

/// A path as written in a ref, resolved: `~/` is home, relative paths are
/// relative to the folder of the map at `map`.
pub fn resolve_ref_path(map: Option<&Path>, p: &str) -> PathBuf {
    let p = p.trim();
    if let Some(rest) = p.strip_prefix("~/").or_else(|| p.strip_prefix("~\\")) {
        if let Some(home) = home_dir() {
            return home.join(rest);
        }
    }
    let pb = PathBuf::from(p);
    if pb.is_absolute() {
        return pb;
    }
    match map.and_then(|m| m.parent()) {
        Some(dir) => normalize(&dir.join(pb)),
        None => pb,
    }
}

/// `..` and `.` folded away without touching the file system.
fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            c => out.push(c),
        }
    }
    out
}

/// How a ref stores `target`: relative to the folder of the map at `map`
/// (with `/`, `..` as needed), or absolute when the map was never saved.
pub fn ref_path(map: Option<&Path>, target: &Path) -> String {
    let target = normalize(target);
    let Some(dir) = map.and_then(|m| m.parent()).filter(|d| d.is_absolute() && target.is_absolute()) else {
        return target.to_string_lossy().replace('\\', "/");
    };
    let dir = normalize(dir);
    let a: Vec<Component> = dir.components().collect();
    let b: Vec<Component> = target.components().collect();
    let common = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    // The root is `/` here, but `C:` and `\` on Windows: count it, don't assume it.
    let roots = a.iter().take_while(|c| matches!(c, Component::Prefix(_) | Component::RootDir)).count();
    // Only the root in common: an absolute path reads better than ../../..
    if common <= roots {
        return target.to_string_lossy().replace('\\', "/");
    }
    let mut parts: Vec<String> = vec!["..".into(); a.len() - common];
    parts.extend(b[common..].iter().map(|c| c.as_os_str().to_string_lossy().to_string()));
    parts.join("/")
}

/// Folders not worth looking in for maps and files to link to.
const SKIP_DIRS: &[&str] = &["target", "node_modules", "Library", "Applications"];

/// Maps and other files under `dir` (a few levels down).
fn walk_targets(dir: &Path, depth: usize, budget: &mut usize, maps: &mut Vec<PathBuf>, files: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    let mut subdirs = vec![];
    for e in entries {
        if *budget == 0 {
            return;
        }
        *budget -= 1;
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let p = e.path();
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            if depth < 3 && !SKIP_DIRS.contains(&name.as_str()) && !name.ends_with(".app") {
                subdirs.push(p);
            }
        } else if p.extension().is_some_and(|x| x == "mind") {
            maps.push(p);
        } else {
            files.push(p);
        }
    }
    for d in subdirs {
        walk_targets(&d, depth + 1, budget, maps, files);
    }
}

/// The maps and other files near the map at `map`: its folder and
/// subfolders, three levels down, at most a few thousand entries.
pub fn nearby(map: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let (mut maps, mut files) = (vec![], vec![]);
    if let Some(dir) = map.parent() {
        let mut budget = 4000;
        walk_targets(dir, 0, &mut budget, &mut maps, &mut files);
    }
    (maps, files)
}

/// A node somewhere that links to the map at `target` (or to one of its
/// nodes): the source map, the source node, and the target node id
/// (`None`: the whole map).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Backlink {
    pub map: PathBuf,
    pub uid: String,
    pub text: String,
    pub to: Option<String>,
}

/// The refs in `doc` (the map at `doc_path`) that point into `target`.
pub fn backlinks_in(doc: &Doc, doc_path: &Path, target: &Path) -> Vec<Backlink> {
    let target = normalize(target);
    let mut out = vec![];
    for id in doc.preorder() {
        let n = doc.get(id);
        for r in &n.refs {
            if let RefTarget::Map(p, to) = r.target(Some(doc_path)) {
                if normalize(&p) == target {
                    out.push(Backlink { map: doc_path.to_path_buf(), uid: n.uid.clone(), text: n.text.lines().next().unwrap_or("").to_string(), to });
                }
            }
        }
    }
    out
}

/// Links into the map at `target` from the maps in `maps` (not itself).
/// mindctl uses this; the app keeps a per-file cache instead.
#[allow(dead_code)]
pub fn backlinks_from(maps: &[PathBuf], target: &Path) -> Vec<Backlink> {
    let mut out = vec![];
    for m in maps.iter().take(200) {
        if normalize(m) == normalize(target) {
            continue;
        }
        if let Ok(d) = Doc::load(m) {
            out.extend(backlinks_in(&d, m, target));
        }
    }
    out
}

/// A relationship drawn between two nodes anywhere in the tree (concept-map style).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub from: NodeId,
    pub to: NodeId,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Doc {
    nodes: HashMap<NodeId, Node>,
    next: u32,
    pub root: NodeId,
    pub layout: LayoutKind,
    pub links: Vec<Link>,
    /// Field names shown as tree-table columns, in order.
    pub columns: Vec<String>,
}

/// A detached subtree, used for yank/paste.
#[derive(Clone, Debug, PartialEq)]
pub struct Subtree {
    pub text: String,
    pub note: String,
    pub fields: BTreeMap<String, String>,
    pub folded: bool,
    pub color: Option<u8>,
    pub refs: Vec<Ref>,
    pub children: Vec<Subtree>,
}

fn new_uid() -> String {
    uuid::Uuid::new_v4().simple().to_string()[..8].to_string()
}

impl Doc {
    pub fn new(root_text: &str) -> Self {
        let mut doc = Doc { nodes: HashMap::new(), next: 0, root: NodeId(0), layout: LayoutKind::Balanced, links: vec![], columns: vec![] };
        doc.root = doc.alloc(root_text, None);
        doc
    }

    fn alloc(&mut self, text: &str, parent: Option<NodeId>) -> NodeId {
        let id = NodeId(self.next);
        self.next += 1;
        self.nodes.insert(
            id,
            Node { uid: new_uid(), text: text.to_string(), note: String::new(), folded: false, color: None, fields: BTreeMap::new(), ai: false, refs: vec![], parent, children: vec![] },
        );
        id
    }

    pub fn get(&self, id: NodeId) -> &Node {
        &self.nodes[&id]
    }
    pub fn get_mut(&mut self, id: NodeId) -> &mut Node {
        self.nodes.get_mut(&id).expect("node exists")
    }
    pub fn contains(&self, id: NodeId) -> bool {
        self.nodes.contains_key(&id)
    }
    pub fn len(&self) -> usize {
        self.nodes.len()
    }
    pub fn is_root(&self, id: NodeId) -> bool {
        id == self.root
    }

    pub fn depth(&self, id: NodeId) -> usize {
        let mut d = 0;
        let mut cur = self.get(id).parent;
        while let Some(p) = cur {
            d += 1;
            cur = self.get(p).parent;
        }
        d
    }

    /// Ancestors from the root down to (and including) `id`.
    pub fn path(&self, id: NodeId) -> Vec<NodeId> {
        let mut v = vec![id];
        let mut cur = self.get(id).parent;
        while let Some(p) = cur {
            v.push(p);
            cur = self.get(p).parent;
        }
        v.reverse();
        v
    }

    pub fn is_ancestor(&self, ancestor: NodeId, of: NodeId) -> bool {
        let mut cur = Some(of);
        while let Some(c) = cur {
            if c == ancestor {
                return true;
            }
            cur = self.get(c).parent;
        }
        false
    }

    pub fn index_in_parent(&self, id: NodeId) -> Option<usize> {
        let p = self.get(id).parent?;
        self.get(p).children.iter().position(|c| *c == id)
    }

    /// All nodes in pre-order (document order).
    pub fn preorder(&self) -> Vec<NodeId> {
        let mut out = Vec::with_capacity(self.nodes.len());
        let mut stack = vec![self.root];
        while let Some(n) = stack.pop() {
            out.push(n);
            for c in self.get(n).children.iter().rev() {
                stack.push(*c);
            }
        }
        out
    }

    /// Nodes visible given fold state, in pre-order.
    pub fn visible(&self) -> Vec<NodeId> {
        let mut out = vec![];
        let mut stack = vec![self.root];
        while let Some(n) = stack.pop() {
            out.push(n);
            let node = self.get(n);
            if !node.folded {
                for c in node.children.iter().rev() {
                    stack.push(*c);
                }
            }
        }
        out
    }

    pub fn descendant_count(&self, id: NodeId) -> usize {
        self.get(id).children.iter().map(|c| 1 + self.descendant_count(*c)).sum()
    }

    // ---- editing -------------------------------------------------------

    pub fn add_child(&mut self, parent: NodeId, text: &str) -> NodeId {
        let id = self.alloc(text, Some(parent));
        let p = self.get_mut(parent);
        p.children.push(id);
        p.folded = false;
        id
    }

    /// Insert a sibling after (`after = true`) or before `of`. On the root this
    /// adds a child instead, since the root has no siblings.
    pub fn add_sibling(&mut self, of: NodeId, text: &str, after: bool) -> NodeId {
        let Some(parent) = self.get(of).parent else {
            return self.add_child(of, text);
        };
        let idx = self.index_in_parent(of).unwrap();
        let id = self.alloc(text, Some(parent));
        let at = if after { idx + 1 } else { idx };
        self.get_mut(parent).children.insert(at, id);
        id
    }

    /// Delete a node and its subtree. Returns the node that should be
    /// selected afterwards. The root cannot be deleted.
    pub fn delete(&mut self, id: NodeId) -> Option<NodeId> {
        let parent = self.get(id).parent?;
        let idx = self.index_in_parent(id).unwrap();
        self.get_mut(parent).children.remove(idx);
        self.drop_subtree(id);
        self.links.retain(|l| self.nodes.contains_key(&l.from) && self.nodes.contains_key(&l.to));
        let siblings = &self.get(parent).children;
        Some(if siblings.is_empty() {
            parent
        } else {
            siblings[idx.min(siblings.len() - 1)]
        })
    }

    fn drop_subtree(&mut self, id: NodeId) {
        if let Some(n) = self.nodes.remove(&id) {
            for c in n.children {
                self.drop_subtree(c);
            }
        }
    }

    /// Reorder among siblings by `delta` (-1 up, +1 down). Returns whether it moved.
    pub fn shift(&mut self, id: NodeId, delta: isize) -> bool {
        let Some(parent) = self.get(id).parent else { return false };
        let idx = self.index_in_parent(id).unwrap() as isize;
        let len = self.get(parent).children.len() as isize;
        let to = idx + delta;
        if to < 0 || to >= len {
            return false;
        }
        self.get_mut(parent).children.swap(idx as usize, to as usize);
        true
    }

    /// Make `id` the last child of its previous sibling.
    pub fn indent(&mut self, id: NodeId) -> bool {
        let Some(parent) = self.get(id).parent else { return false };
        let idx = self.index_in_parent(id).unwrap();
        if idx == 0 {
            return false;
        }
        let new_parent = self.get(parent).children[idx - 1];
        self.reparent(id, new_parent, None)
    }

    /// Move `id` out one level, placing it right after its old parent.
    pub fn outdent(&mut self, id: NodeId) -> bool {
        let Some(parent) = self.get(id).parent else { return false };
        let Some(grand) = self.get(parent).parent else { return false };
        let at = self.index_in_parent(parent).unwrap() + 1;
        self.reparent(id, grand, Some(at))
    }

    /// Move `id` under `new_parent` at `at` (end if `None`). Refuses cycles.
    pub fn reparent(&mut self, id: NodeId, new_parent: NodeId, at: Option<usize>) -> bool {
        if self.is_ancestor(id, new_parent) {
            return false;
        }
        let Some(old) = self.get(id).parent else { return false };
        let idx = self.index_in_parent(id).unwrap();
        self.get_mut(old).children.remove(idx);
        let np = self.get_mut(new_parent);
        let at = at.unwrap_or(np.children.len()).min(np.children.len());
        np.children.insert(at, id);
        np.folded = false;
        self.get_mut(id).parent = Some(new_parent);
        true
    }

    /// The role set on a node, if any (and if it parses).
    pub fn explicit_role(&self, id: NodeId) -> Option<Role> {
        self.get(id).fields.get(ROLE_FIELD).and_then(|v| Role::parse(v))
    }

    /// Role used to draw a node in a sentence diagram: the one set on it,
    /// else one implied by position. On the baseline: subject, verb, then
    /// direct objects. Under a preposition: its object. Under a conjunction:
    /// whatever the compound stands for. Anywhere else: a modifier.
    pub fn role_of(&self, id: NodeId) -> Role {
        self.explicit_role(id).unwrap_or_else(|| self.default_role(id))
    }

    /// Role name for the status line: "Object of preposition" for a
    /// preposition's object, else the role's own name.
    pub fn role_label(&self, id: NodeId) -> &'static str {
        let r = self.role_of(id);
        let under_prep = self.get(id).parent.map(|p| self.role_of(p) == Role::Preposition).unwrap_or(false);
        if r == Role::Object && under_prep {
            "Object of preposition"
        } else {
            r.name()
        }
    }

    /// Where a node sits on its line: like `role_of`, but a compound
    /// (conjunction) reports the role of the slot it fills: the role set on
    /// its first part, else the one implied by its position.
    pub fn slot_role(&self, id: NodeId) -> Role {
        match self.explicit_role(id) {
            Some(Role::Conjunction) => {
                let first = self.get(id).children.first().and_then(|c| self.explicit_role(*c));
                match first {
                    Some(r) if r != Role::Conjunction => r,
                    _ => self.default_role(id),
                }
            }
            None => self.default_role(id),
            Some(r) => r,
        }
    }

    fn default_role(&self, id: NodeId) -> Role {
        let Some(parent) = self.get(id).parent else { return Role::Subject };
        if parent == self.root {
            return match self.index_in_parent(id).unwrap_or(0) {
                0 => Role::Subject,
                1 => Role::Verb,
                _ => Role::Object,
            };
        }
        match self.role_of(parent) {
            Role::Conjunction => self.slot_role(parent),
            Role::Preposition => Role::Object,
            _ => Role::Modifier,
        }
    }

    /// Set a field; an empty value removes it.
    pub fn set_field(&mut self, id: NodeId, name: &str, value: &str) {
        let v = value.trim();
        let f = &mut self.get_mut(id).fields;
        if v.is_empty() {
            f.remove(name);
        } else {
            f.insert(name.to_string(), v.to_string());
        }
    }

    /// Add a relationship, or remove it if it already exists. Returns true if added.
    /// Add a ref to `id`, or remove it if the node already has one to the
    /// same place. True when added.
    pub fn toggle_ref(&mut self, id: NodeId, r: Ref) -> bool {
        let refs = &mut self.get_mut(id).refs;
        if let Some(i) = refs.iter().position(|x| x.to == r.to) {
            refs.remove(i);
            return false;
        }
        refs.push(r);
        true
    }

    pub fn toggle_link(&mut self, from: NodeId, to: NodeId) -> bool {
        if from == to {
            return false;
        }
        if let Some(i) = self.links.iter().position(|l| (l.from == from && l.to == to) || (l.from == to && l.to == from)) {
            self.links.remove(i);
            return false;
        }
        self.links.push(Link { from, to });
        true
    }

    pub fn set_fold_all(&mut self, folded: bool) {
        let root = self.root;
        for n in self.nodes.values_mut() {
            n.folded = folded && !n.children.is_empty();
        }
        // The root is never folded: that would hide the whole map.
        self.get_mut(root).folded = false;
    }

    /// Fold every branch except the ones on the path to `keep`.
    pub fn fold_others(&mut self, keep: NodeId) {
        let path = self.path(keep);
        let ids: Vec<NodeId> = self.nodes.keys().copied().collect();
        for id in ids {
            let has_kids = !self.get(id).children.is_empty();
            let on_path = path.contains(&id);
            self.get_mut(id).folded = has_kids && !on_path;
        }
        self.get_mut(keep).folded = false;
    }

    pub fn subtree(&self, id: NodeId) -> Subtree {
        let n = self.get(id);
        Subtree {
            text: n.text.clone(),
            note: n.note.clone(),
            fields: n.fields.clone(),
            folded: n.folded,
            color: n.color,
            refs: n.refs.clone(),
            children: n.children.iter().map(|c| self.subtree(*c)).collect(),
        }
    }

    pub fn insert_subtree(&mut self, parent: NodeId, at: Option<usize>, t: &Subtree) -> NodeId {
        let id = self.alloc(&t.text, Some(parent));
        {
            let n = self.get_mut(id);
            n.note = t.note.clone();
            n.folded = t.folded;
            n.color = t.color;
            n.fields = t.fields.clone();
            n.refs = t.refs.clone();
        }
        let p = self.get_mut(parent);
        let at = at.unwrap_or(p.children.len()).min(p.children.len());
        p.children.insert(at, id);
        p.folded = false;
        for c in &t.children {
            self.insert_subtree(id, None, c);
        }
        id
    }

    // ---- serialization ---------------------------------------------------

    pub fn to_json(&self) -> String {
        let links = self
            .links
            .iter()
            .filter(|l| self.contains(l.from) && self.contains(l.to))
            .map(|l| FileLink { from: self.get(l.from).uid.clone(), to: self.get(l.to).uid.clone() })
            .collect();
        let file = FileDoc { format: FORMAT.into(), layout: self.layout, columns: self.columns.clone(), root: self.to_file_node(self.root), links };
        let mut s = serde_json::to_string_pretty(&file).expect("serializable");
        s.push('\n');
        s
    }

    fn to_file_node(&self, id: NodeId) -> FileNode {
        let n = self.get(id);
        FileNode {
            id: n.uid.clone(),
            text: n.text.clone(),
            note: n.note.clone(),
            folded: n.folded,
            color: n.color,
            fields: n.fields.clone(),
            ai: n.ai,
            refs: n.refs.clone(),
            children: n.children.iter().map(|c| self.to_file_node(*c)).collect(),
        }
    }

    pub fn from_json(s: &str) -> Result<Doc> {
        let file: FileDoc = serde_json::from_str(s).map_err(|e| anyhow::anyhow!("line {}, column {}: {}", e.line(), e.column(), strip_pos(&e.to_string())))?;
        if !file.format.starts_with("mindproject/") {
            bail!("unknown format \"{}\" (expected \"{FORMAT}\")", file.format);
        }
        let mut doc = Doc { nodes: HashMap::new(), next: 0, root: NodeId(0), layout: file.layout, links: vec![], columns: file.columns.clone() };
        doc.root = doc.load_node(&file.root, None);
        doc.get_mut(doc.root).folded = false;
        let by_uid: HashMap<String, NodeId> = doc.nodes.iter().map(|(id, n)| (n.uid.clone(), *id)).collect();
        for l in &file.links {
            // Links to ids that no longer exist are dropped rather than failing the load.
            if let (Some(a), Some(b)) = (by_uid.get(&l.from), by_uid.get(&l.to)) {
                if a != b {
                    doc.links.push(Link { from: *a, to: *b });
                }
            }
        }
        Ok(doc)
    }

    fn load_node(&mut self, f: &FileNode, parent: Option<NodeId>) -> NodeId {
        let id = self.alloc(&f.text, parent);
        {
            let n = self.get_mut(id);
            if !f.id.is_empty() {
                n.uid = f.id.clone();
            }
            n.note = f.note.clone();
            n.folded = f.folded && !f.children.is_empty();
            n.color = f.color;
            n.fields = f.fields.iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (k.clone(), v.clone())).collect();
            n.ai = f.ai;
            n.refs = f.refs.iter().filter(|r| !r.to.trim().is_empty()).cloned().collect();
        }
        let kids: Vec<NodeId> = f.children.iter().map(|c| self.load_node(c, Some(id))).collect();
        self.get_mut(id).children = kids;
        id
    }

    pub fn load(path: &Path) -> Result<Doc> {
        let s = std::fs::read_to_string(path).with_context(|| format!("could not read {}", path.display()))?;
        Doc::from_json(&s)
    }

    /// Atomic save: write a sibling temp file, then rename over the target.
    pub fn save(&self, path: &Path) -> Result<String> {
        let json = self.to_json();
        write_atomic(path, json.as_bytes())?;
        Ok(json)
    }
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir).with_context(|| format!("could not create {}", dir.display()))?;
    let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "map.mind".into());
    let tmp = dir.join(format!(".{name}.tmp"));
    std::fs::write(&tmp, bytes).with_context(|| format!("could not write {}", tmp.display()))?;
    std::fs::rename(&tmp, path).with_context(|| format!("could not replace {}", path.display()))?;
    Ok(())
}

fn strip_pos(s: &str) -> String {
    match s.rfind(" at line ") {
        Some(i) => s[..i].to_string(),
        None => s.to_string(),
    }
}

#[derive(Serialize, Deserialize)]
struct FileDoc {
    format: String,
    #[serde(default)]
    layout: LayoutKind,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    columns: Vec<String>,
    root: FileNode,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    links: Vec<FileLink>,
}

#[derive(Serialize, Deserialize)]
struct FileLink {
    from: String,
    to: String,
}

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Serialize, Deserialize)]
struct FileNode {
    #[serde(default)]
    id: String,
    #[serde(default)]
    text: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    note: String,
    #[serde(default, skip_serializing_if = "is_false")]
    folded: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    color: Option<u8>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    fields: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "is_false")]
    ai: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    refs: Vec<Ref>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    children: Vec<FileNode>,
}

// ---- export ---------------------------------------------------------------

pub fn to_markdown(doc: &Doc) -> String {
    fn walk(doc: &Doc, id: NodeId, depth: usize, out: &mut String) {
        let n = doc.get(id);
        let indent = "  ".repeat(depth);
        let fields: Vec<String> = n.fields.iter().map(|(k, v)| format!("{k}: {v}")).collect();
        if fields.is_empty() {
            out.push_str(&format!("{indent}- {}\n", n.text));
        } else {
            out.push_str(&format!("{indent}- {} ({})\n", n.text, fields.join(", ")));
        }
        for line in n.note.lines() {
            out.push_str(&format!("{indent}  {line}\n"));
        }
        for c in &n.children {
            walk(doc, *c, depth + 1, out);
        }
    }
    let root = doc.get(doc.root);
    let mut out = format!("# {}\n\n", root.text);
    for line in root.note.lines() {
        out.push_str(line);
        out.push('\n');
    }
    if !root.note.is_empty() {
        out.push('\n');
    }
    for c in &root.children {
        walk(doc, *c, 0, &mut out);
    }
    out
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\n', "&#10;")
}

pub fn to_opml(doc: &Doc) -> String {
    fn walk(doc: &Doc, id: NodeId, depth: usize, out: &mut String) {
        let n = doc.get(id);
        let pad = "  ".repeat(depth + 2);
        let note = if n.note.is_empty() { String::new() } else { format!(" _note=\"{}\"", xml_escape(&n.note)) };
        if n.children.is_empty() {
            out.push_str(&format!("{pad}<outline text=\"{}\"{note}/>\n", xml_escape(&n.text)));
        } else {
            out.push_str(&format!("{pad}<outline text=\"{}\"{note}>\n", xml_escape(&n.text)));
            for c in &n.children {
                walk(doc, *c, depth + 1, out);
            }
            out.push_str(&format!("{pad}</outline>\n"));
        }
    }
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<opml version=\"2.0\">\n");
    out.push_str(&format!("  <head><title>{}</title></head>\n  <body>\n", xml_escape(&doc.get(doc.root).text)));
    walk(doc, doc.root, 0, &mut out);
    out.push_str("  </body>\n</opml>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> (Doc, NodeId, NodeId, NodeId) {
        let mut d = Doc::new("Root");
        let a = d.add_child(d.root, "A");
        let b = d.add_child(d.root, "B");
        let a1 = d.add_child(a, "A1");
        (d, a, b, a1)
    }

    #[test]
    fn roundtrip_preserves_tree_and_ids() {
        let (mut d, a, _, a1) = sample();
        d.get_mut(a1).note = "line one\nline two".into();
        d.get_mut(a).folded = true;
        d.get_mut(a).color = Some(3);
        let json = d.to_json();
        let e = Doc::from_json(&json).unwrap();
        assert_eq!(e.to_json(), json);
        assert!(!json.contains("\"folded\": false"), "defaults are omitted");
    }

    #[test]
    fn refs_roundtrip_and_resolve() {
        let mut d = Doc::new("r");
        let r = d.root;
        assert!(d.toggle_ref(r, Ref { to: "../other/b.mind#n1".into(), label: "B node".into() }));
        assert!(d.toggle_ref(r, Ref { to: "spec.pdf".into(), label: String::new() }));
        assert!(d.toggle_ref(r, Ref { to: "https://example.com/x".into(), label: String::new() }));
        let e = Doc::from_json(&d.to_json()).unwrap();
        assert_eq!(e.get(e.root).refs, d.get(r).refs);
        assert!(!d.toggle_ref(r, Ref { to: "spec.pdf".into(), label: "x".into() }), "same target removes");
        assert_eq!(d.get(r).refs.len(), 2);

        // An absolute root on either system (Windows paths need a drive).
        let root = if cfg!(windows) { "C:" } else { "" };
        let at = |p: &str| PathBuf::from(format!("{root}{p}"));
        let map_buf = at("/maps/work/a.mind");
        let map = map_buf.as_path();
        let refs = &e.get(e.root).refs;
        assert_eq!(refs[0].target(Some(map)), RefTarget::Map(at("/maps/other/b.mind"), Some("n1".into())));
        assert_eq!(refs[1].target(Some(map)), RefTarget::File(at("/maps/work/spec.pdf")));
        assert_eq!(refs[2].target(Some(map)), RefTarget::Url("https://example.com/x".into()));
        assert_eq!(Ref { to: "b.mind".into(), label: String::new() }.target(Some(map)), RefTarget::Map(at("/maps/work/b.mind"), None));
        // A # in an ordinary file name is part of the name.
        assert_eq!(Ref { to: "notes#1.txt".into(), label: String::new() }.target(Some(map)), RefTarget::File(at("/maps/work/notes#1.txt")));

        assert_eq!(ref_path(Some(map), &at("/maps/work/b.mind")), "b.mind");
        assert_eq!(ref_path(Some(map), &at("/maps/other/x/c.mind")), "../other/x/c.mind");
        assert_eq!(ref_path(Some(map), &at("/elsewhere/c.mind")), format!("{root}/elsewhere/c.mind"));
        assert_eq!(ref_path(None, &at("/maps/b.mind")), format!("{root}/maps/b.mind"));
        assert!(is_url("https://x.io") && is_url("mailto:a@b.c") && !is_url("notes.md") && !is_url("://x"));
    }

    #[test]
    fn links_roundtrip_and_follow_deletes() {
        let (mut d, a, b, a1) = sample();
        assert!(d.toggle_link(a1, b));
        assert!(!d.toggle_link(b, a1), "toggling again removes it");
        d.toggle_link(a1, b);
        d.layout = LayoutKind::Fishbone;
        let e = Doc::from_json(&d.to_json()).unwrap();
        assert_eq!(e.links.len(), 1);
        assert_eq!(e.layout, LayoutKind::Fishbone);
        assert!(d.to_json().contains("\"layout\": \"fishbone\""));
        d.delete(a);
        assert!(d.links.is_empty(), "links to deleted nodes go away");
        // unknown ids in a hand-edited file are ignored
        let j = r#"{"format":"mindproject/1","root":{"id":"r","text":"x"},"links":[{"from":"r","to":"nope"}]}"#;
        assert!(Doc::from_json(j).unwrap().links.is_empty());
    }

    #[test]
    fn fields_and_columns_roundtrip() {
        let (mut d, a, _, a1) = sample();
        d.columns = vec!["Status".into(), "Due".into()];
        d.set_field(a1, "Status", " Doing ");
        d.set_field(a1, "Due", "2026-12-01");
        d.set_field(a, "Status", "Done");
        d.set_field(a, "Status", "");
        let e = Doc::from_json(&d.to_json()).unwrap();
        assert_eq!(e.columns, d.columns);
        assert_eq!(e.to_json(), d.to_json());
        assert!(d.get(a).fields.is_empty(), "empty value removes the field");
        assert_eq!(d.get(a1).fields["Status"], "Doing");
        assert!(to_markdown(&d).contains("- A1 (Due: 2026-12-01, Status: Doing)"));
        let t = d.subtree(a);
        let n = d.insert_subtree(d.root, None, &t);
        assert_eq!(d.get(d.get(n).children[0]).fields.len(), 2, "copy keeps fields");
    }

    #[test]
    fn bad_json_reports_position() {
        let err = Doc::from_json("{\n \"format\": \"mindproject/1\",\n \"root\": { \"text\": \"x\" \n").unwrap_err();
        assert!(err.to_string().starts_with("line "), "{err}");
    }

    #[test]
    fn unknown_format_rejected() {
        assert!(Doc::from_json(r#"{"format":"other","root":{"text":"x"}}"#).is_err());
    }

    #[test]
    fn delete_selects_neighbour_then_parent() {
        let (mut d, a, b, a1) = sample();
        assert_eq!(d.delete(a1), Some(a));
        assert_eq!(d.delete(a), Some(b));
        assert_eq!(d.delete(d.root), None);
    }

    #[test]
    fn indent_outdent_and_cycles() {
        let (mut d, a, b, a1) = sample();
        assert!(d.indent(b));
        assert_eq!(d.get(b).parent, Some(a));
        assert_eq!(d.get(a).children, vec![a1, b]);
        assert!(d.outdent(b));
        assert_eq!(d.get(d.root).children, vec![a, b]);
        assert!(!d.reparent(a, a1, None), "cannot move under own descendant");
    }

    #[test]
    fn subtree_copy_paste() {
        let (mut d, a, b, _) = sample();
        let t = d.subtree(a);
        let n = d.insert_subtree(b, None, &t);
        assert_eq!(d.get(n).text, "A");
        assert_eq!(d.get(d.get(n).children[0]).text, "A1");
    }

    #[test]
    fn exports() {
        let (mut d, _, _, a1) = sample();
        d.get_mut(a1).note = "n & <x>".into();
        let md = to_markdown(&d);
        assert!(md.starts_with("# Root\n\n- A\n  - A1\n    n & <x>\n- B\n"), "{md}");
        let opml = to_opml(&d);
        assert!(opml.contains("_note=\"n &amp; &lt;x&gt;\""));
    }

    #[test]
    fn atomic_save_and_load() {
        let dir = std::env::temp_dir().join(format!("mindtest-{}", new_uid()));
        let path = dir.join("m.mind");
        let (d, ..) = sample();
        d.save(&path).unwrap();
        assert_eq!(Doc::load(&path).unwrap().to_json(), d.to_json());
        std::fs::remove_dir_all(dir).ok();
    }
}
