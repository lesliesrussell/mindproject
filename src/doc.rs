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
use std::collections::HashMap;
use std::path::Path;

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
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum LayoutKind {
    #[default]
    Balanced,
    RightTree,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Doc {
    nodes: HashMap<NodeId, Node>,
    next: u32,
    pub root: NodeId,
    pub layout: LayoutKind,
}

/// A detached subtree, used for yank/paste.
#[derive(Clone, Debug, PartialEq)]
pub struct Subtree {
    pub text: String,
    pub note: String,
    pub folded: bool,
    pub color: Option<u8>,
    pub children: Vec<Subtree>,
}

fn new_uid() -> String {
    uuid::Uuid::new_v4().simple().to_string()[..8].to_string()
}

impl Doc {
    pub fn new(root_text: &str) -> Self {
        let mut doc = Doc { nodes: HashMap::new(), next: 0, root: NodeId(0), layout: LayoutKind::Balanced };
        doc.root = doc.alloc(root_text, None);
        doc
    }

    fn alloc(&mut self, text: &str, parent: Option<NodeId>) -> NodeId {
        let id = NodeId(self.next);
        self.next += 1;
        self.nodes.insert(
            id,
            Node { uid: new_uid(), text: text.to_string(), note: String::new(), folded: false, color: None, parent, children: vec![] },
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
            folded: n.folded,
            color: n.color,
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
        let file = FileDoc { format: FORMAT.into(), layout: self.layout, root: self.to_file_node(self.root) };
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
            children: n.children.iter().map(|c| self.to_file_node(*c)).collect(),
        }
    }

    pub fn from_json(s: &str) -> Result<Doc> {
        let file: FileDoc = serde_json::from_str(s).map_err(|e| anyhow::anyhow!("line {}, column {}: {}", e.line(), e.column(), strip_pos(&e.to_string())))?;
        if !file.format.starts_with("mindproject/") {
            bail!("unknown format \"{}\" (expected \"{FORMAT}\")", file.format);
        }
        let mut doc = Doc { nodes: HashMap::new(), next: 0, root: NodeId(0), layout: file.layout };
        doc.root = doc.load_node(&file.root, None);
        doc.get_mut(doc.root).folded = false;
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
    root: FileNode,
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    children: Vec<FileNode>,
}

// ---- export ---------------------------------------------------------------

pub fn to_markdown(doc: &Doc) -> String {
    fn walk(doc: &Doc, id: NodeId, depth: usize, out: &mut String) {
        let n = doc.get(id);
        let indent = "  ".repeat(depth);
        out.push_str(&format!("{indent}- {}\n", n.text));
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
