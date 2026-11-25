//! GPUI rendering of the app state. Everything the keyboard drives arrives at
//! the bottom edge: status line, then file bar, then the leader panel,
//! palette or key sheet. The map itself has no chrome.

use crate::app::{display_path, App, Mode, Row, Tone};
use crate::keys::{self, PaletteKind, Target};
use crate::layout::{Level, Measure, Side, BADGE_W, NOTE_W, PAD_X, RING};
use crate::search::NodeHit;
use gpui::{
    canvas, div, point, prelude::*, px, rgb, rgba, App as GpuiApp, Context, FocusHandle, Font, FontWeight, HighlightStyle, Hsla,
    KeyDownEvent, Keystroke, PathBuilder, SharedString, StyledText, TextRun, Window, WindowTextSystem,
};
use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

// ---- design tokens ----------------------------------------------------------

pub const SANS: &str = "Instrument Sans";
pub const MONO: &str = "IBM Plex Mono";

const GROUND: u32 = 0xF5F5F2;
const INK: u32 = 0x1B1D1F;
const MUTED: u32 = 0x55595F;
const LINE: u32 = 0xDCDCD6;
const STATUS_BG: u32 = 0xEAEAE5;
const WHITE: u32 = 0xFFFFFF;
const SHEET: u32 = 0x1B1D1F;
const SHEET_TEXT: u32 = 0xD9DAD6;
const SHEET_MUTED: u32 = 0xA4A7AB;
const SHEET_ROW: u32 = 0x2E3135;
const SHEET_LINE: u32 = 0x34373B;
const SHEET_MARK: u32 = 0xF2C14E;
const HIT_BG: u32 = 0xFCE7A8;
const ERR_BG: u32 = 0xFBE9E1;
const ERR_LINE: u32 = 0xE8B9A6;
const ERR_TEXT: u32 = 0x8A2E0B;
const BLUE: u32 = 0x2B5BA8;
const ORANGE: u32 = 0xB4540E;
const TEAL: u32 = 0x1C7266;
const PURPLE: u32 = 0x6A47A3;
const BRANCH: [u32; 6] = [BLUE, ORANGE, TEAL, PURPLE, 0x9A3D7A, 0x5B6B1E];

const STATUS_H: f32 = 28.0;
const BAR_H: f32 = 34.0;

fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

fn font(family: &str, weight: FontWeight) -> Font {
    let mut f = gpui::font(SharedString::from(family.to_string()));
    f.weight = weight;
    f
}

fn level_weight(l: Level) -> FontWeight {
    match l {
        Level::Root => FontWeight::BOLD,
        Level::Branch => FontWeight::SEMIBOLD,
        Level::Leaf => FontWeight::NORMAL,
    }
}

// ---- text measurement ---------------------------------------------------------

struct GpuiMeasure {
    ts: Arc<WindowTextSystem>,
}

