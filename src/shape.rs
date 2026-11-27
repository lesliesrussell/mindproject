//! Node and connector outlines for the drawn node styles (Bubbles, Underline,
//! Cartoon, Hand-drawn). Geometry only, in map coordinates: the window
//! (GPUI paths) and the SVG exporter both draw from it, so the screen and
//! every export match. Classic boxes and pills are still plain rectangles
//! drawn by each renderer directly.

use crate::layout::{EdgeShape, Placed, Style, RING};
use crate::theme::{branch, th, NodeStyle};

#[derive(Copy, Clone, Debug, PartialEq)]
pub enum Seg {
    Move(f32, f32),
    Line(f32, f32),
    /// Cubic Bézier: control 1, control 2, end.
    Cubic((f32, f32), (f32, f32), (f32, f32)),
    Close,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub segs: Vec<Seg>,
    pub fill: Option<u32>,
    /// Color and width.
    pub stroke: Option<(u32, f32)>,
}

impl Shape {
    /// The same shape moved by (dx, dy).
    fn offset(&self, dx: f32, dy: f32) -> Shape {
        let m = |(x, y): (f32, f32)| (x + dx, y + dy);
        let segs = self
            .segs
            .iter()
            .map(|s| match *s {
                Seg::Move(x, y) => Seg::Move(x + dx, y + dy),
                Seg::Line(x, y) => Seg::Line(x + dx, y + dy),
                Seg::Cubic(a, b, c) => Seg::Cubic(m(a), m(b), m(c)),
                Seg::Close => Seg::Close,
            })
            .collect();
        Shape { segs, fill: self.fill, stroke: self.stroke }
    }
}

/// SVG path data for segments, translated by (ox, oy).
pub fn svg_d(segs: &[Seg], ox: f32, oy: f32) -> String {
    let mut d = String::new();
    for s in segs {
        let part = match *s {
            Seg::Move(x, y) => format!("M{:.1} {:.1}", x + ox, y + oy),
            Seg::Line(x, y) => format!("L{:.1} {:.1}", x + ox, y + oy),
            Seg::Cubic(a, b, c) => format!("C{:.1} {:.1} {:.1} {:.1} {:.1} {:.1}", a.0 + ox, a.1 + oy, b.0 + ox, b.1 + oy, c.0 + ox, c.1 + oy),
            Seg::Close => "Z".to_string(),
        };
        d.push_str(&part);
    }
    d
}

// ---- deterministic noise ----------------------------------------------------------

