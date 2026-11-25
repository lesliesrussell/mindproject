//! Map layout: the root sits at the origin, top-level branches are split into
//! a right and a left side (clockwise order), and each side is a tidy tree.
//! Layout is pure: text measurement is supplied by the caller so the same
//! code runs against GPUI's text system and against a stub in tests.

use crate::doc::{Doc, LayoutKind, NodeId};
use std::collections::HashMap;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Side {
    Root,
    Right,
    Left,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Level {
    Root,
    Branch,
    Leaf,
}

impl Level {
    pub fn of_depth(d: usize) -> Level {
        match d {
            0 => Level::Root,
            1 => Level::Branch,
            _ => Level::Leaf,
        }
    }
    pub fn font_size(self) -> f32 {
        match self {
            Level::Root => 24.0,
            Level::Branch => 16.0,
            Level::Leaf => 14.0,
        }
    }
    pub fn line_height(self) -> f32 {
        match self {
            Level::Root => 32.0,
            Level::Branch => 24.0,
            Level::Leaf => 20.0,
        }
    }
    pub fn max_text_width(self) -> f32 {
        match self {
            Level::Root => 320.0,
            _ => 240.0,
        }
    }
}

pub const PAD_X: f32 = 6.0;
pub const PAD_Y: f32 = 2.0;
pub const RING: f32 = 2.0;
pub const BADGE_W: f32 = 30.0;
pub const NOTE_W: f32 = 14.0;

/// Measures text at zoom 1. Returns (width of the widest line, line count)
/// when wrapped at `max_width`.
pub trait Measure {
    fn measure(&self, text: &str, level: Level, max_width: f32) -> (f32, usize);
}

#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub id: NodeId,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Width available to the text itself.
    pub text_w: f32,
    pub depth: usize,
    pub side: Side,
    /// Branch palette index; `None` for the root.
    pub color: Option<u8>,
}

impl Placed {
    pub fn cy(&self) -> f32 {
        self.y + self.h / 2.0
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w / 2.0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Edge {
    pub from: (f32, f32),
    pub to: (f32, f32),
    pub color: u8,
    pub width: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub nodes: Vec<Placed>,
    pub edges: Vec<Edge>,
    index: HashMap<NodeId, usize>,
}

impl Layout {
    pub fn get(&self, id: NodeId) -> Option<&Placed> {
        self.index.get(&id).map(|i| &self.nodes[*i])
    }
    /// (min_x, min_y, max_x, max_y)
    pub fn bounds(&self) -> (f32, f32, f32, f32) {
        let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for n in &self.nodes {
            b.0 = b.0.min(n.x);
            b.1 = b.1.min(n.y);
            b.2 = b.2.max(n.x + n.w);
            b.3 = b.3.max(n.y + n.h);
        }
        b
    }
}

pub const PALETTE_LEN: u8 = 6;

/// Branch color of each node: explicit color, else inherited, else the
/// top-level branch's position in the root's children.
pub fn color_of(doc: &Doc, id: NodeId) -> Option<u8> {
    if doc.is_root(id) {
        return None;
    }
    let mut cur = Some(id);
    while let Some(c) = cur {
        let n = doc.get(c);
        if let Some(col) = n.color {
            return Some(col % PALETTE_LEN);
        }
        if n.parent == Some(doc.root) {
            let idx = doc.index_in_parent(c).unwrap_or(0);
            return Some((idx % PALETTE_LEN as usize) as u8);
        }
        cur = n.parent;
    }
    None
}

struct Ctx<'a> {
    doc: &'a Doc,
    m: &'a dyn Measure,
    sizes: HashMap<NodeId, (f32, f32, f32)>, // w, h, text_w
    heights: HashMap<NodeId, f32>,
}

fn h_gap(depth: usize) -> f32 {
    if depth == 0 {
        56.0
    } else {
        40.0
    }
}
fn v_gap(depth: usize) -> f32 {
    if depth <= 1 {
        24.0
    } else {
        6.0
    }
}

impl<'a> Ctx<'a> {
    fn size(&mut self, id: NodeId, depth: usize) -> (f32, f32, f32) {
        if let Some(s) = self.sizes.get(&id) {
            return *s;
        }
        let lvl = Level::of_depth(depth);
        let n = self.doc.get(id);
        let shown = if n.text.is_empty() { " " } else { n.text.as_str() };
        let (tw, lines) = self.m.measure(shown, lvl, lvl.max_text_width());
        let tw = tw.max(if n.text.is_empty() { 120.0 } else { 0.0 }).ceil();
        let mut w = tw + 2.0 * (PAD_X + RING);
        if n.folded && !n.children.is_empty() {
            w += BADGE_W;
        }
        if !n.note.is_empty() {
            w += NOTE_W;
        }
        let h = lines.max(1) as f32 * lvl.line_height() + 2.0 * (PAD_Y + RING);
        let s = (w, h, tw);
        self.sizes.insert(id, s);
        s
    }

