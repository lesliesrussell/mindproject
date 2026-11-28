//! Diagram layout. The same tree is drawn seven ways (see `LayoutKind`).
//! Layout is pure: text measurement is supplied by the caller so the same code
//! runs against GPUI's text system, the SVG exporter and a stub in tests.
//!
//! Output is a list of placed nodes (with a render style), connectors
//! (curves, polylines, relationship links) and background frames (board
//! columns, cards, matrix cells).

use crate::doc::{Doc, LayoutKind, NodeId};
use std::collections::HashMap;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Side {
    Root,
    Right,
    Left,
}

/// Which way a node's children grow, which decides what Alt+h/j/k/l does.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Flow {
    /// Children to the right, siblings stacked vertically.
    Right,
    /// Mirror image (left side of a mind map).
    Left,
    /// Children below, siblings side by side.
    Down,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Level {
    Root,
    Branch,
    Leaf,
    /// Captions, table headers, field values on cards.
    Small,
    /// Leaf size, semibold (document sub-headings, table group rows).
    Heading,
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
            Level::Leaf | Level::Heading => 14.0,
            Level::Small => 12.0,
        }
    }
    pub fn line_height(self) -> f32 {
        match self {
            Level::Root => 32.0,
            Level::Branch => 24.0,
            Level::Leaf | Level::Heading => 20.0,
            Level::Small => 16.0,
        }
    }
    pub fn max_text_width(self) -> f32 {
        match self {
            Level::Root => 320.0,
            _ => 240.0,
        }
    }
}

/// How a node is drawn.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Style {
    /// Text only (mind map, lists).
    Plain,
    /// White box with a border (org chart, fishbone head).
    Boxed,
    /// Pill outlined in the branch color (timeline events).
    Marker,
    /// Ellipse outlined in the branch color (Bubbles style).
    Ellipse,
    /// Text on a line in the branch color (Underline style).
    Underline,
    /// Tinted rounded box, thick outline, hard shadow (Cartoon style).
    Cartoon,
    /// Wobbly double-stroked outline (Hand-drawn style).
    Sketch,
    /// A dot in the branch color with the label under it (graph).
    Dot,
}

/// Space between a graph dot and its label.
pub const DOT_GAP: f32 = 3.0;