/// A stable seed for a node from its stored id, so its wobble never changes.
pub fn seed_of(s: &str) -> u64 {
    // FNV-1a
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// Uniform in [-1, 1] for (seed, i).
fn noise(seed: u64, i: u64) -> f32 {
    // splitmix64
    let mut z = seed.wrapping_add(i.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 11) as f32 / (1u64 << 53) as f32 * 2.0 - 1.0
}

/// Smooth noise: values at every `step`-th point, eased in between.
fn smooth(seed: u64, i: usize, step: usize) -> f32 {
    let k = (i / step) as u64;
    let t = (i % step) as f32 / step as f32;
    let t = t * t * (3.0 - 2.0 * t);
    noise(seed, k) * (1.0 - t) + noise(seed, k + 1) * t
}

// ---- outlines ----------------------------------------------------------------------

const K: f32 = 0.552_284_8; // circle-to-cubic constant

fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<Seg> {
    let (kx, ky) = (rx * K, ry * K);
    vec![
        Seg::Move(cx + rx, cy),
        Seg::Cubic((cx + rx, cy + ky), (cx + kx, cy + ry), (cx, cy + ry)),
        Seg::Cubic((cx - kx, cy + ry), (cx - rx, cy + ky), (cx - rx, cy)),
        Seg::Cubic((cx - rx, cy - ky), (cx - kx, cy - ry), (cx, cy - ry)),
        Seg::Cubic((cx + kx, cy - ry), (cx + rx, cy - ky), (cx + rx, cy)),
        Seg::Close,
    ]
}

fn round_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Vec<Seg> {
    let r = r.min(w / 2.0).min(h / 2.0);
    let k = r * (1.0 - K);
    vec![
        Seg::Move(x + r, y),
        Seg::Line(x + w - r, y),
        Seg::Cubic((x + w - k, y), (x + w, y + k), (x + w, y + r)),
        Seg::Line(x + w, y + h - r),
        Seg::Cubic((x + w, y + h - k), (x + w - k, y + h), (x + w - r, y + h)),
        Seg::Line(x + r, y + h),
        Seg::Cubic((x + k, y + h), (x, y + h - k), (x, y + h - r)),
        Seg::Line(x, y + r),
        Seg::Cubic((x, y + k), (x + k, y), (x + r, y)),
        Seg::Close,
    ]
}

/// Points along a rounded rectangle's outline, about `step` apart, clockwise from the top-left.
fn round_rect_points(x: f32, y: f32, w: f32, h: f32, r: f32, step: f32) -> Vec<(f32, f32)> {
    let r = r.min(w / 2.0).min(h / 2.0);
    let mut pts = vec![];
    let line = |a: (f32, f32), b: (f32, f32), pts: &mut Vec<(f32, f32)>| {
        let len = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
        let n = (len / step).ceil().max(1.0) as usize;
        for i in 0..n {
            let t = i as f32 / n as f32;
            pts.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
        }
    };
    let arc = |c: (f32, f32), from: f32, pts: &mut Vec<(f32, f32)>| {
        let n = ((r * std::f32::consts::FRAC_PI_2) / step).ceil().max(1.0) as usize;
        for i in 0..n {
            let a = from + std::f32::consts::FRAC_PI_2 * i as f32 / n as f32;
            pts.push((c.0 + r * a.cos(), c.1 + r * a.sin()));
        }
    };
    use std::f32::consts::PI;
    line((x + r, y), (x + w - r, y), &mut pts);
    arc((x + w - r, y + r), -PI / 2.0, &mut pts);
    line((x + w, y + r), (x + w, y + h - r), &mut pts);
    arc((x + w - r, y + h - r), 0.0, &mut pts);
    line((x + w - r, y + h), (x + r, y + h), &mut pts);
    arc((x + r, y + h - r), PI / 2.0, &mut pts);
    line((x, y + h - r), (x, y + r), &mut pts);
    arc((x + r, y + r), PI, &mut pts);
    pts
}

/// One hand-drawn pass around a closed outline: each point pushed out or in a
/// little (smoothly), starting a touch early and running past the start so
/// the ends overlap like a pen stroke.
fn rough_loop(pts: &[(f32, f32)], seed: u64, amp: f32) -> Vec<Seg> {
    let n = pts.len();
    if n < 3 {
        return vec![];
    }
    let (cx, cy) = (pts.iter().map(|p| p.0).sum::<f32>() / n as f32, pts.iter().map(|p| p.1).sum::<f32>() / n as f32);
    let start = (noise(seed, 999).abs() * n as f32) as usize % n;
    let extra = (n / 10).max(2);
    let mut out = vec![];
    for k in 0..n + extra {
        let i = (start + k) % n;
        let (x, y) = pts[i];
        let (dx, dy) = (x - cx, y - cy);
        let len = (dx * dx + dy * dy).sqrt().max(0.001);
        let j = smooth(seed, k, 5) * amp + noise(seed ^ 0x55, k as u64) * amp * 0.25;
        // The overlapping tail drifts outward, as a pen does on a second pass.
        let drift = if k >= n { (k - n + 1) as f32 * 0.35 } else { 0.0 };
        let p = (x + dx / len * (j + drift), y + dy / len * (j + drift));
        out.push(if k == 0 { Seg::Move(p.0, p.1) } else { Seg::Line(p.0, p.1) });
    }
    out
}

/// A rough open polyline through `pts` (sampled densely), jittered sideways.
fn rough_line(pts: &[(f32, f32)], seed: u64, amp: f32) -> Vec<Seg> {
    let mut out = vec![];
    let n = pts.len();
    for (i, &(x, y)) in pts.iter().enumerate() {
        let (a, b) = (pts[i.saturating_sub(1)], pts[(i + 1).min(n - 1)]);
        let (tx, ty) = (b.0 - a.0, b.1 - a.1);
        let len = (tx * tx + ty * ty).sqrt().max(0.001);
        // Ends stay put so lines still meet their nodes.
        let taper = ((i.min(n - 1 - i)) as f32 / 4.0).min(1.0);
        let j = smooth(seed, i, 6) * amp * taper;
        let p = (x - ty / len * j, y + tx / len * j);
        out.push(if i == 0 { Seg::Move(p.0, p.1) } else { Seg::Line(p.0, p.1) });
    }
    out
}

fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ch = |c: u32, s: u32| ((c >> s) & 0xFF) as f32;
    let m = |s: u32| ((ch(a, s) * (1.0 - t) + ch(b, s) * t).round() as u32) << s;
    m(16) | m(8) | m(0)
}