impl Measure for GpuiMeasure {
    fn measure(&self, text: &str, level: Level, max_width: f32) -> (f32, usize) {
        let run = TextRun {
            len: text.len(),
            font: font(SANS, level_weight(level)),
            color: c(INK),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let Ok(lines) = self.ts.shape_text(SharedString::from(text.to_string()), px(level.font_size()), &[run], Some(px(max_width)), None) else {
            return (max_width, 1);
        };
        let mut count = 0;
        let mut w: f32 = 0.0;
        for l in lines.iter() {
            let wraps = l.wrap_boundaries().len();
            count += wraps + 1;
            let total: f32 = l.width().into();
            if wraps == 0 {
                w = w.max(total);
                continue;
            }
            // Widest wrapped line: distance between successive wrap points, so a
            // wrapped label hugs its text instead of the full wrap width.
            let runs = &l.unwrapped_layout.runs;
            let mut start = 0.0_f32;
            for b in l.wrap_boundaries() {
                let x: f32 = runs.get(b.run_ix).and_then(|r| r.glyphs.get(b.glyph_ix)).map(|g| g.position.x.into()).unwrap_or(max_width);
                w = w.max(x - start);
                start = x;
            }
            w = w.max(total - start);
        }
        let w = (w + 2.0).min(max_width);
        (w, count.max(1))
    }
}

// ---- key normalization ----------------------------------------------------------

/// Turn a GPUI keystroke into the token the keymap uses, plus the text it types.
pub fn normalize(ks: &Keystroke) -> (String, Option<String>) {
    let m = &ks.modifiers;
    let typed = ks.key_char.clone();
    let named = matches!(
        ks.key.as_str(),
        "enter" | "tab" | "escape" | "backspace" | "delete" | "left" | "right" | "up" | "down" | "home" | "end" | "pageup" | "pagedown" | "space"
    ) || (ks.key.len() > 1 && ks.key.starts_with('f'));
    if !m.control && !m.alt && !m.platform && !named {
        if let Some(t) = &typed {
            if t.chars().count() == 1 {
                return (t.clone(), typed);
            }
        }
    }
    let mut s = String::new();
    if m.control {
        s.push_str("ctrl-");
    }
    if m.alt {
        s.push_str("alt-");
    }
    if m.platform {
        s.push_str("cmd-");
    }
    if m.shift && (named || m.control || m.platform) {
        s.push_str("shift-");
    }
    s.push_str(&ks.key);
    if s == "space" {
        return (s, Some(" ".into()));
    }
    (s, typed)
}

fn key_label(k: &str) -> String {
    k.split(' ')
        .map(|part| {
            if part == "-" || part == "+" {
                return part.to_string();
            }
            part.split('-')
                .map(|p| match p {
                    "ctrl" => "Ctrl".to_string(),
                    "alt" => "Alt".to_string(),
                    "cmd" => "Cmd".to_string(),
                    "shift" => "Shift".to_string(),
                    "enter" => "Enter".to_string(),
                    "tab" => "Tab".to_string(),
                    "escape" => "Esc".to_string(),
                    "space" => "Space".to_string(),
                    "left" => "←".to_string(),
                    "right" => "→".to_string(),
                    "up" => "↑".to_string(),
                    "down" => "↓".to_string(),
                    o => o.to_string(),
                })
                .collect::<Vec<_>>()
                .join("+")
        })
        .collect::<Vec<_>>()
        .join("")
}

// ---- the view -------------------------------------------------------------------

pub struct MindView {
    pub app: App,
    focus: FocusHandle,
    title: String,
    outline_scroll: f32,
    viewport_h: f32,
}

impl MindView {
    pub fn new(app: App, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window);
        let weak = cx.entity().downgrade();
        window.on_window_should_close(cx, move |_, cx| {
            weak.update(cx, |v, cx| {
                let ok = v.app.prepare_close();
                cx.notify();
                ok
            })
            .unwrap_or(true)
        });
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(400)).await;
            if this.update(cx, |v, cx| {
                v.app.tick(Instant::now());
                cx.notify();
            })
            .is_err()
            {
                break;
            }
        })
        .detach();
        MindView { app, focus, title: String::new(), outline_scroll: 0.0, viewport_h: 800.0 }
    }

    fn on_key(&mut self, ev: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let (tok, typed) = normalize(&ev.keystroke);
        if matches!(tok.as_str(), "shift" | "control" | "alt" | "platform" | "function" | "capslock") {
            return;
        }
        self.app.key(&tok, typed.as_deref());
        if self.app.quit || (tok == "cmd-w" && self.app.prepare_close()) {
            cx.quit();
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// Fit or follow the selection before drawing.
    fn update_camera(&mut self, vw: f32, vh: f32) {
        let app = &mut self.app;
        if app.fit_pending {
            app.fit_pending = false;
            let (x0, y0, x1, y1) = app.layout.bounds();
            let (bw, bh) = ((x1 - x0).max(1.0), (y1 - y0).max(1.0));
            // Fit never enlarges past 100%; + zooms further when wanted.
            app.zoom = ((vw - 96.0) / bw).min((vh - 96.0) / bh).clamp(0.25, 1.0);
            app.camera = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
            app.follow = false;
            return;
        }
        if !app.follow {
            return;
        }
        app.follow = false;
        let Some(p) = app.layout.get(app.selected) else { return };
        let z = app.zoom;
        let margin = 64.0;
        let bottom_reserved = 200.0_f32.min(vh * 0.3);
        let sx0 = (p.x - app.camera.0) * z + vw / 2.0;
        let sx1 = (p.x + p.w - app.camera.0) * z + vw / 2.0;
        let sy0 = (p.y - app.camera.1) * z + vh / 2.0;
        let sy1 = (p.y + p.h - app.camera.1) * z + vh / 2.0;
        if sx0 < margin {
            app.camera.0 -= (margin - sx0) / z;
        } else if sx1 > vw - margin {
            app.camera.0 += (sx1 - (vw - margin)) / z;
        }
        if sy0 < margin {
            app.camera.1 -= (margin - sy0) / z;
        } else if sy1 > vh - margin - bottom_reserved {
            app.camera.1 += (sy1 - (vh - margin - bottom_reserved)) / z;
        }
    }
}

fn styled(text: &str, marks: &[usize], base: Hsla, mark: HighlightStyle) -> StyledText {
    let ranges = char_marks_to_byte_ranges(text, marks);
    let _ = base;
    StyledText::new(SharedString::from(text.to_string())).with_highlights(ranges.into_iter().map(|r| (r, mark)))
}

fn char_marks_to_byte_ranges(text: &str, marks: &[usize]) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = vec![];
    let offsets: Vec<(usize, usize)> = text.char_indices().map(|(i, ch)| (i, i + ch.len_utf8())).collect();
    for &m in marks {
        if let Some(&(s, e)) = offsets.get(m) {
            if let Some(last) = out.last_mut() {
                if last.end == s {
                    last.end = e;
                    continue;
                }
            }
            out.push(s..e);
        }
    }
    out
}

