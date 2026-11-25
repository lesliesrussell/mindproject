//! Diagram export: SVG drawn from the layout, then PNG (resvg) and PDF
//! (svg2pdf) rendered from that SVG with the bundled fonts, so all three
//! match what is on screen.

use crate::doc::Doc;
use crate::layout::{EdgeShape, FrameKind, Layout, Level, Measure, Style, Align, BADGE_W, NOTE_W, RING};
use crate::theme::*;
use anyhow::{anyhow, Result};
use std::fmt::Write as _;
use std::sync::Arc;

const MARGIN: f32 = 32.0;

fn hex(c: u32) -> String {
    format!("#{c:06X}")
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn weight(l: Level) -> u32 {
    match l {
        Level::Root => 700,
        Level::Branch => 600,
        Level::Leaf | Level::Small => 400,
        Level::Heading => 600,
    }
}

/// The whole diagram as a standalone SVG document.
pub fn svg(doc: &Doc, lay: &Layout, m: &dyn Measure) -> String {
    let (x0, y0, x1, y1) = lay.bounds();
    let (ox, oy) = (MARGIN - x0, MARGIN - y0);
    let (w, h) = ((x1 - x0) + 2.0 * MARGIN, (y1 - y0) + 2.0 * MARGIN);
    let p = |x: f32, y: f32| format!("{:.1} {:.1}", x + ox, y + oy);
    let mut out = String::new();
    let _ = write!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w:.0}" height="{h:.0}" viewBox="0 0 {w:.0} {h:.0}" font-family="{SANS}">"#
    );
    let _ = write!(out, r#"<title>{}</title>"#, esc(&doc.get(doc.root).text));
    let _ = write!(out, r#"<rect width="100%" height="100%" fill="{}"/>"#, hex(th().ground));

    for f in &lay.frames {
        let (fill, stroke, r) = match f.kind {
            FrameKind::Column => (hex(th().column_bg), "none".to_string(), 6.0),
            FrameKind::Card => (hex(th().surface), hex(th().box_line), 4.0),
            FrameKind::Rule => (hex(th().line), "none".to_string(), 0.0),
        };
        let _ = write!(
            out,
            r#"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" rx="{r}" fill="{fill}" stroke="{stroke}"/>"#,
            f.x + ox,
            f.y + oy,
            f.w,
            f.h
        );
    }

    for e in &lay.edges {
        let color = hex(branch(e.color));
        match e.shape {
            EdgeShape::HCurve => {
                let ((xa, ya), (xb, yb)) = (e.pts[0], e.pts[1]);
                let mid = (xa + xb) / 2.0;
                let _ = write!(
                    out,
                    r#"<path d="M{} C{} {} {}" fill="none" stroke="{color}" stroke-width="{}" stroke-linecap="round"/>"#,
                    p(xa, ya),
                    p(mid, ya),
                    p(mid, yb),
                    p(xb, yb),
                    e.width
                );
            }
            EdgeShape::Poly => {
                let pts: Vec<String> = e.pts.iter().map(|(x, y)| p(*x, *y).replace(' ', ",")).collect();
                let _ = write!(out, r#"<polyline points="{}" fill="none" stroke="{color}" stroke-width="{}" stroke-linecap="round" stroke-linejoin="round"/>"#, pts.join(" "), e.width);
            }
            EdgeShape::Stroke | EdgeShape::Dashed => {
                let pts: Vec<String> = e.pts.iter().map(|(x, y)| p(*x, *y).replace(' ', ",")).collect();
                let dash = if e.shape == EdgeShape::Dashed { r#" stroke-dasharray="6 4""# } else { "" };
                let _ = write!(
                    out,
                    r#"<polyline points="{}" fill="none" stroke="{}" stroke-width="{}" stroke-linecap="round" stroke-linejoin="round"{dash}/>"#,
                    pts.join(" "),
                    hex(th().ink),
                    e.width
                );
            }
            EdgeShape::Link => {
                let (a, c1, c2, b) = (e.pts[0], e.pts[1], e.pts[2], e.pts[3]);
                let _ = write!(
                    out,
                    r#"<path d="M{} C{} {} {}" fill="none" stroke="{}" stroke-width="{}" stroke-dasharray="6 4"/>"#,
                    p(a.0, a.1),
                    p(c1.0, c1.1),
                    p(c2.0, c2.1),
                    p(b.0, b.1),
                    hex(th().neutral()),
                    e.width
                );
                let tri = arrow_head(c2, b);
                let pts: Vec<String> = tri.iter().map(|(x, y)| p(*x, *y).replace(' ', ",")).collect();
                let _ = write!(out, r#"<polygon points="{}" fill="{}"/>"#, pts.join(" "), hex(th().neutral()));
            }
        }
    }

    for t in &lay.texts {
        let fs = t.level.font_size();
        let lh = t.level.line_height();
        let color = hex(if t.muted { th().muted } else { th().ink });
        let w = if t.strong { 600 } else { weight(t.level) };
        let mut i = 0;
        for para in t.text.split('\n') {
            let lines = if para.is_empty() { vec![String::new()] } else { m.lines(para, t.level, t.w) };
            for line in lines {
                let by = t.y + oy + i as f32 * lh + lh * 0.5 + fs * 0.35;
                let _ = write!(out, r#"<text x="{:.1}" y="{by:.1}" font-size="{fs}" font-weight="{w}" fill="{color}">{}</text>"#, t.x + ox, esc(&line));
                i += 1;
            }
        }
    }

    for n in &lay.nodes {
        let node = doc.get(n.id);
        let (nx, ny) = (n.x + ox, n.y + oy);
        let text_color = match (n.level, n.color) {
            (Level::Heading, _) => hex(th().ink),
            (Level::Branch, Some(_)) => hex(branch(n.color)),
            _ => hex(th().ink),
        };
        match n.style {
            Style::Boxed => {
                let _ = write!(out, r#"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" rx="4" fill="{}" stroke="{}"/>"#, nx + 1.0, ny + 1.0, n.w - 2.0, n.h - 2.0, hex(th().surface), hex(th().box_line));
            }
            Style::Marker => {
                let _ = write!(
                    out,
                    r#"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" rx="{:.1}" fill="{}" stroke="{}" stroke-width="2"/>"#,
                    nx + 1.0,
                    ny + 1.0,
                    n.w - 2.0,
                    n.h - 2.0,
                    (n.h - 2.0) / 2.0,
                    hex(th().ground),
                    hex(branch(n.color))
                );
            }
            Style::Plain => {}
        }
        let folded = node.folded && !node.children.is_empty();
        let extras = if folded { BADGE_W } else { 0.0 } + if node.note.is_empty() { 0.0 } else { NOTE_W };
        let inner_l = nx + RING + n.pad_x + if n.badge_before { extras } else { 0.0 };
        let inner_r = inner_l + n.text_w;
        let lh = n.level.line_height();
        let fs = n.level.font_size();
        let shown = if node.text.is_empty() { " " } else { node.text.as_str() };
        let lines = m.lines(shown, n.level, n.text_w + 1.0);
        let (anchor, tx) = match n.align {
            Align::Left => ("start", inner_l),
            Align::Right => ("end", inner_r),
            Align::Center => ("middle", (inner_l + inner_r) / 2.0),
        };
        let top = ny + RING + n.pad_y;
        let fw = if n.strong { 600 } else { weight(n.level) };
        for (i, line) in lines.iter().enumerate() {
            let by = top + i as f32 * lh + lh * 0.5 + fs * 0.35;
            let _ = write!(out, r#"<text x="{tx:.1}" y="{by:.1}" font-size="{fs}" font-weight="{fw}" fill="{text_color}" text-anchor="{anchor}">{}</text>"#, esc(line));
        }
        // Fold badge and note mark sit after the text (before it on right-aligned nodes).
        let mut ex = if n.badge_before { nx + RING + n.pad_x } else { inner_r + 4.0 };
        let cy = ny + n.h / 2.0;
        if !node.note.is_empty() {
            let _ = write!(out, r#"<text x="{:.1}" y="{:.1}" font-family="{MONO}" font-size="12" fill="{}">¶</text>"#, ex, cy + 4.0, hex(th().muted));
            ex += NOTE_W;
        }
        if folded {
            let _ = write!(out, r#"<rect x="{:.1}" y="{:.1}" width="24" height="16" rx="8" fill="none" stroke="{}" stroke-width="1.5"/>"#, ex, cy - 8.0, hex(th().neutral()));
            let _ = write!(
                out,
                r#"<text x="{:.1}" y="{:.1}" font-size="11" font-weight="600" fill="{}" text-anchor="middle">{}</text>"#,
                ex + 12.0,
                cy + 4.0,
                hex(th().muted),
                node.children.len()
            );
        }
    }
    out.push_str("</svg>\n");
    out
}

/// Triangle for an arrow arriving at `tip` from the direction of `from`.
pub fn arrow_head(from: (f32, f32), tip: (f32, f32)) -> [(f32, f32); 3] {
    let (dx, dy) = (tip.0 - from.0, tip.1 - from.1);
    let len = (dx * dx + dy * dy).sqrt().max(0.001);
    let (ux, uy) = (dx / len, dy / len);
    let (bx, by) = (tip.0 - ux * 9.0, tip.1 - uy * 9.0);
    [tip, (bx - uy * 4.5, by + ux * 4.5), (bx + uy * 4.5, by - ux * 4.5)]
}

fn tree(svg: &str) -> Result<usvg::Tree> {
    let mut db = usvg::fontdb::Database::new();
    for f in FONTS {
        db.load_font_data(f.to_vec());
    }
    let opts = usvg::Options { fontdb: Arc::new(db), font_family: SANS.to_string(), ..Default::default() };
    usvg::Tree::from_str(svg, &opts).map_err(|e| anyhow!("could not read the drawing: {e}"))
}

/// PNG at twice the drawing size, for sharp results on high-density screens.
pub fn png(svg: &str) -> Result<Vec<u8>> {
    let t = tree(svg)?;
    let scale = 2.0;
    let size = t.size();
    let (w, h) = ((size.width() * scale).ceil() as u32, (size.height() * scale).ceil() as u32);
    if w as u64 * h as u64 > 16_000 * 16_000 {
        return Err(anyhow!("the map is too large for a PNG ({w}×{h} px); export SVG or PDF instead"));
    }
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w.max(1), h.max(1)).ok_or_else(|| anyhow!("could not allocate a {w}×{h} image"))?;
    resvg::render(&t, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    pixmap.encode_png().map_err(|e| anyhow!("PNG encoding failed: {e}"))
}

/// One-page PDF, page sized to the drawing, fonts embedded.
pub fn pdf(svg: &str) -> Result<Vec<u8>> {
    let t = tree(svg)?;
    svg2pdf::to_pdf(&t, svg2pdf::ConversionOptions::default(), svg2pdf::PageOptions::default()).map_err(|e| anyhow!("PDF conversion failed: {e:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::LayoutKind;
    use crate::layout::{layout, tests::sample, tests::Stub};

    #[test]
    fn svg_png_pdf_for_every_kind() {
        for kind in LayoutKind::ALL {
            let mut d = sample();
            d.layout = kind;
            let kids = d.get(d.root).children.clone();
            d.toggle_link(kids[0], kids[2]);
            d.get_mut(kids[1]).note = "a note".into();
            d.get_mut(kids[3]).folded = true;
            d.get_mut(kids[0]).text = "R&D <fast> \"quoted\"".into();
            let l = layout(&d, &Stub);
            let s = svg(&d, &l, &Stub);
            assert!(s.contains("R&amp;D &lt;fast&gt;"), "{kind:?} escapes text");
            assert!(s.contains("stroke-dasharray"), "{kind:?} draws the link");
            let png = png(&s).unwrap();
            assert_eq!(&png[1..4], b"PNG");
            let pdf = pdf(&s).unwrap();
            assert!(pdf.starts_with(b"%PDF"));
        }
    }

    #[test]
    fn arrow_points_at_tip() {
        let a = arrow_head((0.0, 0.0), (10.0, 0.0));
        assert_eq!(a[0], (10.0, 0.0));
        assert!(a[1].0 < 10.0 && a[2].0 < 10.0);
    }
}