/// Fill used behind a Cartoon node: its branch color washed into the surface.
pub fn cartoon_fill(color: Option<u8>) -> u32 {
    match color {
        Some(_) => mix(th().surface, branch(color), 0.22),
        None => mix(th().surface, th().accent(), 0.12),
    }
}

/// What to draw for a node in one of the drawn styles (empty for the rest),
/// back to front. `masked` adds a background-colored backing first, for
/// frameless nodes that connectors would otherwise cross.
pub fn node_shapes(p: &Placed, seed: u64, masked: bool) -> Vec<Shape> {
    let mut out = if masked { vec![Shape { segs: round_rect(p.x, p.y, p.w, p.h, 4.0), fill: Some(th().ground), stroke: None }] } else { vec![] };
    out.extend(drawn(p, seed));
    out
}

fn drawn(p: &Placed, seed: u64) -> Vec<Shape> {
    let (x, y, w, h) = (p.x + 1.0, p.y + 1.0, p.w - 2.0, p.h - 2.0);
    let line = if p.color.is_some() { branch(p.color) } else { th().ink };
    match p.style {
        Style::Ellipse => {
            let width = if p.color.is_none() { 2.5 } else { 2.0 };
            vec![Shape { segs: ellipse(x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0), fill: Some(th().surface), stroke: Some((line, width)) }]
        }
        Style::Underline => {
            let width = if p.color.is_none() { 3.0 } else { 2.0 };
            let ly = p.y + p.h - RING;
            vec![Shape { segs: vec![Seg::Move(p.x + RING, ly), Seg::Line(p.x + p.w - RING, ly)], fill: None, stroke: Some((line, width)) }]
        }
        Style::Cartoon => {
            let body = Shape { segs: round_rect(x, y, w - 2.0, h - 2.0, 10.0), fill: Some(cartoon_fill(p.color)), stroke: Some((th().ink, 2.5)) };
            let shadow = Shape { fill: Some(th().ink), stroke: None, ..body.offset(3.0, 3.0) };
            vec![shadow, body]
        }
        Style::Sketch => {
            let pts = round_rect_points(x + 1.0, y + 1.0, w - 2.0, h - 2.0, 6.0, 7.0);
            let width = if p.color.is_none() { 1.8 } else { 1.4 };
            let fill = Shape { segs: round_rect(x + 1.0, y + 1.0, w - 2.0, h - 2.0, 6.0), fill: Some(th().surface), stroke: None };
            let a = Shape { segs: rough_loop(&pts, seed, 1.6), fill: None, stroke: Some((line, width)) };
            let b = Shape { segs: rough_loop(&pts, seed ^ 0xA5A5, 1.3), fill: None, stroke: Some((line, width * 0.8)) };
            vec![fill, a, b]
        }
        Style::Plain | Style::Boxed | Style::Marker => vec![],
    }
}

/// A Card frame (board card, matrix cell) in a drawn style, or None to draw it as usual.
pub fn card_shapes(x: f32, y: f32, w: f32, h: f32, seed: u64) -> Option<Vec<Shape>> {
    match crate::theme::node_style() {
        NodeStyle::Cartoon => {
            let body = Shape { segs: round_rect(x, y, w - 3.0, h - 3.0, 10.0), fill: Some(th().surface), stroke: Some((th().ink, 2.5)) };
            let shadow = Shape { fill: Some(th().ink), stroke: None, ..body.offset(3.0, 3.0) };
            Some(vec![shadow, body])
        }
        NodeStyle::Sketch => {
            let pts = round_rect_points(x + 1.0, y + 1.0, w - 2.0, h - 2.0, 6.0, 9.0);
            Some(vec![
                Shape { segs: round_rect(x, y, w, h, 6.0), fill: Some(th().surface), stroke: None },
                Shape { segs: rough_loop(&pts, seed, 1.6), fill: None, stroke: Some((th().box_line, 1.4)) },
                Shape { segs: rough_loop(&pts, seed ^ 0xA5A5, 1.3), fill: None, stroke: Some((th().box_line, 1.1)) },
            ])
        }
        _ => None,
    }
}