fn caret_text(text: &str, cursor: usize) -> (String, Range<usize>) {
    let mut s = String::with_capacity(text.len() + 3);
    s.push_str(&text[..cursor]);
    let start = s.len();
    s.push('|');
    let end = s.len();
    s.push_str(&text[cursor..]);
    (s, start..end)
}

fn caret_style() -> HighlightStyle {
    HighlightStyle { color: Some(c(BLUE)), font_weight: Some(FontWeight::BOLD), ..Default::default() }
}

fn kc(label: &str) -> gpui::Div {
    div()
        .flex_none()
        .min_w(px(20.))
        .px(px(5.))
        .border_1()
        .border_color(c(MUTED))
        .rounded(px(3.))
        .font_family(MONO)
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(c(GROUND))
        .flex()
        .justify_center()
        .child(label.to_string())
}

impl Render for MindView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = format!("{} — mind", self.app.title());
        if title != self.title {
            window.set_window_title(&title);
            self.title = title;
        }
        let vp = window.viewport_size();
        let (vw, vh): (f32, f32) = (vp.width.into(), vp.height.into());
        let map_h = vh - STATUS_H;
        self.viewport_h = vh;
        let measure = GpuiMeasure { ts: window.text_system().clone() };
        self.app.relayout(&measure);
        self.update_camera(vw, map_h);

        let mut root = div()
            .id("mind")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(c(GROUND))
            .font_family(SANS)
            .text_color(c(INK));

        root = if self.app.outline { root.child(self.render_outline(vw, map_h)) } else { root.child(self.render_map(vw, map_h)) };

        // Bottom stack, measured upward from the window's bottom edge.
        let mut bottom = STATUS_H;
        let bar = self.render_bar(&mut bottom);
        if let Some(sheet) = self.render_sheet(vw, bottom) {
            root = root.child(sheet);
        } else if let Some(note) = self.render_note(bottom) {
            root = root.child(note);
        }
        if let Some(bar) = bar {
            root = root.child(bar);
        }
        root.child(self.render_status(vw))
    }
}