    fn kids(&self, id: NodeId) -> &'a [NodeId] {
        let n = self.doc.get(id);
        if n.folded {
            &[]
        } else {
            &n.children
        }
    }

    fn subtree_h(&mut self, id: NodeId, depth: usize) -> f32 {
        if let Some(h) = self.heights.get(&id) {
            return *h;
        }
        let (_, h, _) = self.size(id, depth);
        let kids = self.kids(id);
        let mut ch = 0.0;
        for (i, c) in kids.iter().enumerate() {
            if i > 0 {
                ch += v_gap(depth + 1);
            }
            ch += self.subtree_h(*c, depth + 1);
        }
        let t = h.max(ch);
        self.heights.insert(id, t);
        t
    }

    fn place(&mut self, id: NodeId, depth: usize, anchor_x: f32, top: f32, side: Side, out: &mut Layout) {
        let (w, h, tw) = self.size(id, depth);
        let total = self.subtree_h(id, depth);
        let y = top + (total - h) / 2.0;
        let x = if side == Side::Left { anchor_x - w } else { anchor_x };
        let color = color_of(self.doc, id);
        out.index.insert(id, out.nodes.len());
        out.nodes.push(Placed { id, x, y, w, h, text_w: tw, depth, side, color });
        let kids = self.kids(id);
        let mut ch = 0.0;
        for (i, c) in kids.iter().enumerate() {
            if i > 0 {
                ch += v_gap(depth + 1);
            }
            ch += self.subtree_h(*c, depth + 1);
        }
        let mut cy = top + (total - ch) / 2.0;
        let child_anchor = if side == Side::Left { x - h_gap(depth) } else { x + w + h_gap(depth) };
        let from = if side == Side::Left { (x, y + h / 2.0) } else { (x + w, y + h / 2.0) };
        for c in kids {
            let st = self.subtree_h(*c, depth + 1);
            self.place(*c, depth + 1, child_anchor, cy, side, out);
            let p = out.get(*c).unwrap().clone();
            let to = if side == Side::Left { (p.x + p.w, p.cy()) } else { (p.x, p.cy()) };
            out.edges.push(Edge { from, to, color: p.color.unwrap_or(0), width: 1.5 });
            cy += st + v_gap(depth + 1);
        }
    }
}

/// Split top-level subtree heights into a right run `0..k` and left run `k..`
/// minimising the height difference.
pub fn balance_split(heights: &[f32]) -> usize {
    let total: f32 = heights.iter().sum();
    let mut best = (f32::MAX, heights.len());
    let mut acc = 0.0;
    for k in 0..=heights.len() {
        let diff = (acc - (total - acc)).abs();
        // Prefer putting the extra branch on the right (k larger) on ties.
        if diff <= best.0 {
            best = (diff, k);
        }
        if k < heights.len() {
            acc += heights[k];
        }
    }
    best.1.max(heights.len().min(1))
}