impl Placed {
    /// Diameter of a graph node's dot.
    pub fn dot_d(&self) -> f32 {
        (self.pad_y - DOT_GAP).max(0.0)
    }
    /// Centre of a graph node's dot.
    pub fn dot_center(&self) -> (f32, f32) {
        (self.cx(), self.y + RING + self.dot_d() / 2.0)
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Right,
    Center,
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

    /// The wrapped lines themselves (used by the SVG exporter). The default
    /// wraps greedily at word boundaries using `measure`.
    fn lines(&self, text: &str, level: Level, max_width: f32) -> Vec<String> {
        let mut out = vec![];
        let mut cur = String::new();
        for word in text.split(' ') {
            let candidate = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
            if !cur.is_empty() && self.measure(&candidate, level, f32::MAX).0 > max_width {
                out.push(std::mem::take(&mut cur));
                cur = word.to_string();
            } else {
                cur = candidate;
            }
        }
        out.push(cur);
        out
    }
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
    pub flow: Flow,
    /// Branch palette index; `None` for the root.
    pub color: Option<u8>,
    pub level: Level,
    pub style: Style,
    pub align: Align,
    pub pad_x: f32,
    pub pad_y: f32,
    /// Where the fold badge sits, relative to the text.
    pub badge_before: bool,
    /// Semibold text regardless of level (document sub-headings).
    pub strong: bool,
}

impl Placed {
    pub fn cy(&self) -> f32 {
        self.y + self.h / 2.0
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w / 2.0
    }
    /// Where a mind-map connector meets the node: its middle, or its line
    /// when the node is drawn underlined.
    pub fn anchor_y(&self) -> f32 {
        if self.style == Style::Underline {
            self.y + self.h - RING
        } else {
            self.cy()
        }
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.x + self.w && y >= self.y && y <= self.y + self.h
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum EdgeShape {
    /// Horizontal S-curve between two points (mind map).
    HCurve,
    /// Straight segments through the points.
    Poly,
    /// Relationship: dashed cubic curve `[start, control, control, end]`
    /// with an arrowhead at the end.
    Link,
    /// Straight segments in the ink color (sentence diagram lines).
    Stroke,
    /// Dashed straight segments in the ink color (sentence diagram conjunctions).
    Dashed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Edge {
    pub pts: Vec<(f32, f32)>,
    pub shape: EdgeShape,
    /// Branch palette index; `None` draws in the neutral line color.
    pub color: Option<u8>,
    pub width: f32,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum FrameKind {
    /// Board column background, table header band.
    Column,
    /// Board card / matrix cell: white with a border.
    Card,
    /// Hairline rule (table rows).
    Rule,
}

/// Text that is drawn but not selectable on its own: note paragraphs in a
/// document, table cells and headers, field values on board cards.
#[derive(Clone, Debug, PartialEq)]
pub struct TextBlock {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub text: String,
    pub level: Level,
    pub strong: bool,
    pub muted: bool,
}

/// A tree-table column: field name and horizontal extent.
#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    pub name: String,
    pub x: f32,
    pub w: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub kind: FrameKind,
    pub color: Option<u8>,
}

#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub nodes: Vec<Placed>,
    pub edges: Vec<Edge>,
    pub frames: Vec<Frame>,
    pub texts: Vec<TextBlock>,
    /// Tree table only: field columns (title column excluded) and row extents.
    pub columns: Vec<Column>,
    pub rows: HashMap<NodeId, (f32, f32)>,
    index: HashMap<NodeId, usize>,
}

impl Layout {
    pub fn get(&self, id: NodeId) -> Option<&Placed> {
        self.index.get(&id).map(|i| &self.nodes[*i])
    }
    fn push(&mut self, p: Placed) {
        self.index.insert(p.id, self.nodes.len());
        self.nodes.push(p);
    }
    /// (min_x, min_y, max_x, max_y) over nodes and frames.
    pub fn bounds(&self) -> (f32, f32, f32, f32) {
        let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        let mut add = |x: f32, y: f32, w: f32, h: f32| {
            b.0 = b.0.min(x);
            b.1 = b.1.min(y);
            b.2 = b.2.max(x + w);
            b.3 = b.3.max(y + h);
        };
        for n in &self.nodes {
            add(n.x, n.y, n.w, n.h);
        }
        for f in &self.frames {
            add(f.x, f.y, f.w, f.h);
        }
        for t in &self.texts {
            add(t.x, t.y, t.w, t.h);
        }
        // Relationship curves can bow outside the nodes (controls bound the curve).
        for e in &self.edges {
            for (x, y) in &e.pts {
                add(*x - 4.0, *y - 4.0, 8.0, 8.0);
            }
        }
        if b.0 > b.2 {
            return (0.0, 0.0, 0.0, 0.0);
        }
        b
    }
    /// Topmost node under a map-space point.
    pub fn node_at(&self, x: f32, y: f32) -> Option<NodeId> {
        self.nodes.iter().rev().find(|n| n.contains(x, y)).map(|n| n.id)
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

/// Radial connectors run centre to centre and rely on node frames to hide
/// their ends; frameless nodes there get a background-colored backing.
pub fn needs_mask(kind: LayoutKind, style: Style) -> bool {
    matches!(kind, LayoutKind::Radial | LayoutKind::Graph) && matches!(style, Style::Plain | Style::Underline)
}

/// Size and style of one node box.
#[derive(Copy, Clone)]
struct Spec {
    level: Level,
    style: Style,
    max_text: f32,
    pad_x: f32,
    pad_y: f32,
}

impl Spec {
    fn plain(depth: usize) -> Spec {
        let level = Level::of_depth(depth);
        Spec { level, style: Style::Plain, max_text: level.max_text_width(), pad_x: PAD_X, pad_y: PAD_Y }
    }
    fn max(mut self, w: f32) -> Spec {
        self.max_text = w;
        self
    }
    fn styled(mut self, style: Style, pad_x: f32, pad_y: f32) -> Spec {
        self.style = style;
        self.pad_x = pad_x;
        self.pad_y = pad_y;
        self
    }
    fn level(mut self, l: Level) -> Spec {
        self.level = l;
        self
    }
}

struct Ctx<'a> {
    doc: &'a Doc,
    m: &'a dyn Measure,
    heights: HashMap<NodeId, f32>,
}

impl<'a> Ctx<'a> {
    fn kids(&self, id: NodeId) -> &'a [NodeId] {
        let n = self.doc.get(id);
        if n.folded {
            &[]
        } else {
            &n.children
        }
    }

    /// The app-wide node style applied to a layout's own spec. Node-based
    /// types restyle every node; timeline and fishbone only their framed
    /// nodes (events, the head), not their lists; the others keep theirs.
    fn restyle(&self, spec: Spec) -> Spec {
        use crate::theme::NodeStyle as N;
        let ns = crate::theme::node_style();
        if ns == N::Classic {
            return spec;
        }
        let applies = match self.doc.layout {
            LayoutKind::Balanced | LayoutKind::RightTree | LayoutKind::OrgChart | LayoutKind::Radial | LayoutKind::Bracket | LayoutKind::Graph => true,
            // Events and the fish head sit on a line; they keep a filled frame
            // so the line never runs through their text.
            LayoutKind::Timeline | LayoutKind::Fishbone => spec.style != Style::Plain && !matches!(ns, N::Underline | N::TextOnly),
            _ => false,
        };
        if !applies {
            return spec;
        }
        match ns {
            N::Classic => spec,
            N::Boxes => spec.styled(Style::Boxed, 10.0, 5.0),
            N::Pills => spec.styled(Style::Marker, 12.0, 4.0),
            N::Bubbles => spec.styled(Style::Ellipse, 10.0, 4.0),
            N::Underline => spec.styled(Style::Underline, 4.0, 3.0),
            N::TextOnly => spec.styled(Style::Plain, PAD_X, PAD_Y),
            N::Cartoon => spec.styled(Style::Cartoon, 12.0, 6.0),
            N::Sketch => spec.styled(Style::Sketch, 11.0, 6.0),
        }
    }

    /// (w, h, text_w) for a node drawn with `spec`.
    fn size(&self, id: NodeId, spec: Spec) -> (f32, f32, f32) {
        let (w, h, tw, _, _) = self.size_pad(id, spec);
        (w, h, tw)
    }

    /// Size plus the padding the text actually gets (larger than the
    /// spec's inside an ellipse, which has to grow to clear its text).
    fn size_pad(&self, id: NodeId, spec: Spec) -> (f32, f32, f32, f32, f32) {
        let spec = self.restyle(spec);
        let n = self.doc.get(id);
        let shown = if n.text.is_empty() { " " } else { n.text.as_str() };
        let (tw, lines) = self.m.measure(shown, spec.level, spec.max_text);
        let tw = tw.max(if n.text.is_empty() { 120.0_f32.min(spec.max_text) } else { 0.0 }).ceil();
        let mut w = tw + 2.0 * (spec.pad_x + RING);
        if n.folded && !n.children.is_empty() {
            w += BADGE_W;
        }
        if !n.note.is_empty() {
            w += NOTE_W;
        }
        if !n.refs.is_empty() {
            w += NOTE_W;
        }
        let h = lines.max(1) as f32 * spec.level.line_height() + 2.0 * (spec.pad_y + RING);
        if spec.style == Style::Dot {
            // Dot on top, label below: the top padding holds the dot.
            let text_h = lines.max(1) as f32 * spec.level.line_height();
            let w = w.max(spec.pad_y + 2.0 * RING);
            return (w, spec.pad_y + text_h + 2.0 * RING + 2.0, tw, spec.pad_x, spec.pad_y);
        }
        if spec.style == Style::Ellipse {
            // An ellipse through the corners of the text box is sqrt(2) times
            // its size; a little less keeps bubbles compact, since text rarely
            // fills the box corners.
            let (ew, eh) = ((w * 1.28).ceil(), (h * 1.4).ceil());
            let content = w - 2.0 * (spec.pad_x + RING);
            let text_h = h - 2.0 * (spec.pad_y + RING);
            return (ew, eh, tw, (ew - content) / 2.0 - RING, (eh - text_h) / 2.0 - RING);
        }
        (w, h, tw, spec.pad_x, spec.pad_y)
    }

    #[allow(clippy::too_many_arguments)]
    fn placed(&self, id: NodeId, x: f32, y: f32, spec: Spec, depth: usize, side: Side, flow: Flow, align: Align) -> Placed {
        let (w, h, text_w, pad_x, pad_y) = self.size_pad(id, spec);
        let spec = self.restyle(spec);
        Placed {
            id,
            x,
            y,
            w,
            h,
            text_w,
            depth,
            side,
            flow,
            color: color_of(self.doc, id),
            level: spec.level,
            style: spec.style,
            align,
            pad_x,
            pad_y,
            badge_before: align == Align::Right,
            strong: false,
        }
    }

    /// Height of possibly multi-paragraph text wrapped at `w`.
    fn block_h(&self, text: &str, level: Level, w: f32) -> f32 {
        text.split('\n').map(|line| self.m.measure(if line.is_empty() { " " } else { line }, level, w).1 as f32 * level.line_height()).sum()
    }

    fn text_block(&self, x: f32, y: f32, w: f32, text: &str, level: Level, muted: bool) -> TextBlock {
        TextBlock { x, y, w, h: self.block_h(text, level, w), text: text.to_string(), level, strong: false, muted }
    }

    /// Field values in column order, then any others, joined for display.
    fn fields_line(&self, id: NodeId) -> Option<String> {
        let f = &self.doc.get(id).fields;
        if f.is_empty() {
            return None;
        }
        let mut parts: Vec<String> = self.doc.columns.iter().filter_map(|c| f.get(c).cloned()).collect();
        parts.extend(f.iter().filter(|(k, _)| !self.doc.columns.contains(k)).map(|(_, v)| v.clone()));
        Some(parts.join(" · "))
    }

    // ---- indented lists (timeline, fishbone, board, matrix) ----------------

    const LIST_INDENT: f32 = 16.0;
    const LIST_GAP: f32 = 2.0;

    /// Height of `id` and its visible descendants drawn as an indented list.
    fn list_h(&self, id: NodeId, max: f32) -> f32 {
        let spec = Spec::plain(2).max(max);
        let mut h = self.size(id, spec).1;
        for c in self.kids(id) {
            h += Self::LIST_GAP + self.list_h(*c, max - Self::LIST_INDENT);
        }
        h
    }

    fn list_w(&self, id: NodeId, max: f32) -> f32 {
        let spec = Spec::plain(2).max(max);
        let mut w = self.size(id, spec).0;
        for c in self.kids(id) {
            w = w.max(Self::LIST_INDENT + self.list_w(*c, max - Self::LIST_INDENT));
        }
        w
    }

    /// Place `id` at (x, y) with its descendants indented below. Returns the
    /// height used. `align` Right right-aligns rows against `x` (fishbone).
    fn list_place(&self, id: NodeId, x: f32, y: f32, max: f32, depth: usize, align: Align, out: &mut Layout) -> f32 {
        let spec = Spec::plain(2).max(max);
        let (w, h, _) = self.size(id, spec);
        let nx = if align == Align::Right { x - w } else { x };
        out.push(self.placed(id, nx, y, spec, depth, Side::Right, Flow::Right, align));
        let mut cy = y + h;
        for c in self.kids(id) {
            cy += Self::LIST_GAP;
            let cx = if align == Align::Right { x - Self::LIST_INDENT } else { x + Self::LIST_INDENT };
            cy += self.list_place(*c, cx, cy, max - Self::LIST_INDENT, depth + 1, align, out);
        }
        cy - y
    }
}

pub fn layout(doc: &Doc, m: &dyn Measure) -> Layout {
    let mut cx = Ctx { doc, m, heights: HashMap::new() };
    let mut out = match doc.layout {
        LayoutKind::Balanced | LayoutKind::RightTree => mind_map(&mut cx),
        LayoutKind::OrgChart => org_chart(&mut cx),
        LayoutKind::Timeline => timeline(&mut cx),
        LayoutKind::Fishbone => fishbone(&mut cx),
        LayoutKind::Board => board(&mut cx),
        LayoutKind::Matrix => matrix(&mut cx),
        LayoutKind::Document => document(&mut cx),
        LayoutKind::TreeTable => tree_table(&mut cx),
        LayoutKind::Bracket => bracket(&mut cx),
        LayoutKind::Radial => radial(&mut cx),
        LayoutKind::Sentence => sentence(&mut cx),
        LayoutKind::Graph => graph(&mut cx),
    };
    add_links(doc, &mut out);
    out
}

// ---- mind map / logic chart ----------------------------------------------------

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
    fn mm_subtree_h(&mut self, id: NodeId, depth: usize) -> f32 {
        if let Some(h) = self.heights.get(&id) {
            return *h;
        }
        let (_, h, _) = self.size(id, Spec::plain(depth));
        let kids = self.kids(id);
        let mut ch = 0.0;
        for (i, c) in kids.iter().enumerate() {
            if i > 0 {
                ch += v_gap(depth + 1);
            }
            ch += self.mm_subtree_h(*c, depth + 1);
        }
        let t = h.max(ch);
        self.heights.insert(id, t);
        t
    }

    fn mm_place(&mut self, id: NodeId, depth: usize, anchor_x: f32, top: f32, side: Side, out: &mut Layout) {
        let spec = Spec::plain(depth);
        let (w, h, _) = self.size(id, spec);
        let total = self.mm_subtree_h(id, depth);
        let y = top + (total - h) / 2.0;
        let x = if side == Side::Left { anchor_x - w } else { anchor_x };
        let (flow, align) = if side == Side::Left { (Flow::Left, Align::Right) } else { (Flow::Right, Align::Left) };
        out.push(self.placed(id, x, y, spec, depth, side, flow, align));
        let kids = self.kids(id);
        let mut ch = 0.0;
        for (i, c) in kids.iter().enumerate() {
            if i > 0 {
                ch += v_gap(depth + 1);
            }
            ch += self.mm_subtree_h(*c, depth + 1);
        }
        let mut cy = top + (total - ch) / 2.0;
        let child_anchor = if side == Side::Left { x - h_gap(depth) } else { x + w + h_gap(depth) };
        let ay = out.get(id).map(|p| p.anchor_y()).unwrap_or(y + h / 2.0);
        let from = if side == Side::Left { (x, ay) } else { (x + w, ay) };
        for c in kids {
            let st = self.mm_subtree_h(*c, depth + 1);
            self.mm_place(*c, depth + 1, child_anchor, cy, side, out);
            let p = out.get(*c).unwrap().clone();
            let to = if side == Side::Left { (p.x + p.w, p.anchor_y()) } else { (p.x, p.anchor_y()) };
            out.edges.push(Edge { pts: vec![from, to], shape: EdgeShape::HCurve, color: p.color, width: 1.5 });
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
        if diff <= best.0 {
            best = (diff, k);
        }
        if k < heights.len() {
            acc += heights[k];
        }
    }
    best.1.max(heights.len().min(1))
}

fn mind_map(cx: &mut Ctx) -> Layout {
    let doc = cx.doc;
    let mut out = Layout::default();
    let root = doc.root;
    let spec = Spec::plain(0);
    let (rw, rh, _) = cx.size(root, spec);
    let rx = -rw / 2.0;
    let ry = -rh / 2.0;
    out.push(cx.placed(root, rx, ry, spec, 0, Side::Root, Flow::Right, Align::Center));
    let root_y = out.get(root).map(|p| p.anchor_y()).unwrap_or(0.0);

    let kids: Vec<NodeId> = cx.kids(root).to_vec();
    let heights: Vec<f32> = kids.iter().map(|k| cx.mm_subtree_h(*k, 1)).collect();
    let k = match doc.layout {
        LayoutKind::Balanced => balance_split(&heights),
        _ => kids.len(),
    };
    let right = &kids[..k];
    // Left side runs bottom-to-top so the reading order goes clockwise.
    let left: Vec<NodeId> = kids[k..].iter().rev().copied().collect();

    for (side, list) in [(Side::Right, right.to_vec()), (Side::Left, left)] {
        let total: f32 = list.iter().map(|c| cx.mm_subtree_h(*c, 1)).sum::<f32>() + v_gap(1) * list.len().saturating_sub(1) as f32;
        let mut top = -total / 2.0;
        let (anchor, from) = match side {
            Side::Right => (rx + rw + h_gap(0), (rx + rw, root_y)),
            _ => (rx - h_gap(0), (rx, root_y)),
        };
        for c in list {
            let st = cx.mm_subtree_h(c, 1);
            cx.mm_place(c, 1, anchor, top, side, &mut out);
            let p = out.get(c).unwrap().clone();
            let to = if side == Side::Left { (p.x + p.w, p.anchor_y()) } else { (p.x, p.anchor_y()) };
            out.edges.push(Edge { pts: vec![from, to], shape: EdgeShape::HCurve, color: p.color, width: 3.0 });
            top += st + v_gap(1);
        }
    }
    out
}

// ---- org chart ---------------------------------------------------------------------

const ORG_HGAP: f32 = 24.0;
const ORG_VGAP: f32 = 44.0;
const ORG_STACK_INDENT: f32 = 20.0;

fn org_spec(depth: usize) -> Spec {
    let s = Spec::plain(depth).styled(Style::Boxed, 10.0, 5.0);
    if depth == 0 {
        s.max(260.0)
    } else {
        s.max(170.0)
    }
}

impl<'a> Ctx<'a> {
    /// Leaf children below the first level are stacked vertically to keep
    /// wide organisations readable.
    fn org_stacked(&self, id: NodeId, depth: usize) -> bool {
        let kids = self.kids(id);
        depth >= 1 && !kids.is_empty() && kids.iter().all(|c| self.kids(*c).is_empty())
    }

    fn org_w(&self, id: NodeId, depth: usize, memo: &mut HashMap<NodeId, f32>) -> f32 {
        if let Some(w) = memo.get(&id) {
            return *w;
        }
        let (w, _, _) = self.size(id, org_spec(depth));
        let kids = self.kids(id);
        let total = if kids.is_empty() {
            w
        } else if self.org_stacked(id, depth) {
            let mut cw: f32 = 0.0;
            for c in kids {
                cw = cw.max(self.size(*c, org_spec(depth + 1)).0);
            }
            w.max(ORG_STACK_INDENT + cw)
        } else {
            let sum: f32 = kids.iter().map(|c| self.org_w(*c, depth + 1, memo)).sum::<f32>() + ORG_HGAP * (kids.len() - 1) as f32;
            w.max(sum)
        };
        memo.insert(id, total);
        total
    }

    fn org_place(&self, id: NodeId, depth: usize, left: f32, y: f32, rows: &[f32], memo: &mut HashMap<NodeId, f32>, out: &mut Layout) {
        let spec = org_spec(depth);
        let sw = self.org_w(id, depth, memo);
        let (w, h, _) = self.size(id, spec);
        let stacked = self.org_stacked(id, depth);
        let x = if stacked { left } else { left + (sw - w) / 2.0 };
        let flow = if stacked { Flow::Right } else { Flow::Down };
        out.push(self.placed(id, x, y, spec, depth, if depth == 0 { Side::Root } else { Side::Right }, flow, Align::Center));
        let kids = self.kids(id);
        if kids.is_empty() {
            return;
        }
        if stacked {
            let mut cy = y + h + 12.0;
            let stem_x = x + 10.0;
            let mut last = cy;
            for c in kids {
                let cs = org_spec(depth + 1);
                let (_, ch, _) = self.size(*c, cs);
                let mut p = self.placed(*c, x + ORG_STACK_INDENT, cy, cs, depth + 1, Side::Right, Flow::Right, Align::Left);
                p.badge_before = false;
                let color = p.color;
                out.push(p);
                out.edges.push(Edge { pts: vec![(stem_x, cy + ch / 2.0), (x + ORG_STACK_INDENT, cy + ch / 2.0)], shape: EdgeShape::Poly, color, width: 1.5 });
                last = cy + ch / 2.0;
                cy += ch + 8.0;
            }
            let color = color_of(self.doc, kids[0]);
            out.edges.push(Edge { pts: vec![(stem_x, y + h), (stem_x, last)], shape: EdgeShape::Poly, color, width: 1.5 });
            return;
        }
        let row_h = rows.get(depth).copied().unwrap_or(h);
        let child_y = y + row_h + ORG_VGAP;
        let mid = y + row_h + ORG_VGAP / 2.0;
        let mut cl = left + (sw - (kids.iter().map(|c| self.org_w(*c, depth + 1, memo)).sum::<f32>() + ORG_HGAP * (kids.len() - 1) as f32)) / 2.0;
        for c in kids {
            let cw = self.org_w(*c, depth + 1, memo);
            self.org_place(*c, depth + 1, cl, child_y, rows, memo, out);
            let p = out.get(*c).unwrap().clone();
            let width = if depth == 0 { 2.0 } else { 1.5 };
            out.edges.push(Edge { pts: vec![(x + w / 2.0, y + h), (x + w / 2.0, mid), (p.cx(), mid), (p.cx(), p.y)], shape: EdgeShape::Poly, color: p.color, width });
            cl += cw + ORG_HGAP;
        }
    }
}

fn org_chart(cx: &mut Ctx) -> Layout {
    let doc = cx.doc;
    let mut out = Layout::default();
    // Row heights per depth so boxes on the same level line up.
    let mut rows: Vec<f32> = vec![];
    for id in doc.visible() {
        let d = doc.depth(id);
        let h = cx.size(id, org_spec(d)).1;
        if rows.len() <= d {
            rows.resize(d + 1, 0.0);
        }
        rows[d] = rows[d].max(h);
    }
    let mut memo = HashMap::new();
    let w = cx.org_w(doc.root, 0, &mut memo);
    cx.org_place(doc.root, 0, -w / 2.0, 0.0, &rows, &mut memo, &mut out);
    out
}

// ---- timeline ------------------------------------------------------------------------

fn timeline(cx: &mut Ctx) -> Layout {
    let doc = cx.doc;
    let mut out = Layout::default();
    let root = doc.root;
    let rs = Spec::plain(0).max(260.0);
    let (rw, rh, _) = cx.size(root, rs);
    out.push(cx.placed(root, -rw, -rh / 2.0, rs, 0, Side::Root, Flow::Down, Align::Right));
    let axis_y = 0.0;
    let mut x = 40.0;
    let item_max = 220.0;
    let kids: Vec<NodeId> = cx.kids(root).to_vec();
    for (i, k) in kids.iter().enumerate() {
        let ms = Spec::plain(1).styled(Style::Marker, 10.0, 3.0).max(200.0);
        let (mw, mh, _) = cx.size(*k, ms);
        let mut p = cx.placed(*k, x, axis_y - mh / 2.0, ms, 1, Side::Right, Flow::Right, Align::Left);
        p.badge_before = false;
        let color = p.color;
        out.push(p);
        let items: Vec<NodeId> = cx.kids(*k).to_vec();
        let list_h: f32 = items.iter().map(|c| cx.list_h(*c, item_max)).sum::<f32>() + 6.0 * items.len().saturating_sub(1) as f32;
        let list_w: f32 = items.iter().map(|c| cx.list_w(*c, item_max)).fold(0.0, f32::max);
        let above = i % 2 == 0;
        let stem_x = x + 12.0;
        let gap = 22.0;
        let mut y = if above { axis_y - mh / 2.0 - gap - list_h } else { axis_y + mh / 2.0 + gap };
        let mut ticks = vec![];
        for c in &items {
            let h = cx.list_place(*c, stem_x + 14.0, y, item_max, 2, Align::Left, &mut out);
            let p = out.get(*c).unwrap();
            ticks.push(p.cy());
            out.edges.push(Edge { pts: vec![(stem_x, p.cy()), (p.x, p.cy())], shape: EdgeShape::Poly, color, width: 1.5 });
            y += h + 6.0;
        }
        if let (Some(first), Some(last)) = (ticks.first(), ticks.last()) {
            let (a, b) = if above { (axis_y - mh / 2.0, *first) } else { (axis_y + mh / 2.0, *last) };
            out.edges.push(Edge { pts: vec![(stem_x, a), (stem_x, b)], shape: EdgeShape::Poly, color, width: 1.5 });
        }
        x += mw.max(14.0 + list_w + 12.0) + 36.0;
    }
    out.edges.insert(0, Edge { pts: vec![(12.0, axis_y), (x.max(120.0), axis_y)], shape: EdgeShape::Poly, color: None, width: 2.0 });
    out
}

// ---- fishbone ------------------------------------------------------------------------

fn fishbone(cx: &mut Ctx) -> Layout {
    let doc = cx.doc;
    let mut out = Layout::default();
    let root = doc.root;
    let hs = Spec::plain(0).styled(Style::Boxed, 12.0, 6.0).max(220.0).level(Level::Branch);
    let (_, hh, _) = cx.size(root, hs);
    out.push(cx.placed(root, 0.0, -hh / 2.0, hs, 0, Side::Root, Flow::Down, Align::Left));
    let spine_y = 0.0;
    let row_max = 200.0;
    let kids: Vec<NodeId> = cx.kids(root).to_vec();
    // Bone geometry per category.
    struct Bone {
        id: NodeId,
        h: f32,
        dx: f32,
        reach: f32,
    }
    let bones: Vec<Bone> = kids
        .iter()
        .map(|k| {
            let rows: f32 = cx.kids(*k).iter().map(|c| cx.list_h(*c, row_max) + 6.0).sum();
            let h = (rows + 28.0).max(90.0);
            let dx = h * 0.55;
            let row_w = cx.kids(*k).iter().map(|c| cx.list_w(*c, row_max)).fold(0.0, f32::max);
            let label_w = cx.size(*k, Spec::plain(1).max(200.0)).0;
            Bone { id: *k, h, dx, reach: (dx + row_w + 14.0).max(label_w / 2.0 + dx) }
        })
        .collect();
    let mut sx = -36.0;
    let mut leftmost = sx;
    for pair in bones.chunks(2) {
        let reach = pair.iter().map(|b| b.reach).fold(0.0, f32::max);
        for (j, b) in pair.iter().enumerate() {
            let up = j == 0;
            let sign = if up { -1.0 } else { 1.0 };
            let end = (sx - b.dx, spine_y + sign * b.h);
            let ls = Spec::plain(1).max(200.0);
            let (lw, lh, _) = cx.size(b.id, ls);
            let ly = if up { end.1 - lh - 2.0 } else { end.1 + 2.0 };
            let mut p = cx.placed(b.id, end.0 - lw / 2.0, ly, ls, 1, Side::Right, Flow::Right, Align::Center);
            p.badge_before = false;
            let color = p.color;
            out.push(p);
            out.edges.push(Edge { pts: vec![(sx, spine_y), end], shape: EdgeShape::Poly, color, width: 2.0 });
            // Causes, in reading order top to bottom, between spine and label.
            let items: Vec<NodeId> = cx.kids(b.id).to_vec();
            let total: f32 = items.iter().map(|c| cx.list_h(*c, row_max) + 6.0).sum();
            let mut y = if up { spine_y - 14.0 - total } else { spine_y + 14.0 };
            for c in items {
                let h0 = cx.size(c, Spec::plain(2).max(row_max)).1;
                let d = (y + h0 / 2.0 - spine_y).abs();
                let xd = sx - b.dx * (d / b.h);
                let used = cx.list_place(c, xd - 10.0, y, row_max, 2, Align::Right, &mut out);
                let p = out.get(c).unwrap();
                out.edges.push(Edge { pts: vec![(p.x + p.w, p.cy()), (xd, p.cy())], shape: EdgeShape::Poly, color, width: 1.0 });
                y += used + 6.0;
            }
            leftmost = leftmost.min(sx - reach);
        }
        sx -= reach + 34.0;
    }
    out.edges.insert(0, Edge { pts: vec![(leftmost.min(-80.0), spine_y), (0.0, spine_y)], shape: EdgeShape::Poly, color: None, width: 3.0 });
    out
}

// ---- sentence diagram (Reed–Kellogg) -------------------------------------------------
//
// Words sit on horizontal lines. The root's children form the baseline:
// subject | verb | object, with a full bar before the verb, a half bar before
// a direct object and a backslash before a subject complement. Each word's
// other children hang below its line: modifiers on slants (word beside the
// slant), prepositions on a slant with their object on a horizontal, indirect
// objects on an empty slant and horizontal. A conjunction node forks its
// children onto parallel lines joined by a dashed line.

/// Slant depth for modifiers, and for prepositions and indirect objects.
const SL_MOD: f32 = 44.0;
const SL_PREP: f32 = 68.0;
/// Horizontal run per unit of slant depth.
const SLANT: f32 = 0.5;
/// Horizontal run of a compound fork's diverging and converging lines.
const FORK: f32 = 36.0;
const HANG_GAP: f32 = 14.0;

fn sentence(cx: &mut Ctx) -> Layout {
    let doc = cx.doc;
    let mut out = Layout::default();
    let root = doc.root;
    let mut x = 0.0;
    for (i, k) in cx.kids(root).to_vec().into_iter().enumerate() {
        if i > 0 {
            x = sl_separator(&mut out, doc.slot_role(k), x, 0.0);
        }
        x += sl_slot(cx, k, x, 0.0, Level::Branch, true, 1, &mut out).0;
    }
    // The sentence itself, above the diagram.
    let (min_x, min_y, _, _) = out.bounds();
    let rs = Spec::plain(0).level(Level::Branch).max(640.0);
    let (_, rh, _) = cx.size(root, rs);
    let p = cx.placed(root, min_x.min(0.0), min_y.min(-40.0) - rh - 28.0, rs, 0, Side::Root, Flow::Down, Align::Left);
    out.push(p);
    out
}

fn sl_line(out: &mut Layout, a: (f32, f32), b: (f32, f32), width: f32) {
    out.edges.push(Edge { pts: vec![a, b], shape: EdgeShape::Stroke, color: None, width });
}

/// Draw the divider before a word on a line and the line across the gap.
/// Returns where the word's own line starts.
fn sl_separator(out: &mut Layout, role: crate::doc::Role, x: f32, ly: f32) -> f32 {
    use crate::doc::Role;
    let bx = x + 12.0;
    match role {
        Role::Subject | Role::Verb => sl_line(out, (bx, ly - 30.0), (bx, ly + 14.0), 2.0),
        // Leans back toward the subject.
        Role::Complement => sl_line(out, (bx - 7.0, ly - 28.0), (bx + 7.0, ly), 2.0),
        _ => sl_line(out, (bx, ly - 28.0), (bx, ly), 2.0),
    }
    sl_line(out, (x, ly), (x + 24.0, ly), 2.0);
    x + 24.0
}

/// A word, or a compound of words, on a line at height `ly` starting at `x`.
/// Returns (width, depth below the line).
#[allow(clippy::too_many_arguments)]
fn sl_slot(cx: &Ctx, id: NodeId, x: f32, ly: f32, level: Level, center: bool, depth: usize, out: &mut Layout) -> (f32, f32) {
    if cx.doc.role_of(id) == crate::doc::Role::Conjunction && !cx.kids(id).is_empty() {
        sl_fork(cx, id, x, ly, level, center, depth, out)
    } else {
        sl_word(cx, id, x, ly, level, depth, out)
    }
}

fn sl_word(cx: &Ctx, id: NodeId, x: f32, ly: f32, level: Level, depth: usize, out: &mut Layout) -> (f32, f32) {
    use crate::doc::Role;
    let spec = Spec::plain(1).level(level).max(220.0);
    let (nw, nh, _) = cx.size(id, spec);
    let mut p = cx.placed(id, x + 6.0, ly - nh + 2.0, spec, depth, Side::Right, Flow::Down, Align::Left);
    p.badge_before = false;
    out.push(p);
    let width = if level == Level::Branch { 2.0 } else { 1.5 };
    let (cont, hang): (Vec<NodeId>, Vec<NodeId>) =
        cx.kids(id).iter().partition(|c| matches!(cx.doc.explicit_role(**c), Some(Role::Verb | Role::Object | Role::Complement)));
    let mut hx = x + 12.0;
    let mut below: f32 = 0.0;
    for h in hang {
        let (w, d) = sl_hang(cx, h, hx, ly, depth + 1, out);
        hx += w + HANG_GAP;
        below = below.max(d);
    }
    let len = (nw + 12.0).max(hx - x - HANG_GAP + 10.0).max(48.0);
    sl_line(out, (x, ly), (x + len, ly), width);
    let mut w = len;
    // Objects and complements set on a word continue its line (compound predicates).
    for c in cont {
        let nx = sl_separator(out, cx.doc.slot_role(c), x + w, ly);
        let (cw, cb) = sl_slot(cx, c, nx, ly, level, true, depth + 1, out);
        w = nx - x + cw;
        below = below.max(cb);
    }
    (w, below)
}

/// Move everything placed since (`n0`, `e0`) down by `dy`.
fn sl_shift(out: &mut Layout, n0: usize, e0: usize, dy: f32) {
    for n in &mut out.nodes[n0..] {
        n.y += dy;
    }
    for e in &mut out.edges[e0..] {
        for p in &mut e.pts {
            p.1 += dy;
        }
    }
}

/// A compound: the children of a conjunction on parallel lines that split
/// from and rejoin the line at `ly`, with the conjunction on a dashed line.
#[allow(clippy::too_many_arguments)]
fn sl_fork(cx: &Ctx, id: NodeId, x: f32, ly: f32, level: Level, center: bool, depth: usize, out: &mut Layout) -> (f32, f32) {
    let parts: Vec<NodeId> = cx.kids(id).to_vec();
    let cs = Spec::plain(2).level(Level::Leaf).max(160.0);
    let (cw, ch, _) = cx.size(id, cs);
    let (n0, e0) = (out.nodes.len(), out.edges.len());
    let mut ys = vec![];
    let mut ws = vec![];
    let mut bs = vec![];
    let mut y = ly;
    for (i, p) in parts.iter().enumerate() {
        if i > 0 {
            let th = cx.size(*p, Spec::plain(1).level(level).max(220.0)).1;
            y += bs[i - 1] + th + 14.0 + if i == 1 { ch + 4.0 } else { 0.0 };
        }
        let (w, b) = sl_slot(cx, *p, x + FORK, y, level, false, depth + 1, out);
        ys.push(y);
        ws.push(w);
        bs.push(b.max(6.0));
    }
    let dy = if center { -(ys[ys.len() - 1] - ys[0]) / 2.0 } else { 0.0 };
    sl_shift(out, n0, e0, dy);
    for y in &mut ys {
        *y += dy;
    }
    let wmax = ws.iter().copied().fold(0.0, f32::max);
    let width = if level == Level::Branch { 2.0 } else { 1.5 };
    let end = x + FORK + wmax;
    for (y, w) in ys.iter().zip(&ws) {
        sl_line(out, (x, ly), (x + FORK, *y), width);
        if *w < wmax {
            sl_line(out, (x + FORK + w, *y), (end, *y), width);
        }
        sl_line(out, (end, *y), (end + FORK, ly), width);
    }
    // Dashed line between the first and last branch where they rejoin, with
    // the conjunction to its left in the space under the first branch.
    let xc = end + 10.0;
    let at = |y: f32| y + (ly - y) * (10.0 / FORK);
    out.edges.push(Edge { pts: vec![(xc, at(ys[0])), (xc, at(ys[ys.len() - 1]))], shape: EdgeShape::Dashed, color: None, width: 1.5 });
    let mut p = cx.placed(id, xc - 6.0 - cw, ys[0] + bs[0] + 4.0, cs, depth, Side::Right, Flow::Right, Align::Right);
    p.badge_before = true;
    out.push(p);
    let below = (ys[ys.len() - 1] + bs[bs.len() - 1] - ly).max(0.0);
    (2.0 * FORK + wmax, below)
}

/// A word hanging below a line from (`ax`, `ay`). Returns (width, depth).
fn sl_hang(cx: &Ctx, id: NodeId, ax: f32, ay: f32, depth: usize, out: &mut Layout) -> (f32, f32) {
    use crate::doc::Role;
    let ls = Spec::plain(2).level(Level::Leaf).max(180.0);
    // A word written beside its slant, from just under the line, clear of
    // the slant at its lowest point. Returns (right edge, bottom) relative
    // to the attach point.
    let (lw, lh, _) = cx.size(id, ls);
    let label = |out: &mut Layout| -> (f32, f32) {
        let lx = ax + SLANT * (4.0 + lh) + 2.0;
        let mut p = cx.placed(id, lx, ay + 4.0, ls, depth, Side::Right, Flow::Down, Align::Left);
        p.badge_before = false;
        out.push(p);
        (lx + lw - ax, 4.0 + lh)
    };
    match cx.doc.role_of(id) {
        Role::Preposition => {
            let objs = cx.kids(id).to_vec();
            // Deep enough that the object's text starts below the preposition.
            let obj_h = objs.first().map(|o| cx.size(*o, Spec::plain(2).level(Level::Leaf).max(220.0)).1).unwrap_or(0.0);
            let d = SL_PREP.max(4.0 + lh + 4.0 + obj_h);
            let dx = d * SLANT;
            sl_line(out, (ax, ay), (ax + dx, ay + d), 1.5);
            let (lr, _) = label(out);
            let mut x = ax + dx;
            let mut below: f32 = 0.0;
            if objs.is_empty() {
                sl_line(out, (x, ay + d), (x + 60.0, ay + d), 1.5);
                x += 60.0;
            }
            for o in objs {
                let (w, b) = sl_slot(cx, o, x, ay + d, Level::Leaf, false, depth + 1, out);
                x += w;
                below = below.max(b);
            }
            ((x - ax).max(lr), d + below)
        }
        Role::Indirect => {
            let dx = SL_PREP * SLANT;
            sl_line(out, (ax, ay), (ax + dx, ay + SL_PREP), 1.5);
            let (w, b) = sl_word(cx, id, ax + dx, ay + SL_PREP, Level::Leaf, depth, out);
            (dx + w, SL_PREP + b)
        }
        Role::Conjunction if !cx.kids(id).is_empty() => {
            // Compound modifiers: slants side by side, joined near their feet.
            let mut x = ax;
            let mut h: f32 = SL_MOD;
            let mut feet = vec![];
            for p in cx.kids(id).to_vec() {
                let (w, d) = sl_hang(cx, p, x, ay, depth + 1, out);
                feet.push(x + SLANT * (SL_MOD - 6.0));
                x += w + HANG_GAP;
                h = h.max(d);
            }
            let fy = ay + SL_MOD - 6.0;
            let (first, last) = (feet[0], feet[feet.len() - 1]);
            out.edges.push(Edge { pts: vec![(first, fy), (last, fy)], shape: EdgeShape::Dashed, color: None, width: 1.5 });
            let (cw, ch, _) = cx.size(id, ls);
            let cy = ay + h.max(SL_MOD) + 4.0;
            let mut p = cx.placed(id, (first + last) / 2.0 - cw / 2.0, cy, ls, depth, Side::Right, Flow::Down, Align::Center);
            p.badge_before = false;
            out.push(p);
            (x - HANG_GAP - ax, cy + ch - ay)
        }
        _ => {
            let kids = cx.kids(id).to_vec();
            // With words hanging below it, the slant reaches past its own label.
            let d = if kids.is_empty() { SL_MOD } else { SL_MOD.max(4.0 + lh + 6.0) };
            let dx = d * SLANT;
            sl_line(out, (ax, ay), (ax + dx, ay + d), 1.5);
            let (lr, lb) = label(out);
            if kids.is_empty() {
                return (lr.max(dx), lb.max(d));
            }
            // Words modifying this one hang from a short ledge at the slant's foot.
            let fy = ay + d;
            let mut x = ax + dx + 10.0;
            let mut last = x;
            let mut below: f32 = 0.0;
            for k in kids {
                last = x;
                let (w, kd) = sl_hang(cx, k, x, fy, depth + 1, out);
                x += w + HANG_GAP;
                below = below.max(kd);
            }
            sl_line(out, (ax + dx, fy), (last + 12.0, fy), 1.5);
            (lr.max(x - HANG_GAP - ax), d + below)
        }
    }
}

// ---- board --------------------------------------------------------------------------

const COL_W: f32 = 272.0;
const COL_GAP: f32 = 16.0;

fn board(cx: &mut Ctx) -> Layout {
    let doc = cx.doc;
    let mut out = Layout::default();
    let root = doc.root;
    let rs = Spec::plain(0).max(560.0);
    let (_, rh, _) = cx.size(root, rs);
    out.push(cx.placed(root, 0.0, 0.0, rs, 0, Side::Root, Flow::Down, Align::Left));
    let top = rh + 20.0;
    let kids: Vec<NodeId> = cx.kids(root).to_vec();
    let mut col_frames = vec![];
    let mut tallest: f32 = 140.0;
    for (i, k) in kids.iter().enumerate() {
        let x = i as f32 * (COL_W + COL_GAP);
        let hs = Spec::plain(1).max(COL_W - 28.0);
        let mut hp = cx.placed(*k, x + 8.0, top + 8.0, hs, 1, Side::Right, Flow::Right, Align::Left);
        hp.badge_before = false;
        let color = hp.color;
        let mut y = hp.y + hp.h + 8.0;
        out.push(hp);
        for c in cx.kids(*k).to_vec() {
            let card_y = y;
            let mut h = cx.list_place(c, x + 16.0, card_y + 8.0, COL_W - 44.0, 2, Align::Left, &mut out);
            if let Some(line) = cx.fields_line(c) {
                let t = cx.text_block(x + 16.0 + RING + PAD_X, card_y + 8.0 + h + 2.0, COL_W - 56.0, &line, Level::Small, true);
                h += t.h + 4.0;
                out.texts.push(t);
            }
            let ch = h + 16.0;
            out.frames.push(Frame { x: x + 8.0, y: card_y, w: COL_W - 16.0, h: ch, kind: FrameKind::Card, color });
            y += ch + 8.0;
        }
        tallest = tallest.max(y - top);
        col_frames.push(Frame { x, y: top, w: COL_W, h: 0.0, kind: FrameKind::Column, color });
    }
    for mut f in col_frames.into_iter().rev() {
        f.h = tallest + 4.0;
        out.frames.insert(0, f);
    }
    out
}

// ---- matrix -------------------------------------------------------------------------

const CELL_W: f32 = 320.0;
const CELL_GAP: f32 = 12.0;

fn matrix(cx: &mut Ctx) -> Layout {
    let doc = cx.doc;
    let mut out = Layout::default();
    let root = doc.root;
    let rs = Spec::plain(0).max(560.0);
    let (_, rh, _) = cx.size(root, rs);
    out.push(cx.placed(root, 0.0, 0.0, rs, 0, Side::Root, Flow::Down, Align::Left));
    let kids: Vec<NodeId> = cx.kids(root).to_vec();
    let cols = if kids.len() <= 4 { 2 } else { (kids.len() as f32).sqrt().ceil() as usize };
    let top = rh + 20.0;
    // Content height per cell, then the tallest per row.
    let content = |cx: &Ctx, k: NodeId| -> f32 {
        let hs = Spec::plain(1).max(CELL_W - 32.0);
        let mut h = cx.size(k, hs).1 + 8.0;
        for c in cx.kids(k) {
            h += cx.list_h(*c, CELL_W - 48.0) + 4.0;
        }
        h + 24.0
    };
    let rows = kids.len().div_ceil(cols);
    let mut row_h = vec![120.0_f32; rows];
    for (i, k) in kids.iter().enumerate() {
        row_h[i / cols] = row_h[i / cols].max(content(cx, *k));
    }
    let mut y = top;
    for r in 0..rows {
        for c in 0..cols {
            let i = r * cols + c;
            let Some(k) = kids.get(i) else { continue };
            let x = c as f32 * (CELL_W + CELL_GAP);
            let hs = Spec::plain(1).max(CELL_W - 32.0);
            let mut hp = cx.placed(*k, x + 12.0, y + 10.0, hs, 1, Side::Right, Flow::Right, Align::Left);
            hp.badge_before = false;
            let color = hp.color;
            let mut cy = hp.y + hp.h + 8.0;
            out.push(hp);
            for ch in cx.kids(*k).to_vec() {
                cy += cx.list_place(ch, x + 16.0, cy, CELL_W - 48.0, 2, Align::Left, &mut out) + 4.0;
            }
            out.frames.push(Frame { x, y, w: CELL_W, h: row_h[r], kind: FrameKind::Card, color });
        }
        y += row_h[r] + CELL_GAP;
    }
    out
}

// ---- outline document -------------------------------------------------------------------

const DOC_W: f32 = 640.0;

fn document(cx: &mut Ctx) -> Layout {
    let doc = cx.doc;
    let mut out = Layout::default();
    let mut y = 0.0;
    for id in doc.visible() {
        let d = doc.depth(id);
        let (spec, x, gap, strong) = match d {
            0 => (Spec::plain(0).max(DOC_W), 0.0, 0.0, false),
            1 => (Spec::plain(1).max(DOC_W), 0.0, 22.0, false),
            2 => (Spec::plain(2).max(DOC_W).level(Level::Heading), 0.0, 12.0, false),
            _ => {
                let x = 20.0 + 20.0 * (d - 3) as f32;
                (Spec::plain(2).max(DOC_W - x), x, 2.0, false)
            }
        };
        y += gap;
        let mut p = cx.placed(id, x, y, spec, d, if d == 0 { Side::Root } else { Side::Right }, Flow::Right, Align::Left);
        p.strong = strong;
        p.badge_before = false;
        let h = p.h;
        out.push(p);
        if d >= 3 {
            out.texts.push(TextBlock { x: x - 12.0, y: y + RING + PAD_Y, w: 10.0, h: 20.0, text: "•".into(), level: Level::Leaf, strong: false, muted: true });
        }
        y += h;
        let note = &doc.get(id).note;
        if !note.is_empty() {
            let tx = x + RING + PAD_X;
            let t = cx.text_block(tx, y + 2.0, DOC_W - tx, note, Level::Leaf, false);
            y += t.h + 6.0;
            out.texts.push(t);
        }
        if d == 0 {
            y += 6.0;
        }
    }
    out
}

// ---- tree table -------------------------------------------------------------------------

const TITLE_COL_W: f32 = 380.0;
const FIELD_COL_W: f32 = 160.0;
const HEADER_H: f32 = 30.0;
const INDENT: f32 = 18.0;

fn tree_table(cx: &mut Ctx) -> Layout {
    let doc = cx.doc;
    let mut out = Layout::default();
    let total_w = TITLE_COL_W + FIELD_COL_W * doc.columns.len() as f32;
    out.frames.push(Frame { x: 0.0, y: 0.0, w: total_w, h: HEADER_H, kind: FrameKind::Column, color: None });
    for (i, name) in doc.columns.iter().enumerate() {
        let x = TITLE_COL_W + i as f32 * FIELD_COL_W;
        out.columns.push(Column { name: name.clone(), x, w: FIELD_COL_W });
        let mut t = cx.text_block(x + 10.0, 7.0, FIELD_COL_W - 20.0, name, Level::Small, true);
        t.strong = true;
        out.texts.push(t);
    }
    let mut y = HEADER_H;
    for id in doc.visible() {
        let d = doc.depth(id);
        let indent = 8.0 + INDENT * d as f32;
        let spec = Spec::plain(2).max(TITLE_COL_W - indent - 24.0).level(if d <= 1 { Level::Heading } else { Level::Leaf });
        let mut p = cx.placed(id, indent, y + 4.0, spec, d, if d == 0 { Side::Root } else { Side::Right }, Flow::Right, Align::Left);
        p.badge_before = false;
        let mut row_h = p.h + 8.0;
        let fields = &doc.get(id).fields;
        for (i, name) in doc.columns.iter().enumerate() {
            if let Some(v) = fields.get(name) {
                let x = TITLE_COL_W + i as f32 * FIELD_COL_W + 10.0;
                let t = cx.text_block(x, y + 4.0 + RING + PAD_Y, FIELD_COL_W - 20.0, v, Level::Leaf, false);
                row_h = row_h.max(t.h + 2.0 * (RING + PAD_Y) + 8.0);
                out.texts.push(t);
            }
        }
        out.push(p);
        out.rows.insert(id, (y, row_h));
        y += row_h;
        out.frames.push(Frame { x: 0.0, y: y - 0.5, w: total_w, h: 1.0, kind: FrameKind::Rule, color: None });
    }
    out
}

// ---- bracket ----------------------------------------------------------------------------

const ROUND_GAP: f32 = 48.0;

fn bracket_spec(depth: usize) -> Spec {
    let s = Spec::plain(depth).styled(Style::Boxed, 10.0, 4.0);
    if depth == 0 {
        s.max(220.0).level(Level::Branch)
    } else {
        s.max(180.0).level(Level::Leaf)
    }
}

impl<'a> Ctx<'a> {
    fn br_h(&mut self, id: NodeId, depth: usize, memo: &mut HashMap<NodeId, f32>) -> f32 {
        if let Some(h) = memo.get(&id) {
            return *h;
        }
        let h = self.size(id, bracket_spec(depth)).1;
        let kids = self.kids(id).to_vec();
        let ch: f32 = kids.iter().map(|c| self.br_h(*c, depth + 1, memo)).sum::<f32>() + 12.0 * kids.len().saturating_sub(1) as f32;
        let t = h.max(ch);
        memo.insert(id, t);
        t
    }

    #[allow(clippy::too_many_arguments)]
    fn br_place(&mut self, id: NodeId, depth: usize, top: f32, side: Side, cols: &[(f32, f32)], memo: &mut HashMap<NodeId, f32>, out: &mut Layout) {
        let spec = bracket_spec(depth);
        let total = self.br_h(id, depth, memo);
        let (_, h, _) = self.size(id, spec);
        let (cx0, cw) = cols[depth];
        let y = top + (total - h) / 2.0;
        let mut p = self.placed(id, cx0, y, spec, depth, side, if side == Side::Left { Flow::Left } else { Flow::Right }, Align::Center);
        p.w = cw; // every box in a round has the round's width
        p.badge_before = side == Side::Left;
        out.push(p.clone());
        let kids = self.kids(id).to_vec();
        let ch: f32 = kids.iter().map(|c| self.br_h(*c, depth + 1, memo)).sum::<f32>() + 12.0 * kids.len().saturating_sub(1) as f32;
        let mut ct = top + (total - ch) / 2.0;
        for c in kids {
            let st = self.br_h(c, depth + 1, memo);
            self.br_place(c, depth + 1, ct, side, cols, memo, out);
            let q = out.get(c).unwrap().clone();
            let (from_x, to_x) = if side == Side::Left { (q.x + q.w, p.x) } else { (q.x, p.x + p.w) };
            let mid = (from_x + to_x) / 2.0;
            out.edges.push(Edge { pts: vec![(from_x, q.cy()), (mid, q.cy()), (mid, p.cy()), (to_x, p.cy())], shape: EdgeShape::Poly, color: q.color, width: 1.5 });
            ct += st + 12.0;
        }
    }
}

fn bracket(cx: &mut Ctx) -> Layout {
    let doc = cx.doc;
    let mut out = Layout::default();
    let root = doc.root;
    let kids: Vec<NodeId> = cx.kids(root).to_vec();
    let mut memo = HashMap::new();
    let heights: Vec<f32> = kids.iter().map(|k| cx.br_h(*k, 1, &mut memo)).collect();
    let k = balance_split(&heights);
    let right: Vec<NodeId> = kids[..k].to_vec();
    let left: Vec<NodeId> = kids[k..].iter().rev().copied().collect();
    // Round widths per depth and side.
    let mut widths: [Vec<f32>; 2] = [vec![], vec![]];
    for (si, list) in [&right, &left].iter().enumerate() {
        let mut stack: Vec<(NodeId, usize)> = list.iter().map(|n| (*n, 1)).collect();
        while let Some((n, d)) = stack.pop() {
            let w = cx.size(n, bracket_spec(d)).0;
            if widths[si].len() <= d {
                widths[si].resize(d + 1, 0.0);
            }
            widths[si][d] = widths[si][d].max(w);
            stack.extend(cx.kids(n).iter().map(|c| (*c, d + 1)));
        }
    }
    let rs = bracket_spec(0);
    let (rw, rh, _) = cx.size(root, rs);
    let mut rp = cx.placed(root, -rw / 2.0, -rh / 2.0, rs, 0, Side::Root, Flow::Right, Align::Center);
    rp.strong = true;
    out.push(rp.clone());
    for (si, (side, list)) in [(Side::Right, right), (Side::Left, left)].into_iter().enumerate() {
        let mut cols = vec![(0.0, 0.0)];
        let mut edge = if side == Side::Right { rw / 2.0 } else { -rw / 2.0 };
        for d in 1..widths[si].len() {
            let w = widths[si][d];
            let x = if side == Side::Right { edge + ROUND_GAP } else { edge - ROUND_GAP - w };
            cols.push((x, w));
            edge = if side == Side::Right { x + w } else { x };
        }
        let total: f32 = list.iter().map(|c| cx.br_h(*c, 1, &mut memo)).sum::<f32>() + 24.0 * list.len().saturating_sub(1) as f32;
        let mut top = -total / 2.0;
        for c in list {
            let st = cx.br_h(c, 1, &mut memo);
            cx.br_place(c, 1, top, side, &cols, &mut memo, &mut out);
            let q = out.get(c).unwrap().clone();
            let (from_x, to_x) = if side == Side::Left { (q.x + q.w, rp.x) } else { (q.x, rp.x + rp.w) };
            let mid = (from_x + to_x) / 2.0;
            out.edges.push(Edge { pts: vec![(from_x, q.cy()), (mid, q.cy()), (mid, rp.cy()), (to_x, rp.cy())], shape: EdgeShape::Poly, color: q.color, width: 2.0 });
            top += st + 24.0;
        }
    }
    out
}

// ---- radial tree -------------------------------------------------------------------------

fn radial_spec(depth: usize) -> Spec {
    let s = Spec::plain(depth).styled(Style::Boxed, 8.0, 3.0);
    match depth {
        0 => s.max(220.0),
        1 => s.max(170.0),
        _ => s.max(150.0),
    }
}

fn radial(cx: &mut Ctx) -> Layout {
    let doc = cx.doc;
    let root = doc.root;
    // Leaves under each visible node decide how much of the circle it gets.
    fn leaves(cx: &Ctx, id: NodeId) -> f32 {
        let k = cx.kids(id);
        if k.is_empty() {
            1.0
        } else {
            k.iter().map(|c| leaves(cx, *c)).sum()
        }
    }
    let mut ring_w: Vec<f32> = vec![];
    for id in doc.visible() {
        let d = doc.depth(id);
        let (w, h, _) = cx.size(id, radial_spec(d));
        if ring_w.len() <= d {
            ring_w.resize(d + 1, 0.0);
        }
        ring_w[d] = ring_w[d].max(w.max(h));
    }
    let mut base = vec![0.0_f32; ring_w.len()];
    for d in 1..ring_w.len() {
        base[d] = base[d - 1] + ring_w[d - 1] / 2.0 + ring_w[d] / 2.0 + if d == 1 { 40.0 } else { 24.0 };
    }
    let mut scale = 1.0;
    let mut out = Layout::default();
    for _ in 0..24 {
        out = Layout::default();
        let mut stack: Vec<(NodeId, usize, f32, f32)> = vec![(root, 0, -std::f32::consts::FRAC_PI_2, std::f32::consts::TAU)];
        while let Some((id, d, start, span)) = stack.pop() {
            let spec = radial_spec(d);
            let (w, h, _) = cx.size(id, spec);
            let theta = start + span / 2.0;
            let r = base[d] * scale;
            let (px, py) = (r * theta.cos(), r * theta.sin());
            let mut p = cx.placed(id, px - w / 2.0, py - h / 2.0, spec, d, if d == 0 { Side::Root } else { Side::Right }, Flow::Right, Align::Center);
            p.badge_before = false;
            p.strong = d == 0;
            out.push(p);
            let kids = cx.kids(id).to_vec();
            let total: f32 = kids.iter().map(|c| leaves(cx, *c)).sum();
            let mut a = start;
            for c in kids {
                let s = span * leaves(cx, c) / total.max(1.0);
                stack.push((c, d + 1, a, s));
                a += s;
            }
        }
        let overlapping = out.nodes.iter().enumerate().any(|(i, a)| {
            out.nodes[i + 1..].iter().any(|b| a.x < b.x + b.w + 4.0 && b.x < a.x + a.w + 4.0 && a.y < b.y + b.h + 2.0 && b.y < a.y + a.h + 2.0)
        });
        if !overlapping {
            break;
        }
        scale *= 1.15;
    }
    // Straight spokes from parent to child, drawn under the boxes.
    for n in out.nodes.clone() {
        if let Some(parent) = doc.get(n.id).parent {
            if let Some(p) = out.get(parent) {
                let width = if p.depth == 0 { 2.0 } else { 1.5 };
                out.edges.push(Edge { pts: vec![(p.cx(), p.cy()), (n.cx(), n.cy())], shape: EdgeShape::Poly, color: n.color, width });
            }
        }
    }
    out
}

// ---- graph ---------------------------------------------------------------------------

fn graph_spec(depth: usize, kids: usize) -> Spec {
    // Dot size grows with level and with how many children hang off it.
    let d = match depth {
        0 => 18.0,
        1 => 13.0,
        _ => 8.0,
    } + (kids.min(8) as f32) * 0.6;
    let s = Spec::plain(depth.max(1)).styled(Style::Dot, 4.0, d + DOT_GAP);
    if depth == 0 {
        s.level(Level::Branch).max(200.0)
    } else {
        s.max(150.0)
    }
}

/// Where graph edges meet a node: its dot, or its middle in other node styles.
fn graph_anchor(p: &Placed) -> (f32, f32) {
    if p.style == Style::Dot {
        p.dot_center()
    } else {
        (p.cx(), p.cy())
    }
}

thread_local! {
    /// Last graph positions by node id, so a changed map settles from where it
    /// was instead of rearranging from scratch, plus the last finished result.
    static GRAPH_MEMORY: std::cell::RefCell<(HashMap<String, (f32, f32)>, Option<(u64, Vec<(f32, f32)>)>)> = Default::default();
}

/// Force-directed layout: tree edges and links are springs, every pair of
/// nodes repels, a weak pull keeps the network centred, and a final pass
/// pushes apart any boxes that still touch. The root stays at the origin.
fn graph(cx: &mut Ctx) -> Layout {
    use std::hash::{Hash, Hasher};
    let doc = cx.doc;
    let ids: Vec<NodeId> = doc.visible();
    let index: HashMap<NodeId, usize> = ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
    let specs: Vec<Spec> = ids.iter().map(|id| graph_spec(doc.depth(*id), cx.kids(*id).len())).collect();
    let sizes: Vec<(f32, f32)> = ids.iter().zip(&specs).map(|(id, sp)| {
        let (w, h, _) = cx.size(*id, *sp);
        (w, h)
    }).collect();
    let mut springs: Vec<(usize, usize, f32, f32)> = vec![]; // a, b, rest length, stiffness
    for (i, id) in ids.iter().enumerate() {
        if let Some(p) = doc.get(*id).parent.and_then(|p| index.get(&p)) {
            let rest = 60.0 + (sizes[i].0 + sizes[*p].0) * 0.25;
            springs.push((*p, i, rest, 0.06));
        }
    }
    for l in &doc.links {
        if let (Some(a), Some(b)) = (index.get(&l.from), index.get(&l.to)) {
            springs.push((*a, *b, 160.0, 0.015));
        }
    }

    let mut h = std::collections::hash_map::DefaultHasher::new();
    for (i, id) in ids.iter().enumerate() {
        doc.get(*id).uid.hash(&mut h);
        ((sizes[i].0 * 2.0) as i32, (sizes[i].1 * 2.0) as i32).hash(&mut h);
    }
    for sp in &springs {
        (sp.0, sp.1).hash(&mut h);
    }
    let key = h.finish();
    let cached = GRAPH_MEMORY.with(|m| m.borrow().1.as_ref().filter(|(k, v)| *k == key && v.len() == ids.len()).map(|(_, v)| v.clone()));

    let pos = match cached {
        Some(p) => p,
        None => {
            let memory = GRAPH_MEMORY.with(|m| m.borrow().0.clone());
            let p = graph_simulate(cx, &ids, &sizes, &springs, &memory);
            GRAPH_MEMORY.with(|m| {
                let mut m = m.borrow_mut();
                for (i, id) in ids.iter().enumerate() {
                    m.0.insert(doc.get(*id).uid.clone(), p[i]);
                }
                m.1 = Some((key, p.clone()));
            });
            p
        }
    };

    let mut out = Layout::default();
    for (i, id) in ids.iter().enumerate() {
        let (w, h) = sizes[i];
        let d = doc.depth(*id);
        let mut p = cx.placed(*id, pos[i].0 - w / 2.0, pos[i].1 - h / 2.0, specs[i], d, if d == 0 { Side::Root } else { Side::Right }, Flow::Right, Align::Center);
        p.badge_before = false;
        out.push(p);
    }
    for (i, id) in ids.iter().enumerate() {
        if let Some(parent) = doc.get(*id).parent {
            if let (Some(a), Some(b)) = (out.get(parent), out.get(*id)) {
                let width = if a.depth == 0 { 1.8 } else { 1.2 };
                out.edges.push(Edge { pts: vec![graph_anchor(a), graph_anchor(b)], shape: EdgeShape::Poly, color: out.nodes[i].color, width });
            }
        }
    }
    out
}

fn graph_simulate(cx: &Ctx, ids: &[NodeId], sizes: &[(f32, f32)], springs: &[(usize, usize, f32, f32)], memory: &HashMap<String, (f32, f32)>) -> Vec<(f32, f32)> {
    let doc = cx.doc;
    let n = ids.len();
    let index: HashMap<NodeId, usize> = ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
    // Seed: where each node was last time, else around its parent on a
    // spiral (deterministic), so new nodes grow out of their parent.
    let mut pos = vec![(0.0f32, 0.0f32); n];
    let mut fresh = 0usize;
    for i in 0..n {
        let id = ids[i];
        if i == 0 {
            continue;
        }
        if let Some(p) = memory.get(&doc.get(id).uid) {
            pos[i] = *p;
            continue;
        }
        fresh += 1;
        let parent = doc.get(id).parent.and_then(|p| index.get(&p)).copied().unwrap_or(0);
        let k = doc.index_in_parent(id).unwrap_or(0) as f32;
        let depth = doc.depth(id) as f32;
        let a = k * 2.399 + depth * 0.7 + (i as f32) * 0.01;
        let r = 70.0 + 10.0 * depth;
        pos[i] = (pos[parent].0 + r * a.cos(), pos[parent].1 + r * a.sin());
    }
    let iterations = if fresh * 4 < n { 120 } else { 400 };
    let radius: Vec<f32> = sizes.iter().map(|(w, h)| (w * w + h * h).sqrt() / 2.0).collect();
    for it in 0..iterations {
        let temp = 30.0 * (1.0 - it as f32 / iterations as f32) + 0.5;
        let mut force = vec![(0.0f32, 0.0f32); n];
        for a in 0..n {
            for b in a + 1..n {
                let (dx, dy) = (pos[b].0 - pos[a].0, pos[b].1 - pos[a].1);
                let d2 = (dx * dx + dy * dy).max(1.0);
                let d = d2.sqrt();
                let gap = (d - radius[a] - radius[b]).max(8.0);
                let f = 9000.0 / (gap * gap) .max(64.0) + 6000.0 / d2;
                let (fx, fy) = (dx / d * f, dy / d * f);
                force[a].0 -= fx;
                force[a].1 -= fy;
                force[b].0 += fx;
                force[b].1 += fy;
            }
        }
        for &(a, b, rest, k) in springs {
            let (dx, dy) = (pos[b].0 - pos[a].0, pos[b].1 - pos[a].1);
            let d = (dx * dx + dy * dy).sqrt().max(0.01);
            let f = k * (d - rest);
            let (fx, fy) = (dx / d * f, dy / d * f);
            force[a].0 += fx;
            force[a].1 += fy;
            force[b].0 -= fx;
            force[b].1 -= fy;
        }
        for i in 1..n {
            force[i].0 -= pos[i].0 * 0.004;
            force[i].1 -= pos[i].1 * 0.004;
            let (fx, fy) = force[i];
            let m = (fx * fx + fy * fy).sqrt();
            if m > 0.0 {
                let step = m.min(temp);
                pos[i].0 += fx / m * step;
                pos[i].1 += fy / m * step;
            }
        }
    }
    // Push apart boxes that still touch (with a little air), root fixed.
    for _ in 0..400 {
        let mut moved = false;
        for a in 0..n {
            for b in a + 1..n {
                let ox = (sizes[a].0 + sizes[b].0) / 2.0 + 8.0 - (pos[b].0 - pos[a].0).abs();
                let oy = (sizes[a].1 + sizes[b].1) / 2.0 + 6.0 - (pos[b].1 - pos[a].1).abs();
                if ox > 0.0 && oy > 0.0 {
                    moved = true;
                    // Separate along the cheaper axis; ties broken by index for determinism.
                    let (sx, sy) = (if pos[b].0 >= pos[a].0 { 1.0 } else { -1.0 }, if pos[b].1 >= pos[a].1 { 1.0 } else { -1.0 });
                    let (wa, wb) = if a == 0 { (0.0, 1.0) } else { (0.5, 0.5) };
                    if ox < oy {
                        pos[a].0 -= sx * ox * wa + 0.01;
                        pos[b].0 += sx * ox * wb + 0.01;
                    } else {
                        pos[a].1 -= sy * oy * wa + 0.01;
                        pos[b].1 += sy * oy * wb + 0.01;
                    }
                }
            }
        }
        if !moved {
            break;
        }
    }
    pos
}

// ---- relationships --------------------------------------------------------------------

fn add_links(doc: &Doc, out: &mut Layout) {
    let tree = matches!(doc.layout, LayoutKind::Balanced | LayoutKind::RightTree);
    for l in &doc.links {
        let (Some(a), Some(b)) = (out.get(l.from).cloned(), out.get(l.to).cloned()) else { continue };
        if doc.layout == LayoutKind::Graph {
            // Graph links run between the dots, bowed a little so they read as links.
            let (p0, p1) = (graph_anchor(&a), graph_anchor(&b));
            let (dx, dy) = (p1.0 - p0.0, p1.1 - p0.1);
            let c1 = (p0.0 + dx / 3.0 - dy * 0.12, p0.1 + dy / 3.0 + dx * 0.12);
            let c2 = (p0.0 + dx * 2.0 / 3.0 - dy * 0.12, p0.1 + dy * 2.0 / 3.0 + dx * 0.12);
            out.edges.push(Edge { pts: vec![p0, c1, c2, p1], shape: EdgeShape::Link, color: None, width: 1.2 });
            continue;
        }
        let outward = |a: &Placed, b: &Placed| -> Option<Side> {
            match (a.side, b.side) {
                (Side::Right, Side::Right) => Some(Side::Right),
                (Side::Left, Side::Left) => Some(Side::Left),
                _ => None,
            }
        };
        // In mind maps, a link between two nodes on the same side runs around
        // the outside of the tree so it does not cross labels or connectors.
        // Nodes on that side within the link's vertical span must be cleared.
        let (top, bottom) = (a.y.min(b.y), (a.y + a.h).max(b.y + b.h));
        let in_span = |n: &&Placed| n.side == a.side && n.y < bottom && n.y + n.h > top;
        let pts = match (tree, outward(&a, &b)) {
            (true, Some(Side::Right)) => {
                let (p0, p1) = ((a.x + a.w, a.cy()), (b.x + b.w, b.cy()));
                let edge = out.nodes.iter().filter(in_span).map(|n| n.x + n.w).fold(p0.0.max(p1.0), f32::max);
                let out_x = edge + 28.0 + (p0.1 - p1.1).abs() * 0.2;
                vec![p0, (out_x, p0.1), (out_x, p1.1), p1]
            }
            (true, Some(Side::Left)) => {
                let (p0, p1) = ((a.x, a.cy()), (b.x, b.cy()));
                let edge = out.nodes.iter().filter(in_span).map(|n| n.x).fold(p0.0.min(p1.0), f32::min);
                let out_x = edge - 28.0 - (p0.1 - p1.1).abs() * 0.2;
                vec![p0, (out_x, p0.1), (out_x, p1.1), p1]
            }
            _ => {
                let (dx, dy) = (b.cx() - a.cx(), b.cy() - a.cy());
                let (p0, p1) = if dx.abs() >= dy.abs() {
                    if dx >= 0.0 {
                        ((a.x + a.w, a.cy()), (b.x, b.cy()))
                    } else {
                        ((a.x, a.cy()), (b.x + b.w, b.cy()))
                    }
                } else if dy >= 0.0 {
                    ((a.cx(), a.y + a.h), (b.cx(), b.y))
                } else {
                    ((a.cx(), a.y), (b.cx(), b.y + b.h))
                };
                let (c1, c2) = link_controls(p0, p1);
                vec![p0, c1, c2, p1]
            }
        };
        out.edges.push(Edge { pts, shape: EdgeShape::Link, color: None, width: 1.5 });
    }
}

/// Control points for a relationship curve: bowed to one side so it does not
/// sit on top of tree connectors.
pub fn link_controls(p0: (f32, f32), p1: (f32, f32)) -> ((f32, f32), (f32, f32)) {
    let (dx, dy) = (p1.0 - p0.0, p1.1 - p0.1);
    let len = (dx * dx + dy * dy).sqrt().max(1.0);
    let bow = (len * 0.25).min(80.0);
    let (nx, ny) = (-dy / len * bow, dx / len * bow);
    ((p0.0 + dx * 0.25 + nx, p0.1 + dy * 0.25 + ny), (p0.0 + dx * 0.75 + nx, p0.1 + dy * 0.75 + ny))
}

// ---- navigation --------------------------------------------------------------------------

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Dir {
    Left,
    Right,
    Up,
    Down,
}

/// Where a directional move from `from` lands. Mind maps and logic charts
/// follow the tree (left/right go to parent or children depending on the
/// side of the root); every other diagram moves to the nearest node in that
/// direction on screen.
pub fn neighbour(doc: &Doc, lay: &Layout, from: NodeId, dir: Dir) -> Option<NodeId> {
    match doc.layout {
        LayoutKind::Balanced | LayoutKind::RightTree => tree_neighbour(doc, lay, from, dir),
        // Org charts: down is the nearest child, up is the parent; across is spatial.
        LayoutKind::OrgChart if dir == Dir::Up => doc.get(from).parent.or_else(|| spatial(lay, from, dir)),
        LayoutKind::OrgChart if dir == Dir::Down => {
            let p = lay.get(from)?;
            let kids = &doc.get(from).children;
            kids.iter()
                .filter_map(|c| lay.get(*c))
                .min_by(|a, b| (a.cx() - p.cx()).abs().total_cmp(&(b.cx() - p.cx()).abs()))
                .map(|c| c.id)
                .or_else(|| spatial(lay, from, dir))
        }
        // Across: the nearest box on the same level, else whatever is spatially next.
        LayoutKind::OrgChart => {
            let p = lay.get(from)?;
            let right = dir == Dir::Right;
            lay.nodes
                .iter()
                .filter(|c| c.depth == p.depth && c.id != from && (c.cy() - p.cy()).abs() < 1.0)
                .filter(|c| if right { c.cx() > p.cx() } else { c.cx() < p.cx() })
                .min_by(|a, b| (a.cx() - p.cx()).abs().total_cmp(&(b.cx() - p.cx()).abs()))
                .map(|c| c.id)
                .or_else(|| spatial(lay, from, dir))
        }
        _ => spatial(lay, from, dir),
    }
}

fn tree_neighbour(doc: &Doc, lay: &Layout, from: NodeId, dir: Dir) -> Option<NodeId> {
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

/// Nearest node whose center lies in `dir`, favouring ones in line with the
/// current node over ones off to the side.
pub fn spatial(lay: &Layout, from: NodeId, dir: Dir) -> Option<NodeId> {
    let p = lay.get(from)?;
    let (px, py) = (p.cx(), p.cy());
    lay.nodes
        .iter()
        .filter(|c| c.id != from)
        .filter_map(|c| {
            let (dx, dy) = (c.cx() - px, c.cy() - py);
            // Use box edges for "in that direction" so wide neighbours count.
            let (ahead, side) = match dir {
                Dir::Right => (c.x - (p.x + p.w) + p.w / 2.0, dy),
                Dir::Left => (p.x - (c.x + c.w) + p.w / 2.0, dy),
                Dir::Down => (c.y - (p.y + p.h) + p.h / 2.0, dx),
                Dir::Up => (p.y - (c.y + c.h) + p.h / 2.0, dx),
            };
            let center_ahead = match dir {
                Dir::Right => dx,
                Dir::Left => -dx,
                Dir::Down => dy,
                Dir::Up => -dy,
            };
            if center_ahead <= 1.0 || ahead < -1.0 {
                return None;
            }
            // Sideways offset is the gap between the boxes on the cross axis
            // (0 when they overlap, i.e. are in line).
            let cross = match dir {
                Dir::Left | Dir::Right => (c.y - (p.y + p.h)).max(p.y - (c.y + c.h)).max(0.0),
                Dir::Up | Dir::Down => (c.x - (p.x + p.w)).max(p.x - (c.x + c.w)).max(0.0),
            };
            let _ = side;
            Some((c.id, ahead.max(0.0) + cross * 2.5))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id)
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

    pub fn sample() -> Doc {
        let mut d = Doc::new("Root");
        for name in ["Editing", "Navigation", "Storage", "Layout"] {
            let b = d.add_child(d.root, name);
            for i in 0..3 {
                let c = d.add_child(b, &format!("{name} item {i}"));
                if i == 1 {
                    d.add_child(c, "Detail under the item that wraps onto more than one line in narrow columns");
                }
            }
        }
        d
    }

    fn assert_no_overlap(l: &Layout, what: &str) {
        for (i, a) in l.nodes.iter().enumerate() {
            for b in &l.nodes[i + 1..] {
                let overlap = a.x < b.x + b.w - 0.5 && b.x < a.x + a.w - 0.5 && a.y < b.y + b.h - 0.5 && b.y < a.y + a.h - 0.5;
                assert!(!overlap, "{what}: {:?} overlaps {:?}", a, b);
            }
        }
    }

    #[test]
    fn every_kind_places_every_visible_node_without_overlap() {
        for kind in LayoutKind::ALL {
            let mut d = sample();
            d.layout = kind;
            let l = layout(&d, &Stub);
            assert_eq!(l.nodes.len(), d.visible().len(), "{kind:?}");
            assert_no_overlap(&l, kind.name());
            // and when a branch is folded
            let b = d.get(d.root).children[1];
            d.get_mut(b).folded = true;
            let l = layout(&d, &Stub);
            assert_eq!(l.nodes.len(), d.visible().len(), "{kind:?} folded");
            assert_no_overlap(&l, kind.name());
        }
    }

    #[test]
    fn every_node_style_lays_out_without_overlap() {
        use crate::theme::{set_node_style, NodeStyle, TEST_LOCK};
        let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        for ns in NodeStyle::ALL {
            set_node_style(ns);
            for kind in LayoutKind::ALL {
                let mut d = sample();
                d.layout = kind;
                let k = d.get(d.root).children.clone();
                d.get_mut(k[0]).note = "n".into();
                d.get_mut(k[1]).folded = true;
                let l = layout(&d, &Stub);
                assert_eq!(l.nodes.len(), d.visible().len(), "{ns:?} {kind:?}");
                assert_no_overlap(&l, &format!("{} / {}", ns.name(), kind.name()));
                for p in &l.nodes {
                    assert!(p.text_w <= p.w - 2.0 * (p.pad_x + RING) + 0.5, "{ns:?} {kind:?}: text fits its node");
                }
            }
        }
        set_node_style(NodeStyle::Classic);
    }

    #[test]
    fn many_branches_and_empty_map() {
        for kind in LayoutKind::ALL {
            let mut d = Doc::new("");
            d.layout = kind;
            assert_eq!(layout(&d, &Stub).nodes.len(), 1);
            for i in 0..9 {
                let b = d.add_child(d.root, &format!("Branch {i}"));
                d.add_child(b, "x");
            }
            assert_no_overlap(&layout(&d, &Stub), kind.name());
        }
    }

    #[test]
    fn balanced_split_is_clockwise() {
        let d = sample();
        let l = layout(&d, &Stub);
        let kids = d.get(d.root).children.clone();
        let sides: Vec<Side> = kids.iter().map(|k| l.get(*k).unwrap().side).collect();
        assert_eq!(sides, vec![Side::Right, Side::Right, Side::Left, Side::Left]);
        assert!(l.get(kids[2]).unwrap().cy() > l.get(kids[3]).unwrap().cy());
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
    fn mind_map_navigation_follows_sides() {
        let d = sample();
        let l = layout(&d, &Stub);
        let kids = d.get(d.root).children.clone();
        let r = neighbour(&d, &l, d.root, Dir::Right).unwrap();
        assert_eq!(l.get(r).unwrap().side, Side::Right);
        let left = neighbour(&d, &l, d.root, Dir::Left).unwrap();
        assert_eq!(l.get(left).unwrap().side, Side::Left);
        let child = neighbour(&d, &l, kids[3], Dir::Left).unwrap();
        assert_eq!(d.get(child).parent, Some(kids[3]));
        assert_eq!(neighbour(&d, &l, child, Dir::Right), Some(kids[3]));
        assert_eq!(neighbour(&d, &l, kids[0], Dir::Down), Some(kids[1]));
    }

    #[test]
    fn spatial_navigation_in_org_chart_and_board() {
        let mut d = sample();
        d.layout = LayoutKind::OrgChart;
        let l = layout(&d, &Stub);
        let kids = d.get(d.root).children.clone();
        let down = neighbour(&d, &l, d.root, Dir::Down).unwrap();
        assert!(kids.contains(&down));
        assert_eq!(neighbour(&d, &l, kids[0], Dir::Right), Some(kids[1]));
        assert_eq!(neighbour(&d, &l, kids[1], Dir::Left), Some(kids[0]));
        assert_eq!(neighbour(&d, &l, kids[0], Dir::Up), Some(d.root));
        let item = d.get(kids[1]).children[0];
        assert_eq!(neighbour(&d, &l, kids[1], Dir::Down).map(|n| d.get(n).parent), Some(Some(kids[1])));
        assert_eq!(neighbour(&d, &l, item, Dir::Right), Some(d.get(kids[1]).children[1]));

        d.layout = LayoutKind::Board;
        let l = layout(&d, &Stub);
        assert_eq!(spatial(&l, kids[0], Dir::Right), Some(kids[1]));
        let first_card = d.get(kids[0]).children[0];
        assert_eq!(spatial(&l, kids[0], Dir::Down), Some(first_card));
        let second_col_card = d.get(kids[1]).children[0];
        assert_eq!(spatial(&l, first_card, Dir::Right), Some(second_col_card));
    }

    #[test]
    fn board_and_matrix_draw_frames() {
        let mut d = sample();
        d.layout = LayoutKind::Board;
        let l = layout(&d, &Stub);
        assert_eq!(l.frames.iter().filter(|f| f.kind == FrameKind::Column).count(), 4);
        assert_eq!(l.frames.iter().filter(|f| f.kind == FrameKind::Card).count(), 12);
        d.layout = LayoutKind::Matrix;
        let l = layout(&d, &Stub);
        assert_eq!(l.frames.len(), 4);
        // 2x2: cells 0 and 1 share a row, 2 sits below 0
        let f = &l.frames;
        assert_eq!(f[0].y, f[1].y);
        assert!(f[2].y > f[0].y && f[2].x == f[0].x);
    }

    #[test]
    fn document_puts_notes_under_their_node() {
        let mut d = sample();
        d.layout = LayoutKind::Document;
        let kids = d.get(d.root).children.clone();
        d.get_mut(kids[0]).note = "First paragraph.\nSecond paragraph that goes on long enough to wrap onto another line here.".into();
        let l = layout(&d, &Stub);
        let head = l.get(kids[0]).unwrap();
        let para = l.texts.iter().find(|t| t.text.starts_with("First")).unwrap();
        assert!(para.y >= head.y + head.h && para.h >= 2.0 * 20.0, "note below its heading, one line per paragraph at least");
        let next = l.get(d.get(kids[0]).children[0]).unwrap();
        assert!(next.y >= para.y + para.h, "following node goes below the note");
        // bullets for deep items
        assert!(l.texts.iter().any(|t| t.text == "•"));
    }

    #[test]
    fn tree_table_rows_and_cells() {
        let mut d = sample();
        d.layout = LayoutKind::TreeTable;
        d.columns = vec!["Status".into(), "Owner".into()];
        let kids = d.get(d.root).children.clone();
        d.set_field(kids[1], "Owner", "Sam");
        let l = layout(&d, &Stub);
        assert_eq!(l.columns.len(), 2);
        assert_eq!(l.rows.len(), d.visible().len());
        let (ry, rh) = l.rows[&kids[1]];
        let cell = l.texts.iter().find(|t| t.text == "Sam").unwrap();
        assert!(cell.x >= l.columns[1].x && cell.y >= ry && cell.y + cell.h <= ry + rh);
        // rows go down in document order, deeper rows are indented
        let a = l.get(kids[0]).unwrap();
        let a0 = l.get(d.get(kids[0]).children[0]).unwrap();
        assert!(a0.y > a.y && a0.x > a.x);
    }

    #[test]
    fn bracket_rounds_line_up() {
        let mut d = sample();
        d.layout = LayoutKind::Bracket;
        let l = layout(&d, &Stub);
        let kids = d.get(d.root).children.clone();
        let right: Vec<&Placed> = l.nodes.iter().filter(|n| n.side == Side::Right && n.depth == 2).collect();
        assert!(right.windows(2).all(|w| w[0].x == w[1].x && w[0].w == w[1].w), "a round is one column");
        assert!(l.get(kids[0]).unwrap().x > l.get(d.root).unwrap().x);
    }

    #[test]
    fn radial_rings_grow_outward() {
        let mut d = sample();
        d.layout = LayoutKind::Radial;
        let l = layout(&d, &Stub);
        let r = |n: &Placed| (n.cx().powi(2) + n.cy().powi(2)).sqrt();
        let kids = d.get(d.root).children.clone();
        let k = l.get(kids[0]).unwrap();
        let g = l.get(d.get(kids[0]).children[0]).unwrap();
        assert!(r(g) > r(k) && r(k) > 0.0);
    }

    #[test]
    fn board_cards_show_fields() {
        let mut d = sample();
        d.layout = LayoutKind::Board;
        d.columns = vec!["Due".into()];
        let card = d.get(d.get(d.root).children[0]).children[0];
        d.set_field(card, "Due", "Dec 1");
        d.set_field(card, "Owner", "Sam");
        let l = layout(&d, &Stub);
        assert!(l.texts.iter().any(|t| t.text == "Dec 1 · Sam"));
    }

    #[test]
    fn links_become_edges() {
        let mut d = sample();
        let kids = d.get(d.root).children.clone();
        d.toggle_link(kids[0], kids[3]);
        let l = layout(&d, &Stub);
        let link = l.edges.iter().find(|e| e.shape == EdgeShape::Link).unwrap();
        assert_eq!(link.pts.len(), 4);
        // kids 0 and 3 are on opposite sides of the root
        let two_right = (kids[0], kids[1]);
        d.toggle_link(two_right.0, two_right.1);
        let l = layout(&d, &Stub);
        let e = l.edges.iter().filter(|e| e.shape == EdgeShape::Link).last().unwrap();
        let right_edge = l.get(kids[0]).unwrap().x + l.get(kids[0]).unwrap().w;
        assert!(e.pts[1].0 > right_edge, "same-side link bows outside the tree");
        d.toggle_link(two_right.0, two_right.1);
        d.get_mut(kids[0]).folded = true;
        let hidden = d.get(kids[0]).children[0];
        d.toggle_link(hidden, kids[1]);
        let l = layout(&d, &Stub);
        assert_eq!(l.edges.iter().filter(|e| e.shape == EdgeShape::Link).count(), 1, "links to hidden nodes are skipped");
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

    #[test]
    fn hit_testing() {
        let d = sample();
        let l = layout(&d, &Stub);
        let p = l.get(d.root).unwrap();
        assert_eq!(l.node_at(p.cx(), p.cy()), Some(d.root));
        assert_eq!(l.node_at(10_000.0, 0.0), None);
    }

    #[test]
    fn default_line_wrapping() {
        let lines = Stub.lines("one two three four five six seven", Level::Leaf, 60.0);
        assert!(lines.len() > 1);
        assert_eq!(lines.join(" "), "one two three four five six seven");
    }

    #[test]
    fn sentence_roles_from_position() {
        use crate::doc::Role;
        let mut d = Doc::new("The dog chased the cat up the tree.");
        d.layout = LayoutKind::Sentence;
        let s = d.add_child(d.root, "dog");
        let v = d.add_child(d.root, "chased");
        let o = d.add_child(d.root, "cat");
        let the = d.add_child(s, "The");
        let up = d.add_child(v, "up");
        let tree = d.add_child(up, "tree");
        assert_eq!([d.role_of(s), d.role_of(v), d.role_of(o), d.role_of(the)], [Role::Subject, Role::Verb, Role::Object, Role::Modifier]);
        assert_eq!(d.role_of(up), Role::Modifier);
        d.set_field(up, crate::doc::ROLE_FIELD, "prep");
        assert_eq!(d.role_of(up), Role::Preposition);
        assert_eq!(d.role_of(tree), Role::Object, "a preposition's child is its object");
        // A compound fills the slot it sits in.
        let and = d.add_child(d.root, "and");
        d.reparent(and, d.root, Some(0));
        d.set_field(and, crate::doc::ROLE_FIELD, "conjunction");
        d.reparent(s, and, None);
        assert_eq!(d.role_of(and), Role::Conjunction);
        assert_eq!(d.slot_role(and), Role::Subject);
        assert_eq!(d.role_of(s), Role::Subject);
        let l = layout(&d, &Stub);
        assert_eq!(l.nodes.len(), d.visible().len());
        assert_no_overlap(&l, "sentence");
        // The subject sits on the baseline (y = 0), the preposition's object below it.
        let dog = l.get(s).unwrap();
        assert!((dog.y + dog.h - 2.0).abs() < 0.01 || dog.y + dog.h < 0.0);
        assert!(l.get(tree).unwrap().y > 0.0);
        assert!(l.edges.iter().any(|e| e.shape == EdgeShape::Dashed), "compound gets a dashed conjunction line");
    }

    #[test]
    fn sentence_examples_have_no_overlap() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
        let mut n = 0;
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if !p.file_name().unwrap().to_string_lossy().starts_with("sentence") {
                continue;
            }
            let d = Doc::from_json(&std::fs::read_to_string(&p).unwrap()).unwrap();
            assert_eq!(d.layout, LayoutKind::Sentence);
            let l = layout(&d, &Stub);
            assert_eq!(l.nodes.len(), d.visible().len(), "{p:?}");
            assert_no_overlap(&l, &p.to_string_lossy());
            // Every word clears every line it is not written on: no text box is
            // crossed by a line segment through its interior.
            for node in &l.nodes {
                for edge in &l.edges {
                    for w in edge.pts.windows(2) {
                        assert!(!segment_crosses(w[0], w[1], node), "{p:?}: a line crosses \"{}\"", d.get(node.id).text);
                    }
                }
            }
            n += 1;
        }
        assert_eq!(n, 3);
    }

    /// Whether a segment passes through the inside of a node's text box
    /// (shrunk by its padding so lines may touch the box edge).
    fn segment_crosses(a: (f32, f32), b: (f32, f32), p: &Placed) -> bool {
        let (x0, y0) = (p.x + RING + p.pad_x, p.y + RING + p.pad_y + 2.0);
        let (x1, y1) = (p.x + p.w - RING - p.pad_x, p.y + p.h - RING - p.pad_y - 2.0);
        (0..=40).any(|i| {
            let t = i as f32 / 40.0;
            let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            x > x0 && x < x1 && y > y0 && y < y1
        })
    }
}
