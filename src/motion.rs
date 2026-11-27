//! What the window shows between one layout and the next: the camera
//! gliding and zooming to its target, nodes sliding to their new places
//! (on a graph, springing like a physical network you can pull on), the
//! branch around the selection staying lit while the rest fades, and labels
//! fading out as you zoom far out. Pure state and maths; the view draws it.

use crate::doc::{Doc, LayoutKind, NodeId};
use crate::layout::{Layout, Level, Placed};
use std::collections::{HashMap, HashSet};

/// Seconds for most of the way to a target (exponential ease-out).
const CAMERA_TAU: f32 = 0.11;
const NODE_TAU: f32 = 0.09;
const FADE_TAU: f32 = 0.14;
/// Opacity of nodes outside the lit branch in focus mode.
pub const DIM: f32 = 0.2;

/// Map types whose nodes slide when the layout changes. The others (pages,
/// tables, sentences) carry text blocks and rules that would not follow.
pub fn animates(kind: LayoutKind) -> bool {
    !matches!(kind, LayoutKind::Board | LayoutKind::Matrix | LayoutKind::Document | LayoutKind::TreeTable | LayoutKind::Sentence)
}

/// The selection, everything above it, everything below it, and whatever it links to.
pub fn lit(doc: &Doc, sel: NodeId) -> HashSet<NodeId> {
    let mut out: HashSet<NodeId> = doc.path(sel).into_iter().collect();
    let mut stack = vec![sel];
    while let Some(n) = stack.pop() {
        out.insert(n);
        stack.extend(doc.get(n).children.iter().copied());
    }
    for l in &doc.links {
        if l.from == sel {
            out.insert(l.to);
        } else if l.to == sel {
            out.insert(l.from);
        }
    }
    out
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How much of a node's label to show at zoom `z`: the root always, top-level
/// branches until far out, the rest fade first. 0 means draw it as a dot.
pub fn label_alpha(p: &Placed, z: f32) -> f32 {
    if p.depth == 0 {
        return 1.0;
    }
    let (gone, full) = match p.level {
        Level::Root => return 1.0,
        Level::Branch | Level::Heading if p.depth == 1 => (0.22, 0.34),
        _ => (0.42, 0.6),
    };
    smoothstep(gone, full, z)
}

#[derive(Default)]
pub struct Motion {
    pub cam: (f32, f32),
    pub zoom: f32,
    started: bool,
    /// Shown centre of each node, in map coordinates.
    pos: HashMap<NodeId, (f32, f32)>,
    vel: HashMap<NodeId, (f32, f32)>,
    alpha: HashMap<NodeId, f32>,
    kind: Option<LayoutKind>,
    /// Graph: a node held under the pointer at this map position.
    pub held: Option<(NodeId, (f32, f32))>,
}

impl Motion {
    /// Jump the camera (mouse pans and zooms follow the pointer exactly).
    pub fn snap_camera(&mut self, cam: (f32, f32), zoom: f32) {
        self.cam = cam;
        self.zoom = zoom;
        self.started = true;
    }

    pub fn alpha(&self, id: NodeId) -> f32 {
        self.alpha.get(&id).copied().unwrap_or(1.0)
    }

    /// Advance by `dt` seconds towards the targets. Returns whether anything
    /// is still moving (so the window should draw another frame).
    #[allow(clippy::too_many_arguments)]
    pub fn step(&mut self, doc: &Doc, lay: &Layout, cam: (f32, f32), zoom: f32, lit: Option<&HashSet<NodeId>>, smooth: bool, dt: f32) -> bool {
        let dt = dt.clamp(0.0, 1.0 / 20.0);
        if !self.started || !smooth {
            self.cam = cam;
            self.zoom = zoom;
            self.started = true;
        }
        let ease = |tau: f32| 1.0 - (-dt / tau).exp();
        let mut moving = false;

        // Camera.
        let k = ease(CAMERA_TAU);
        self.cam.0 += (cam.0 - self.cam.0) * k;
        self.cam.1 += (cam.1 - self.cam.1) * k;
        self.zoom += (zoom - self.zoom) * k;
        let px = 0.3 / self.zoom.max(0.05);
        if (cam.0 - self.cam.0).abs() > px || (cam.1 - self.cam.1).abs() > px || (zoom - self.zoom).abs() > 0.002 {
            moving = true;
        } else {
            self.cam = cam;
            self.zoom = zoom;
        }

        // Nodes. A change of map type between two animated types morphs; to or
        // from a page-like type it snaps.
        let animate = smooth && animates(doc.layout) && self.kind.map(animates).unwrap_or(false);
        self.kind = Some(doc.layout);
        let target = |p: &Placed| (p.cx(), p.cy());
        let old = std::mem::take(&mut self.pos);
        for p in &lay.nodes {
            let t = target(p);
            let start = if !animate {
                t
            } else if let Some(s) = old.get(&p.id) {
                *s
            } else {
                // New nodes grow out of their parent.
                doc.get(p.id).parent.and_then(|q| old.get(&q).copied()).unwrap_or(t)
            };
            self.pos.insert(p.id, start);
        }
        self.vel.retain(|id, _| self.pos.contains_key(id));
        if animate {
            if doc.layout == LayoutKind::Graph {
                moving |= self.spring(doc, lay, dt);
            } else {
                let k = ease(NODE_TAU);
                for p in &lay.nodes {
                    let t = target(p);
                    let s = self.pos.get_mut(&p.id).unwrap();
                    s.0 += (t.0 - s.0) * k;
                    s.1 += (t.1 - s.1) * k;
                    if (t.0 - s.0).abs() > 0.3 || (t.1 - s.1).abs() > 0.3 {
                        moving = true;
                    } else {
                        *s = t;
                    }
                }
            }
        } else {
            self.vel.clear();
        }

        // Focus fade.
        let k = ease(FADE_TAU);
        let old = std::mem::take(&mut self.alpha);
        for p in &lay.nodes {
            let t = match lit {
                Some(l) if !l.contains(&p.id) => DIM,
                _ => 1.0,
            };
            let a = if smooth { old.get(&p.id).copied().unwrap_or(t) } else { t };
            let a = a + (t - a) * k;
            let a = if (t - a).abs() < 0.01 { t } else { a };
            if a != t {
                moving = true;
            }
            self.alpha.insert(p.id, a);
        }
        moving
    }

    /// Graph nodes on springs: each is pulled home to its layout position, and
    /// each tree edge pulls its two ends back to their layout distance, so a
    /// node dragged by the pointer drags its neighbours along. Returns whether
    /// it is still moving.
    fn spring(&mut self, doc: &Doc, lay: &Layout, dt: f32) -> bool {
        let frames = dt * 60.0;
        let mut force: HashMap<NodeId, (f32, f32)> = HashMap::new();
        for p in &lay.nodes {
            let (tx, ty) = (p.cx(), p.cy());
            let s = self.pos[&p.id];
            force.insert(p.id, ((tx - s.0) * 0.06, (ty - s.1) * 0.06));
        }
        for p in &lay.nodes {
            let Some(parent) = doc.get(p.id).parent else { continue };
            let (Some(q), Some(a), Some(b)) = (lay.get(parent), self.pos.get(&parent).copied(), self.pos.get(&p.id).copied()) else { continue };
            let rest = ((p.cx() - q.cx()).powi(2) + (p.cy() - q.cy()).powi(2)).sqrt();
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let d = (dx * dx + dy * dy).sqrt().max(0.01);
            let f = 0.2 * (d - rest);
            let (fx, fy) = (dx / d * f, dy / d * f);
            if let Some(v) = force.get_mut(&parent) {
                v.0 += fx;
                v.1 += fy;
            }
            if let Some(v) = force.get_mut(&p.id) {
                v.0 -= fx;
                v.1 -= fy;
            }
        }
        let mut moving = false;
        let damping = 0.8f32.powf(frames);
        for p in &lay.nodes {
            if let Some((held, at)) = self.held {
                if held == p.id {
                    self.pos.insert(p.id, at);
                    self.vel.insert(p.id, (0.0, 0.0));
                    moving = true;
                    continue;
                }
            }
            let f = force[&p.id];
            let v = self.vel.entry(p.id).or_insert((0.0, 0.0));
            v.0 = (v.0 + f.0 * frames) * damping;
            v.1 = (v.1 + f.1 * frames) * damping;
            let s = self.pos.get_mut(&p.id).unwrap();
            s.0 += v.0 * frames;
            s.1 += v.1 * frames;
            let (tx, ty) = (p.cx(), p.cy());
            if v.0.abs() > 0.02 || v.1.abs() > 0.02 || (tx - s.0).abs() > 0.3 || (ty - s.1).abs() > 0.3 {
                moving = true;
            } else {
                *s = (tx, ty);
                *v = (0.0, 0.0);
            }
        }
        moving
    }

    /// The layout as it should be drawn this frame: nodes at their shown
    /// places, connector points carried along with the node they belong to.
    /// Also returns, for each edge, the nodes at its two ends.
    pub fn display(&self, lay: &Layout) -> (Layout, Vec<(Option<NodeId>, Option<NodeId>)>) {
        let mut out = lay.clone();
        let delta: HashMap<NodeId, (f32, f32)> = lay
            .nodes
            .iter()
            .map(|p| {
                let s = self.pos.get(&p.id).copied().unwrap_or((p.cx(), p.cy()));
                (p.id, (s.0 - p.cx(), s.1 - p.cy()))
            })
            .collect();
        let moved = delta.values().any(|d| d.0 != 0.0 || d.1 != 0.0);
        for p in &mut out.nodes {
            let d = delta[&p.id];
            p.x += d.0;
            p.y += d.1;
        }
        let dist = |p: &Placed, (x, y): (f32, f32)| {
            let dx = (p.x - x).max(0.0).max(x - (p.x + p.w));
            let dy = (p.y - y).max(0.0).max(y - (p.y + p.h));
            dx * dx + dy * dy
        };
        let nearest = |pt: (f32, f32)| lay.nodes.iter().min_by(|a, b| dist(a, pt).total_cmp(&dist(b, pt))).map(|p| p.id);
        let mut ends = Vec::with_capacity(lay.edges.len());
        for (i, e) in lay.edges.iter().enumerate() {
            let (a, b) = match (e.pts.first(), e.pts.last()) {
                (Some(f), Some(l)) => (nearest(*f), nearest(*l)),
                _ => (None, None),
            };
            ends.push((a, b));
            if !moved {
                continue;
            }
            for (j, pt) in e.pts.iter().enumerate() {
                // Each point moves with whichever end node it is nearer.
                let pick = match (a.and_then(|a| lay.get(a)), b.and_then(|b| lay.get(b))) {
                    (Some(pa), Some(pb)) => {
                        if dist(pa, *pt) <= dist(pb, *pt) {
                            Some(pa.id)
                        } else {
                            Some(pb.id)
                        }
                    }
                    (Some(pa), None) => Some(pa.id),
                    (None, Some(pb)) => Some(pb.id),
                    _ => None,
                };
                if let Some(d) = pick.and_then(|id| delta.get(&id)) {
                    out.edges[i].pts[j] = (pt.0 + d.0, pt.1 + d.1);
                }
            }
        }
        (out, ends)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{layout, tests::sample, tests::Stub};

    #[test]
    fn lit_is_path_subtree_and_links() {
        let mut d = sample();
        let k = d.get(d.root).children.clone();
        let item = d.get(k[0]).children[0];
        d.toggle_link(item, k[2]);
        let l = lit(&d, k[0]);
        assert!(l.contains(&d.root) && l.contains(&k[0]) && l.contains(&item));
        assert!(!l.contains(&k[1]));
        let l = lit(&d, item);
        assert!(l.contains(&k[2]), "linked node lit");
        assert!(!l.contains(&d.get(k[0]).children[1]), "siblings dim");
    }

    #[test]
    fn camera_and_nodes_ease_to_their_targets() {
        let mut d = sample();
        let lay = layout(&d, &Stub);
        let mut m = Motion::default();
        assert!(!m.step(&d, &lay, (0.0, 0.0), 1.0, None, true, 0.016), "first frame snaps");
        // Move the camera: it glides, then arrives.
        assert!(m.step(&d, &lay, (300.0, 0.0), 2.0, None, true, 0.016));
        assert!(m.cam.0 > 0.0 && m.cam.0 < 300.0 && m.zoom > 1.0 && m.zoom < 2.0);
        for _ in 0..200 {
            m.step(&d, &lay, (300.0, 0.0), 2.0, None, true, 0.016);
        }
        assert_eq!((m.cam, m.zoom), ((300.0, 0.0), 2.0));
        // A new node starts at its parent and slides out.
        let b = d.get(d.root).children[1];
        let n = d.add_child(b, "new");
        let lay = layout(&d, &Stub);
        m.step(&d, &lay, (300.0, 0.0), 2.0, None, true, 0.016);
        let (shown, _) = m.display(&lay);
        let (sp, tp, pp) = (shown.get(n).unwrap(), lay.get(n).unwrap(), lay.get(b).unwrap());
        assert!((sp.cx() - tp.cx()).abs() > 1.0, "still on its way");
        assert!((sp.cx() - pp.cx()).abs() < (tp.cx() - pp.cx()).abs(), "nearer its parent than its target");
        let mut frames = 0;
        while m.step(&d, &lay, (300.0, 0.0), 2.0, None, true, 0.016) {
            frames += 1;
            assert!(frames < 400, "settles");
        }
        let (shown, _) = m.display(&lay);
        assert_eq!(shown.get(n).unwrap().x, lay.get(n).unwrap().x);
    }

    #[test]
    fn graph_springs_follow_a_held_node_and_settle() {
        let mut d = sample();
        d.layout = LayoutKind::Graph;
        let lay = layout(&d, &Stub);
        let mut m = Motion::default();
        m.step(&d, &lay, (0.0, 0.0), 1.0, None, true, 0.016);
        m.step(&d, &lay, (0.0, 0.0), 1.0, None, true, 0.016);
        let b = d.get(d.root).children[0];
        let child = d.get(b).children[0];
        let home = (lay.get(child).unwrap().cx(), lay.get(child).unwrap().cy());
        let at = (lay.get(b).unwrap().cx() + 200.0, lay.get(b).unwrap().cy() + 150.0);
        m.held = Some((b, at));
        for _ in 0..30 {
            m.step(&d, &lay, (0.0, 0.0), 1.0, None, true, 0.016);
        }
        let (shown, _) = m.display(&lay);
        let c = shown.get(child).unwrap();
        let moved = ((c.cx() - home.0).powi(2) + (c.cy() - home.1).powi(2)).sqrt();
        assert!(moved > 15.0, "child pulled along by {moved}");
        m.held = None;
        let mut frames = 0;
        while m.step(&d, &lay, (0.0, 0.0), 1.0, None, true, 0.016) {
            frames += 1;
            assert!(frames < 1500, "settles after release");
        }
        let (shown, _) = m.display(&lay);
        assert_eq!(shown.get(child).unwrap().cx(), home.0);
    }

    #[test]
    fn focus_fades_and_edges_know_their_ends() {
        let d = sample();
        let lay = layout(&d, &Stub);
        let k = d.get(d.root).children.clone();
        let mut m = Motion::default();
        let l = lit(&d, k[0]);
        m.step(&d, &lay, (0.0, 0.0), 1.0, Some(&l), false, 0.016);
        assert_eq!(m.alpha(k[0]), 1.0);
        assert_eq!(m.alpha(k[1]), DIM);
        let (_, ends) = m.display(&lay);
        let to_k1 = lay.edges.iter().zip(&ends).find(|(_, e)| e.1 == Some(k[1]));
        assert!(to_k1.is_some() && to_k1.unwrap().1 .0 == Some(d.root), "root → branch edge found");
    }

    #[test]
    fn labels_fade_with_zoom() {
        let d = sample();
        let lay = layout(&d, &Stub);
        let root = lay.get(d.root).unwrap();
        let branch = lay.get(d.get(d.root).children[0]).unwrap();
        let leaf = lay.get(d.get(d.get(d.root).children[0]).children[0]).unwrap();
        assert_eq!(label_alpha(root, 0.1), 1.0);
        assert_eq!(label_alpha(leaf, 1.0), 1.0);
        assert_eq!(label_alpha(leaf, 0.3), 0.0);
        assert!(label_alpha(branch, 0.3) > 0.0, "branches outlast leaves");
        assert_eq!(label_alpha(branch, 0.2), 0.0);
    }
}