pub fn layout(doc: &Doc, m: &dyn Measure) -> Layout {
    let mut cx = Ctx { doc, m, sizes: HashMap::new(), heights: HashMap::new() };
    let mut out = Layout::default();
    let root = doc.root;
    let (rw, rh, rtw) = cx.size(root, 0);
    let rx = -rw / 2.0;
    let ry = -rh / 2.0;
    out.index.insert(root, 0);
    out.nodes.push(Placed { id: root, x: rx, y: ry, w: rw, h: rh, text_w: rtw, depth: 0, side: Side::Root, color: None });

    let kids: Vec<NodeId> = cx.kids(root).to_vec();
    let heights: Vec<f32> = kids.iter().map(|k| cx.subtree_h(*k, 1)).collect();
    let k = match doc.layout {
        LayoutKind::Balanced => balance_split(&heights),
        LayoutKind::RightTree => kids.len(),
    };
    let right = &kids[..k];
    // Left side runs bottom-to-top so the reading order goes clockwise.
    let left: Vec<NodeId> = kids[k..].iter().rev().copied().collect();

    for (side, list) in [(Side::Right, right.to_vec()), (Side::Left, left)] {
        let total: f32 = list.iter().map(|c| cx.subtree_h(*c, 1)).sum::<f32>() + v_gap(1) * list.len().saturating_sub(1) as f32;
        let mut top = -total / 2.0;
        let (anchor, from) = match side {
            Side::Right => (rx + rw + h_gap(0), (rx + rw, 0.0)),
            _ => (rx - h_gap(0), (rx, 0.0)),
        };
        for c in list {
            let st = cx.subtree_h(c, 1);
            cx.place(c, 1, anchor, top, side, &mut out);
            let p = out.get(c).unwrap().clone();
            let to = if side == Side::Left { (p.x + p.w, p.cy()) } else { (p.x, p.cy()) };
            out.edges.push(Edge { from, to, color: p.color.unwrap_or(0), width: 3.0 });
            top += st + v_gap(1);
        }
    }
    out
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Dir {
    Left,
    Right,
    Up,
    Down,
}

/// Where a directional move from `from` lands, following the layout:
/// left/right go to parent or children depending on which side of the root
/// the node is on; up/down go to the nearest visible node at the same depth
/// on the same side.
pub fn neighbour(doc: &Doc, lay: &Layout, from: NodeId, dir: Dir) -> Option<NodeId> {
    let p = lay.get(from)?;
    let toward_children = match (p.side, dir) {
        (Side::Right, Dir::Right) | (Side::Left, Dir::Left) => Some(true),
        (Side::Right, Dir::Left) | (Side::Left, Dir::Right) => Some(false),
        (Side::Root, Dir::Left | Dir::Right) => Some(true),
        _ => None,
    };
    match toward_children {
        Some(false) => doc.get(from).parent,
        Some(true) => {
            let n = doc.get(from);
            if n.folded {
                return None;
            }
            let want_side = match (p.side, dir) {
                (Side::Root, Dir::Left) => Side::Left,
                (Side::Root, _) => Side::Right,
                (s, _) => s,
            };
            n.children
                .iter()
                .filter_map(|c| lay.get(*c))
                .filter(|c| c.side == want_side)
                .min_by(|a, b| (a.cy() - p.cy()).abs().total_cmp(&(b.cy() - p.cy()).abs()))
                .map(|c| c.id)
        }
        None => {
            if p.side == Side::Root {
                return None;
            }
            let down = dir == Dir::Down;
            lay.nodes
                .iter()
                .filter(|c| c.side == p.side && c.depth == p.depth && c.id != from)
                .filter(|c| if down { c.cy() > p.cy() } else { c.cy() < p.cy() })
                .min_by(|a, b| (a.cy() - p.cy()).abs().total_cmp(&(b.cy() - p.cy()).abs()))
                .map(|c| c.id)
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub struct Stub;
    impl Measure for Stub {
        fn measure(&self, text: &str, level: Level, max: f32) -> (f32, usize) {
            let w = text.chars().count() as f32 * level.font_size() * 0.55;
            if w <= max {
                (w, 1)
            } else {
                (max, (w / max).ceil() as usize)
            }
        }
    }

    fn sample() -> Doc {
        let mut d = Doc::new("Root");
        for name in ["Editing", "Navigation", "Storage", "Layout"] {
            let b = d.add_child(d.root, name);
            for i in 0..3 {
                d.add_child(b, &format!("{name} item {i}"));
            }
        }
        d
    }

    #[test]
    fn balanced_split_is_clockwise() {
        let d = sample();
        let l = layout(&d, &Stub);
        let kids = d.get(d.root).children.clone();
        let sides: Vec<Side> = kids.iter().map(|k| l.get(*k).unwrap().side).collect();
        assert_eq!(sides, vec![Side::Right, Side::Right, Side::Left, Side::Left]);
        // left side bottom-to-top: the 3rd branch sits below the 4th
        assert!(l.get(kids[2]).unwrap().cy() > l.get(kids[3]).unwrap().cy());
        assert_eq!(l.edges.len(), d.len() - 1);
    }

    #[test]
    fn no_vertical_overlap_on_a_side() {
        let mut d = sample();
        let long = d.get(d.root).children[0];
        d.add_child(long, "Detect external edits to the file and offer reload or keep mine, which wraps over several lines");
        let l = layout(&d, &Stub);
        for a in &l.nodes {
            for b in &l.nodes {
                if a.id == b.id || a.side != b.side || a.depth != b.depth {
                    continue;
                }
                let overlap = a.y < b.y + b.h && b.y < a.y + a.h;
                assert!(!overlap, "{:?} overlaps {:?}", a, b);
            }
        }
    }

    #[test]
    fn folded_children_are_not_placed() {
        let mut d = sample();
        let b = d.get(d.root).children[0];
        d.get_mut(b).folded = true;
        let l = layout(&d, &Stub);
        assert!(l.get(d.get(b).children[0]).is_none());
        assert_eq!(neighbour(&d, &l, b, Dir::Right), None);
    }

    #[test]
    fn navigation_follows_sides() {
        let d = sample();
        let l = layout(&d, &Stub);
        let kids = d.get(d.root).children.clone();
        let r = neighbour(&d, &l, d.root, Dir::Right).unwrap();
        assert_eq!(l.get(r).unwrap().side, Side::Right);
        let left = neighbour(&d, &l, d.root, Dir::Left).unwrap();
        assert_eq!(l.get(left).unwrap().side, Side::Left);
        // on the left side, h goes deeper and l goes back to the parent
        let child = neighbour(&d, &l, kids[3], Dir::Left).unwrap();
        assert_eq!(d.get(child).parent, Some(kids[3]));
        assert_eq!(neighbour(&d, &l, child, Dir::Right), Some(kids[3]));
        // j/k walk cousins at the same depth
        assert_eq!(neighbour(&d, &l, kids[0], Dir::Down), Some(kids[1]));
        let last_of_first = *d.get(kids[0]).children.last().unwrap();
        let first_of_second = d.get(kids[1]).children[0];
        assert_eq!(neighbour(&d, &l, last_of_first, Dir::Down), Some(first_of_second));
    }

    #[test]
    fn right_tree_puts_everything_right() {
        let mut d = sample();
        d.layout = LayoutKind::RightTree;
        let l = layout(&d, &Stub);
        assert!(l.nodes.iter().all(|n| n.side != Side::Left));
    }

    #[test]
    fn colors_inherit_and_override() {
        let mut d = sample();
        let kids = d.get(d.root).children.clone();
        let leaf = d.get(kids[2]).children[0];
        assert_eq!(color_of(&d, leaf), Some(2));
        d.get_mut(kids[2]).color = Some(5);
        assert_eq!(color_of(&d, leaf), Some(5));
        assert_eq!(color_of(&d, d.root), None);
    }
}