impl MindView {
    fn render_map(&self, vw: f32, vh: f32) -> impl IntoElement {
        let app = &self.app;
        let z = app.zoom;
        let cam = app.camera;
        let to_screen = move |x: f32, y: f32| ((x - cam.0) * z + vw / 2.0, (y - cam.1) * z + vh / 2.0);

        let edges: Vec<((f32, f32), (f32, f32), u32, f32)> = app
            .layout
            .edges
            .iter()
            .map(|e| (to_screen(e.from.0, e.from.1), to_screen(e.to.0, e.to.1), BRANCH[e.color as usize % 6], (e.width * z).max(1.0)))
            .collect();

        let mut layer = div().absolute().left_0().top_0().w(px(vw)).h(px(vh)).child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let ox: f32 = bounds.origin.x.into();
                    let oy: f32 = bounds.origin.y.into();
                    for ((x1, y1), (x2, y2), color, w) in &edges {
                        let mut b = PathBuilder::stroke(px(*w));
                        let mid = (x1 + x2) / 2.0;
                        b.move_to(point(px(ox + x1), px(oy + y1)));
                        b.cubic_bezier_to(point(px(ox + x2), px(oy + y2)), point(px(ox + mid), px(oy + y1)), point(px(ox + mid), px(oy + y2)));
                        if let Ok(path) = b.build() {
                            window.paint_path(path, c(*color));
                        }
                    }
                },
            )
            .absolute()
            .left_0()
            .top_0()
            .size_full(),
        );

        let editing = app.editing_title();
        let searching = app.search.is_some();
        for p in &app.layout.nodes {
            let (sx, sy) = to_screen(p.x, p.y);
            let (sw, sh) = (p.w * z, p.h * z);
            if sx + sw < -40.0 || sx > vw + 40.0 || sy + sh < -40.0 || sy > vh + 40.0 {
                continue;
            }
            let n = app.doc.get(p.id);
            let level = Level::of_depth(p.depth);
            let color = match level {
                Level::Branch => c(BRANCH[p.color.unwrap_or(0) as usize % 6]),
                _ => c(INK),
            };
            let is_sel = p.id == app.selected;
            let is_edit = editing.map(|(id, _)| id == p.id).unwrap_or(false);
            let mut node = div()
                .absolute()
                .left(px(sx))
                .top(px(sy))
                .min_w(px(sw))
                .h(px(sh))
                .px(px(PAD_X * z))
                .flex()
                .items_center()
                .gap(px(4.0 * z))
                .border(px(RING * z))
                .border_color(rgba(0x00000000))
                .rounded(px(4.0 * z))
                .text_size(px(level.font_size() * z))
                .line_height(px(level.line_height() * z))
                .font_weight(level_weight(level))
                .text_color(color);
            if p.side == Side::Left {
                node = node.flex_row_reverse().text_right();
            }
            if searching && app.is_search_hit(p.id) && !is_edit {
                node = node.bg(c(HIT_BG));
            }
            if is_edit {
                node = node.border_color(c(BLUE)).bg(c(WHITE)).text_color(c(INK));
            } else if is_sel && app.mode != Mode::Palette || is_sel && matches!(app.palette.as_ref().map(|p| p.kind), Some(PaletteKind::FindNode | PaletteKind::FullText | PaletteKind::MoveTo)) {
                node = node.border_color(c(INK));
            }
            let text_el = if let Some((_, ed)) = editing.filter(|(id, _)| *id == p.id) {
                let (s, r) = caret_text(&ed.text, ed.cursor);
                div().w(px(p.text_w * z + 8.0 * z)).child(StyledText::new(SharedString::from(s)).with_highlights([(r, caret_style())]))
            } else {
                div().w(px(p.text_w * z + 1.0)).child(n.text.clone())
            };
            let mut inner = div().flex().items_center().gap(px(4.0 * z)).child(text_el);
            if p.side == Side::Left {
                inner = inner.flex_row_reverse();
            }
            if n.folded && !n.children.is_empty() {
                inner = inner.child(
                    div()
                        .flex_none()
                        .w(px((BADGE_W - 6.0) * z))
                        .h(px(16.0 * z))
                        .rounded(px(8.0 * z))
                        .border(px(1.5 * z))
                        .border_color(c(0x6B6E73))
                        .flex()
                        .justify_center()
                        .items_center()
                        .text_size(px(11.0 * z))
                        .line_height(px(14.0 * z))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(MUTED))
                        .child(format!("{}", n.children.len())),
                );
            }
            if !n.note.is_empty() {
                inner = inner.child(
                    div().flex_none().w(px((NOTE_W - 4.0) * z)).font_family(MONO).text_size(px(12.0 * z)).text_color(c(MUTED)).font_weight(FontWeight::NORMAL).child("¶"),
                );
            }
            node = node.child(inner);
            layer = layer.child(node);
        }
        layer
    }

    fn render_outline(&mut self, vw: f32, vh: f32) -> impl IntoElement {
        let app = &self.app;
        let rows = app.doc.visible();
        let row_h = 30.0;
        let idx = rows.iter().position(|n| *n == app.selected).unwrap_or(0) as f32;
        let usable = vh - 220.0;
        let top = idx * row_h - self.outline_scroll;
        if top < 40.0 {
            self.outline_scroll = (idx * row_h - 40.0).max(0.0);
        } else if top > usable {
            self.outline_scroll = idx * row_h - usable;
        }
        let editing = self.app.editing_title();
        let app = &self.app;
        let width = (vw - 160.0).min(860.0);
        let mut list = div().absolute().top(px(32.0 - self.outline_scroll)).left(px((vw - width) / 2.0)).w(px(width)).flex().flex_col();
        for id in rows {
            let n = app.doc.get(id);
            let depth = app.doc.depth(id);
            let level = Level::of_depth(depth);
            let color = match (level, crate::layout::color_of(&app.doc, id)) {
                (Level::Branch, Some(col)) => c(BRANCH[col as usize % 6]),
                _ => c(INK),
            };
            let chevron = if n.children.is_empty() { "" } else if n.folded { "▸" } else { "▾" };
            let is_sel = id == app.selected;
            let is_edit = editing.map(|(e, _)| e == id).unwrap_or(false);
            let mut row = div()
                .h(px(row_h))
                .pl(px(10.0 + depth as f32 * 22.0))
                .pr(px(10.))
                .flex()
                .items_center()
                .gap(px(8.))
                .rounded(px(4.))
                .border_2()
                .border_color(rgba(0x00000000))
                .text_size(px(if depth == 0 { 17.0 } else { 14.0 }))
                .font_weight(level_weight(level))
                .text_color(color);
            if is_edit {
                row = row.border_color(c(BLUE)).bg(c(WHITE)).text_color(c(INK));
            } else if is_sel {
                row = row.border_color(c(INK));
            }
            if app.is_search_hit(id) && !is_edit {
                row = row.bg(c(HIT_BG));
            }
            let text: gpui::AnyElement = if is_edit {
                let (_, ed) = editing.unwrap();
                let (s, r) = caret_text(&ed.text, ed.cursor);
                StyledText::new(SharedString::from(s)).with_highlights([(r, caret_style())]).into_any_element()
            } else {
                div().flex_1().min_w_0().truncate().child(n.text.clone()).into_any_element()
            };
            row = row.child(div().w(px(12.)).text_size(px(11.)).text_color(c(MUTED)).child(chevron)).child(text);
            if n.folded && !n.children.is_empty() {
                row = row.child(div().font_family(MONO).text_size(px(11.)).text_color(c(MUTED)).child(format!("{}", n.children.len())));
            }
            if !n.note.is_empty() {
                row = row.child(div().font_family(MONO).text_size(px(12.)).text_color(c(MUTED)).child("¶"));
            }
            list = list.child(row);
        }
        div().absolute().left_0().top_0().w(px(vw)).h(px(vh)).overflow_hidden().child(list)
    }

    /// Conflict or error bar above the status line.
    fn render_bar(&self, bottom: &mut f32) -> Option<gpui::Div> {
        let app = &self.app;
        let base = |b: f32| {
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(b))
                .h(px(BAR_H))
                .px(px(16.))
                .flex()
                .items_center()
                .gap(px(22.))
                .bg(c(ERR_BG))
                .border_t_1()
                .border_color(c(ERR_LINE))
                .text_size(px(13.))
                .text_color(c(ERR_TEXT))
        };
        let key = |k: &str, label: &str| div().ml(px(22.)).flex().gap(px(6.)).child(div().font_family(MONO).font_weight(FontWeight::SEMIBOLD).child(k.to_string())).child(label.to_string());
        let el = if app.conflict {
            let mut d = base(*bottom)
                .child(div().font_weight(FontWeight::SEMIBOLD).child(format!("{} changed on disk since your last save.", app.title())))
                .child(key("r", "reload from disk"))
                .child(key("K", "keep mine and overwrite"));
            if app.mode == Mode::Insert {
                d = d.child(div().ml_auto().child("Finish editing first: Esc"));
            }
            d
        } else if let Some(msg) = &app.banner {
            base(*bottom).child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(msg.clone())).child(key("Esc", "dismiss"))
        } else {
            return None;
        };
        *bottom += BAR_H;
        Some(el)
    }

    fn sheet_base(&self, bottom: f32) -> gpui::Div {
        div().absolute().left_0().right_0().bottom(px(bottom)).bg(c(SHEET)).px(px(28.)).py(px(16.)).text_size(px(13.)).text_color(c(SHEET_TEXT))
    }

    fn render_sheet(&self, vw: f32, bottom: f32) -> Option<gpui::AnyElement> {
        let app = &self.app;
        if app.help {
            return Some(self.render_help(bottom).into_any_element());
        }
        if let Some(menu) = app.resolver.leader() {
            let mut grid = div().flex().gap(px(24.));
            for g in menu.groups {
                let mut col = div().flex_1().flex().flex_col().gap(px(6.)).child(
                    div().text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).text_color(c(SHEET_MUTED)).mb(px(2.)).child(g.name.to_uppercase()),
                );
                for it in g.items {
                    let label = match it.target {
                        Target::Sub(_) | Target::Act(_) | Target::Info => it.label,
                    };
                    col = col.child(div().flex().items_center().gap(px(10.)).child(kc(it.key)).child(label.to_string()));
                }
                grid = grid.child(col);
            }
            if menu.groups.len() < 5 {
                for _ in menu.groups.len()..5 {
                    grid = grid.child(div().flex_1());
                }
            }
            let mut sheet = self.sheet_base(bottom);
            if !menu.id.is_empty() {
                sheet = sheet.child(
                    div().flex().items_center().gap(px(10.)).mb(px(12.)).child(kc("Space")).child(kc(menu.id)).child(div().text_color(c(SHEET_MUTED)).child(menu.title.to_string())),
                );
            }
            return Some(sheet.child(grid).into_any_element());
        }
        if let Some(pal) = &app.palette {
            return Some(self.render_palette(pal, vw, bottom).into_any_element());
        }
        None
    }

    fn render_palette(&self, pal: &crate::app::Palette, vw: f32, bottom: f32) -> impl IntoElement {
        let app = &self.app;
        let width = (vw - 80.0).min(760.0);
        let prefix = match pal.kind {
            PaletteKind::Command => ":",
            PaletteKind::FindNode => "/",
            PaletteKind::FullText => "Search",
            PaletteKind::MoveTo => "Move under",
            PaletteKind::OpenRecent => "Open recent",
            PaletteKind::Open => "Open",
            PaletteKind::SaveAs => "Save as",
        };
        let (s, r) = caret_text(&pal.input.text, pal.input.cursor);
        let caret = HighlightStyle { color: Some(c(SHEET_MARK)), font_weight: Some(FontWeight::BOLD), ..Default::default() };
        let node_rows = pal.rows.iter().filter(|r| matches!(r, Row::Node(_))).count();
        let count = match pal.kind {
            PaletteKind::FindNode | PaletteKind::FullText | PaletteKind::MoveTo if !pal.input.text.trim().is_empty() => {
                format!("{node_rows} match{}", if node_rows == 1 { "" } else { "es" })
            }
            _ => String::new(),
        };
        let mut sheet = div()
            .absolute()
            .bottom(px(bottom))
            .left(px((vw - width) / 2.0))
            .w(px(width))
            .bg(c(SHEET))
            .rounded_t(px(6.))
            .overflow_hidden()
            .text_size(px(13.))
            .text_color(c(SHEET_TEXT))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(16.))
                    .py(px(12.))
                    .border_b_1()
                    .border_color(c(SHEET_LINE))
                    .font_family(MONO)
                    .text_size(px(14.))
                    .text_color(c(GROUND))
                    .child(div().text_color(c(SHEET_MUTED)).child(prefix))
                    .child(div().flex_1().min_w_0().child(StyledText::new(SharedString::from(s)).with_highlights([(r, caret)])))
                    .child(div().text_size(px(12.)).text_color(c(SHEET_MUTED)).child(count)),
            );

        let max_rows = (((self.viewport_h - 220.0) / 34.0) as usize).clamp(3, 9);
        let start = if pal.sel >= max_rows { pal.sel + 1 - max_rows } else { 0 };
        let mut last_section = "";
        let mark = HighlightStyle { color: Some(c(GROUND)), font_weight: Some(FontWeight::BOLD), ..Default::default() };
        let snip_mark = HighlightStyle { color: Some(c(SHEET_MARK)), font_weight: Some(FontWeight::SEMIBOLD), ..Default::default() };
        let mut body = div().flex().flex_col().pb(px(8.));
        if pal.rows.is_empty() && !pal.input.text.trim().is_empty() {
            let what = match pal.kind {
                PaletteKind::Command => "No command or node matches.",
                PaletteKind::FullText => "No title or note contains every word.",
                PaletteKind::OpenRecent | PaletteKind::Open => "No recent map matches.",
                _ => "No node matches.",
            };
            body = body.child(div().px(px(16.)).py(px(10.)).text_color(c(SHEET_MUTED)).child(what));
        }
        for (i, row) in pal.rows.iter().enumerate().skip(start).take(max_rows) {
            let section = match (row, pal.kind) {
                (Row::Ex(..), _) => "Run",
                (Row::Command(..), _) => "Commands",
                (Row::Node(_), PaletteKind::FullText) => "Titles and notes",
                (Row::Node(_), PaletteKind::MoveTo) => "New parent",
                (Row::Node(_), _) => "Nodes",
                (Row::Path(..), _) => "Recent maps",
            };
            if section != last_section {
                body = body.child(div().px(px(16.)).pt(px(8.)).pb(px(2.)).text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).text_color(c(SHEET_MUTED)).child(section.to_uppercase()));
                last_section = section;
            }
            let selected = i == pal.sel;
            let mut r = div().flex().items_center().gap(px(12.)).px(px(16.)).py(px(6.)).min_h(px(32.));
            if selected {
                r = r.bg(c(SHEET_ROW)).text_color(c(GROUND)).border_l(px(3.)).border_color(c(GROUND)).pl(px(13.));
            }
            r = match row {
                Row::Ex(_, label) => r.child(div().font_family(MONO).child(label.clone())).child(div().ml_auto().font_family(MONO).text_size(px(12.)).text_color(c(SHEET_MUTED)).child("Enter")),
                Row::Command(ci, marks) => {
                    let cmd = &keys::COMMANDS[*ci];
                    r.child(div().flex_none().child(styled(cmd.name, marks, c(SHEET_TEXT), mark)))
                        .child(div().flex_1().min_w_0().truncate().text_color(c(SHEET_MUTED)).child(cmd.detail))
                        .child(div().flex_none().font_family(MONO).text_size(px(12.)).text_color(c(SHEET_MUTED)).child(cmd.keys))
                }
                Row::Node(h) => self.palette_node_row(r, h, mark, snip_mark),
                Row::Path(p, marks) => {
                    let s = display_path(p);
                    let current = app.path.as_ref() == Some(p);
                    r.child(div().flex_1().min_w_0().truncate().child(styled(&s, marks, c(SHEET_TEXT), mark)))
                        .child(div().text_size(px(12.)).text_color(c(SHEET_MUTED)).child(if current { "open now" } else { "" }))
                }
            };
            body = body.child(r);
        }
        sheet = sheet.child(body);
        sheet
    }

    fn palette_node_row(&self, r: gpui::Div, h: &NodeHit, mark: HighlightStyle, snip_mark: HighlightStyle) -> gpui::Div {
        let app = &self.app;
        let n = app.doc.get(h.id);
        let title = if n.text.is_empty() { "Untitled".to_string() } else { n.text.clone() };
        let path: Vec<String> = app.doc.path(h.id).iter().rev().skip(1).rev().map(|p| app.doc.get(*p).text.clone()).collect();
        let crumb = path.join(" › ");
        let mut main = div().flex().items_center().gap(px(12.)).child(div().flex_none().max_w(px(380.)).truncate().child(styled(&title, &h.title_marks, c(SHEET_TEXT), mark)));
        let mut meta = crumb;
        if n.folded && !n.children.is_empty() {
            meta.push_str(&format!(" · folded, {} children", n.children.len()));
        }
        main = main.child(div().flex_1().min_w_0().truncate().text_color(c(SHEET_MUTED)).child(meta));
        let mut col = div().flex_1().min_w_0().flex().flex_col().gap(px(2.)).child(main);
        if let Some((snip, ranges)) = &h.snippet {
            let marks: Vec<usize> = ranges.iter().flat_map(|(a, b)| *a..*b).collect();
            col = col.child(div().truncate().text_size(px(12.)).text_color(c(SHEET_MUTED)).child(styled(snip, &marks, c(SHEET_MUTED), snip_mark)));
        }
        r.child(col)
    }

    fn render_help(&self, bottom: f32) -> impl IntoElement {
        let entries: Vec<(String, &str)> = keys::NORMAL.iter().filter(|(_, d, _)| !d.is_empty()).map(|(k, d, _)| (key_label(k), *d)).collect();
        let per = (entries.len() + 2) / 3;
        let mut cols = div().flex().gap(px(28.));
        let line = |k: String, d: &str| div().flex().gap(px(10.)).child(div().w(px(84.)).flex_none().font_family(MONO).text_size(px(12.)).text_color(c(GROUND)).child(k)).child(d.to_string());
        for (ci, chunk) in entries.chunks(per).enumerate() {
            let mut col = div().flex_1().flex().flex_col().gap(px(3.)).child(
                div().text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).text_color(c(SHEET_MUTED)).mb(px(4.)).child(if ci == 0 { "NORMAL MODE" } else { " " }),
            );
            for (k, d) in chunk {
                col = col.child(line(k.clone(), d));
            }
            cols = cols.child(col);
        }
        let insert = [("Enter", "Done, add sibling"), ("Tab", "Done, add child"), ("Esc", "Done"), ("Alt+Bksp", "Delete word"), ("Home End", "Line start / end")];
        let palette = [(":", "Commands and nodes"), ("/", "Find node by name"), ("Space /", "Search titles and notes"), ("↑ ↓", "Choose"), ("Tab", "Complete command"), ("Enter", "Run"), (":w :q :e", "Save, quit, open")];
        let mut extra = div().flex_1().flex().flex_col().gap(px(3.)).child(div().text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).text_color(c(SHEET_MUTED)).mb(px(4.)).child("INSERT MODE"));
        for (k, d) in insert {
            extra = extra.child(line(k.into(), d));
        }
        extra = extra.child(div().text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).text_color(c(SHEET_MUTED)).mt(px(10.)).mb(px(4.)).child("PALETTE"));
        for (k, d) in palette {
            extra = extra.child(line(k.into(), d));
        }
        self.sheet_base(bottom).child(cols.child(extra))
    }

    fn render_note(&self, bottom: f32) -> Option<impl IntoElement> {
        let app = &self.app;
        let editing = app.editing_note();
        let id = editing.map(|(id, _)| id).unwrap_or(app.selected);
        let n = app.doc.get(id);
        if editing.is_none() && (n.note.is_empty() || app.mode == Mode::Insert) {
            return None;
        }
        let mut panel = div()
            .absolute()
            .left(px(20.))
            .bottom(px(bottom + 16.))
            .w(px(400.))
            .max_h(px(260.))
            .overflow_hidden()
            .bg(c(WHITE))
            .border_1()
            .border_color(c(LINE))
            .rounded(px(4.))
            .px(px(12.))
            .py(px(10.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .text_size(px(13.))
            .line_height(px(19.))
            .child(div().text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).text_color(c(MUTED)).child("NOTE"));
        if let Some((_, ed)) = editing {
            panel = panel.border_2().border_color(c(BLUE));
            let (s, r) = caret_text(&ed.text, ed.cursor);
            panel = panel.child(div().child(StyledText::new(SharedString::from(s)).with_highlights([(r, caret_style())])));
        } else {
            panel = panel.child(div().text_color(c(INK)).child(n.note.clone()));
        }
        Some(panel)
    }

    fn render_status(&self, vw: f32) -> impl IntoElement {
        let app = &self.app;
        let (mode, color) = match app.mode {
            Mode::Normal => ("NORMAL", INK),
            Mode::Insert => ("INSERT", BLUE),
            Mode::Palette => match app.palette.as_ref().map(|p| p.kind) {
                Some(PaletteKind::FindNode) => ("FIND", TEAL),
                Some(PaletteKind::FullText) => ("SEARCH", TEAL),
                Some(PaletteKind::MoveTo) => ("MOVE", ORANGE),
                _ => ("COMMAND", PURPLE),
            },
        };
        let pending = app.resolver.pending_display();
        let hint = if app.help {
            "Any key closes".to_string()
        } else {
            match app.mode {
                Mode::Insert if app.editing_note().is_some() => "Enter new line · Esc done".into(),
                Mode::Insert => "Enter sibling · Tab child · Esc normal".into(),
                Mode::Palette => match app.palette.as_ref().map(|p| p.kind) {
                    Some(PaletteKind::FullText) if app.palette.as_ref().map(|p| p.input.text.is_empty()).unwrap_or(false) => "Type to search titles and notes · Esc close".into(),
                    Some(PaletteKind::Command) => "↑↓ choose · Tab complete · Enter run · Esc close".into(),
                    _ => "↑↓ choose · Enter go · Esc back".into(),
                },
                Mode::Normal if !pending.is_empty() => "waiting for key · Esc cancel".into(),
                Mode::Normal => "Space keys · : commands · / find".into(),
            }
        };
        let state = match (&app.path, app.has_unsaved()) {
            (None, _) => "not saved",
            (Some(_), true) => "modified ●",
            (Some(_), false) => "saved",
        };
        let middle: gpui::AnyElement = match &app.message {
            Some((m, tone, _)) => div()
                .px(px(12.))
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(c(if *tone == Tone::Error { ERR_TEXT } else { INK }))
                .font_weight(if *tone == Tone::Error { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                .child(m.clone())
                .into_any_element(),
            None => {
                let crumb = app.breadcrumb();
                let last = crumb.last().cloned().unwrap_or_default();
                let head = if crumb.len() > 1 { format!("{} › ", crumb[..crumb.len() - 1].join(" › ")) } else { String::new() };
                div().px(px(12.)).flex_1().min_w_0().truncate().child(StyledText::new(SharedString::from(format!("{head}{last}"))).with_highlights([(
                    head.len()..head.len() + last.len(),
                    HighlightStyle { color: Some(c(INK)), ..Default::default() },
                )])).into_any_element()
            }
        };
        let mut bar = div()
            .absolute()
            .left_0()
            .bottom_0()
            .w(px(vw))
            .h(px(STATUS_H))
            .flex()
            .items_center()
            .bg(c(STATUS_BG))
            .border_t_1()
            .border_color(c(LINE))
            .text_size(px(12.))
            .text_color(c(MUTED))
            .child(div().h_full().flex().items_center().px(px(12.)).bg(c(color)).text_color(c(GROUND)).font_family(MONO).font_weight(FontWeight::SEMIBOLD).child(mode));
        if !pending.is_empty() {
            bar = bar.child(div().px(px(10.)).font_family(MONO).font_weight(FontWeight::SEMIBOLD).text_color(c(INK)).child(pending));
        }
        let zoom = if (app.zoom - 1.0).abs() > 0.01 { format!("{:.0}%", app.zoom * 100.0) } else { String::new() };
        bar.child(middle)
            .child(div().flex_none().px(px(12.)).font_family(MONO).child(if vw >= 1000.0 || app.mode != Mode::Normal { hint } else { String::new() }))
            .child(div().flex_none().px(px(8.)).font_family(MONO).child(zoom))
            .child(div().flex_none().px(px(12.)).border_l_1().border_color(c(LINE)).text_color(c(INK)).child(app.title()))
            .child(div().flex_none().pr(px(12.)).child(state))
    }
}

pub fn load_fonts(cx: &mut GpuiApp) {
    let fonts: Vec<std::borrow::Cow<'static, [u8]>> = vec![
        include_bytes!("../assets/fonts/InstrumentSans-400.ttf").as_slice().into(),
        include_bytes!("../assets/fonts/InstrumentSans-500.ttf").as_slice().into(),
        include_bytes!("../assets/fonts/InstrumentSans-600.ttf").as_slice().into(),
        include_bytes!("../assets/fonts/InstrumentSans-700.ttf").as_slice().into(),
        include_bytes!("../assets/fonts/IBMPlexMono-Regular.ttf").as_slice().into(),
        include_bytes!("../assets/fonts/IBMPlexMono-Medium.ttf").as_slice().into(),
        include_bytes!("../assets/fonts/IBMPlexMono-SemiBold.ttf").as_slice().into(),
    ];
    if let Err(e) = cx.text_system().add_fonts(fonts) {
        eprintln!("mind: could not load bundled fonts: {e}");
    }
}