/// Points along a connector, for roughening.
fn edge_points(shape: EdgeShape, pts: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let cubic = |a: (f32, f32), b: (f32, f32), c: (f32, f32), d: (f32, f32)| {
        let len = ((d.0 - a.0).powi(2) + (d.1 - a.1).powi(2)).sqrt();
        let n = (len / 6.0).ceil().clamp(4.0, 400.0) as usize;
        (0..=n)
            .map(|i| {
                let t = i as f32 / n as f32;
                let u = 1.0 - t;
                (
                    u * u * u * a.0 + 3.0 * u * u * t * b.0 + 3.0 * u * t * t * c.0 + t * t * t * d.0,
                    u * u * u * a.1 + 3.0 * u * u * t * b.1 + 3.0 * u * t * t * c.1 + t * t * t * d.1,
                )
            })
            .collect::<Vec<_>>()
    };
    match shape {
        EdgeShape::HCurve => {
            let ((xa, ya), (xb, yb)) = (pts[0], pts[1]);
            let mid = (xa + xb) / 2.0;
            cubic((xa, ya), (mid, ya), (mid, yb), (xb, yb))
        }
        EdgeShape::Link => cubic(pts[0], pts[1], pts[2], pts[3]),
        EdgeShape::Poly | EdgeShape::Stroke | EdgeShape::Dashed => {
            let mut out = vec![];
            for w in pts.windows(2) {
                let (a, b) = (w[0], w[1]);
                let len = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
                let n = (len / 6.0).ceil().max(1.0) as usize;
                for i in 0..n {
                    let t = i as f32 / n as f32;
                    out.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
                }
            }
            if let Some(l) = pts.last() {
                out.push(*l);
            }
            out
        }
    }
}

/// A connector drawn by hand: two slightly different rough strokes.
pub fn sketch_edge(shape: EdgeShape, pts: &[(f32, f32)]) -> [Vec<Seg>; 2] {
    let dense = edge_points(shape, pts);
    let seed = pts.iter().fold(0x1234_5678u64, |h, p| h.wrapping_mul(31).wrapping_add(((p.0 * 4.0) as i64 as u64) ^ ((p.1 * 4.0) as i64 as u64) << 20));
    [rough_line(&dense, seed, 1.4), rough_line(&dense, seed ^ 0xBEEF, 1.1)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{Align, Flow, Level, Side};

    fn placed(style: Style) -> Placed {
        Placed {
            id: crate::doc::NodeId(1),
            x: 10.0,
            y: 20.0,
            w: 120.0,
            h: 40.0,
            text_w: 80.0,
            depth: 1,
            side: Side::Right,
            flow: Flow::Right,
            color: Some(0),
            level: Level::Branch,
            style,
            align: Align::Left,
            pad_x: 10.0,
            pad_y: 4.0,
            badge_before: false,
            strong: false,
        }
    }

    fn bbox(segs: &[Seg]) -> (f32, f32, f32, f32) {
        let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        let mut add = |(x, y): (f32, f32)| {
            b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
        };
        for s in segs {
            match *s {
                Seg::Move(x, y) | Seg::Line(x, y) => add((x, y)),
                Seg::Cubic(_, _, c) => add(c),
                Seg::Close => {}
            }
        }
        b
    }

    #[test]
    fn shapes_stay_near_their_node() {
        for style in [Style::Ellipse, Style::Underline, Style::Cartoon, Style::Sketch] {
            let p = placed(style);
            let shapes = node_shapes(&p, seed_of("abc12345"), false);
            assert!(!shapes.is_empty(), "{style:?}");
            for s in &shapes {
                let (x0, y0, x1, y1) = bbox(&s.segs);
                assert!(x0 >= p.x - 4.0 && y0 >= p.y - 4.0 && x1 <= p.x + p.w + 4.0 && y1 <= p.y + p.h + 4.0, "{style:?} {x0} {y0} {x1} {y1}");
            }
        }
        assert!(node_shapes(&placed(Style::Boxed), 1, false).is_empty());
        assert_eq!(node_shapes(&placed(Style::Plain), 1, true).len(), 1, "mask only");
    }

    #[test]
    fn sketch_is_stable_and_differs_by_node() {
        let p = placed(Style::Sketch);
        assert_eq!(node_shapes(&p, seed_of("a"), false), node_shapes(&p, seed_of("a"), false), "same seed, same wobble");
        assert_ne!(node_shapes(&p, seed_of("a"), false), node_shapes(&p, seed_of("b"), false));
        let [a, b] = sketch_edge(EdgeShape::HCurve, &[(0.0, 0.0), (200.0, 80.0)]);
        assert!(a.len() > 10 && a != b);
        // Ends stay on the node anchors.
        assert_eq!(a[0], Seg::Move(0.0, 0.0));
        assert_eq!(*a.last().unwrap(), Seg::Line(200.0, 80.0));
    }

    #[test]
    fn svg_path_data() {
        let d = svg_d(&[Seg::Move(0.0, 0.0), Seg::Line(1.0, 2.0), Seg::Close], 10.0, 0.0);
        assert_eq!(d, "M10.0 0.0L11.0 2.0Z");
    }
}
