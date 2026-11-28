//! GPUI rendering of the app state, mouse handling and platform text input.
//! Everything the keyboard drives arrives at the bottom edge: status line,
//! then file bar, then the leader panel, palette or key sheet. The diagram
//! itself has no chrome.

use crate::app::{display_path, App, DropPos, Mode, Row, Tone, TEMPLATES};
use crate::export;
use crate::keys::{self, PaletteKind, Target, TextEdit};
use crate::layout::{Align, EdgeShape, Flow, FrameKind, Level, Measure, Placed, Side, Style, BADGE_W, NOTE_W, RING};
use crate::search::NodeHit;
use crate::shape::{self, Seg, Shape};
use crate::theme::*;
use gpui::{
    canvas, div, point, prelude::*, px, rgb, rgba, App as GpuiApp, Bounds, ClipboardItem, Context, ElementInputHandler, EntityInputHandler, FocusHandle,
    Font, FontWeight, HighlightStyle, Hsla, KeyDownEvent, Keystroke, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathBuilder,
    FontStyle, Pixels, ScrollHandle, ScrollWheelEvent, SharedString, StrikethroughStyle, StyledText, TextRun, UTF16Selection, UnderlineStyle, Window, WindowBounds, WindowOptions,
    WindowTextSystem,
};
use std::cell::Cell;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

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
        Level::Leaf | Level::Small => FontWeight::NORMAL,
        Level::Heading => FontWeight::SEMIBOLD,
    }
}

/// What was drawn for the active text field, so a click can be mapped to a
/// caret position: bounds are captured at paint time.
#[derive(Clone)]
struct TextHit {
    bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    display: String,
    caret_byte: usize,
    family: &'static str,
    size: f32,
    weight: FontWeight,
    line_height: f32,
    align: Align,
    /// Display byte ranges drawn bold (hit testing shapes them the same way).
    bold: Vec<Range<usize>>,
}

/// One drawn line of a note, for placing the caret from a click.
struct NoteLineHit {
    hit: TextHit,
    line: crate::md::Line,
    /// Display byte where the caret glyph was inserted.
    caret: Option<usize>,
}

/// Wrap the element showing the active text so a click inside it places the
/// caret. Returns the hit info to keep on the view.
#[allow(clippy::too_many_arguments)]
fn caret_wrap(el: gpui::Div, ed: &TextEdit, family: &'static str, size: f32, weight: FontWeight, line_height: f32, align: Align, cx: &mut Context<MindView>) -> (TextHit, gpui::Div) {
    let cell: Rc<Cell<Option<Bounds<Pixels>>>> = Rc::new(Cell::new(None));
    let mut display = String::with_capacity(ed.text.len() + 1);
    display.push_str(&ed.text[..ed.cursor]);
    display.push('|');
    display.push_str(&ed.text[ed.cursor..]);
    let hit = TextHit { bounds: cell.clone(), display, caret_byte: ed.cursor, family, size, weight, line_height, align, bold: vec![] };
    let el = el
        .relative()
        .child(canvas(move |b, _, _| cell.set(Some(b)), |_, _, _, _| {}).absolute().top_0().left_0().size_full())
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                this.click_text(ev.position, window);
                cx.stop_propagation();
                cx.notify();
            }),
        );
    (hit, el)
}

/// Byte index in `display` closest to `local` (relative to the text's
/// top-left), following GPUI's wrapping at `wrap_w`.
fn index_for_point(ts: &WindowTextSystem, h: &TextHit, wrap_w: f32, local: (f32, f32)) -> usize {
    let run = |len: usize, w: FontWeight| TextRun { len, font: font(h.family, w), color: c(th().ink), background_color: None, underline: None, strikethrough: None };
    let mut runs = vec![];
    let mut at = 0;
    for r in &h.bold {
        if r.start > at {
            runs.push(run(r.start - at, h.weight));
        }
        runs.push(run(r.end - r.start, FontWeight::BOLD));
        at = r.end;
    }
    if at < h.display.len() || runs.is_empty() {
        runs.push(run(h.display.len() - at, h.weight));
    }
    let Ok(paras) = ts.shape_text(SharedString::from(h.display.clone()), px(h.size), &runs, Some(px(wrap_w + 1.0)), None) else {
        return h.display.len();
    };
    let mut y0 = 0.0;
    let mut base = 0;
    let n_paras = paras.len();
    for (pi, para) in paras.iter().enumerate() {
        let text_len = para.text.len();
        // Glyphs flattened: (byte index, x).
        let glyphs: Vec<(usize, f32)> = para.unwrapped_layout.runs.iter().flat_map(|r| r.glyphs.iter().map(|g| (g.index, g.position.x.into()))).collect();
        let total: f32 = para.width().into();
        // Segment starts as glyph positions in the flattened list.
        let mut starts = vec![0usize];
        let mut flat = 0usize;
        let mut run_offsets = vec![];
        for r in para.unwrapped_layout.runs.iter() {
            run_offsets.push(flat);
            flat += r.glyphs.len();
        }
        for b in para.wrap_boundaries() {
            starts.push(run_offsets.get(b.run_ix).copied().unwrap_or(0) + b.glyph_ix);
        }
        for (si, &gs) in starts.iter().enumerate() {
            let ge = starts.get(si + 1).copied().unwrap_or(glyphs.len());
            let last_line = si + 1 == starts.len();
            let below = local.1 >= y0 + h.line_height;
            if below && !(last_line && pi + 1 == n_paras) {
                y0 += h.line_height;
                continue;
            }
            let x0 = glyphs.get(gs).map(|g| g.1).unwrap_or(0.0);
            let x1 = glyphs.get(ge).map(|g| g.1).unwrap_or(total);
            let lw = x1 - x0;
            let off = match h.align {
                Align::Left => 0.0,
                Align::Right => (wrap_w - lw).max(0.0),
                Align::Center => ((wrap_w - lw) / 2.0).max(0.0),
            };
            let target = local.0 - off + x0;
            let end_byte = glyphs.get(ge).map(|g| g.0).unwrap_or(text_len);
            for i in gs..ge {
                let (byte, x) = glyphs[i];
                let next_x = glyphs.get(i + 1).map(|g| g.1).unwrap_or(total);
                if target < (x + next_x) / 2.0 {
                    return base + byte;
                }
            }
            return base + end_byte;
        }
        base += text_len + 1;
    }
    h.display.len()
}

// ---- text measurement ---------------------------------------------------------

pub struct GpuiMeasure {
    ts: Arc<WindowTextSystem>,
}

impl GpuiMeasure {
    fn shape(&self, text: &str, level: Level, max_width: f32) -> Option<Vec<gpui::WrappedLine>> {
        let run = TextRun { len: text.len(), font: font(crate::theme::node_style().font(), level_weight(level)), color: c(th().ink), background_color: None, underline: None, strikethrough: None };
        self.ts.shape_text(SharedString::from(text.to_string()), px(level.font_size()), &[run], Some(px(max_width)), None).ok().map(|v| v.into_iter().collect())
    }
}

impl Measure for GpuiMeasure {
    fn measure(&self, text: &str, level: Level, max_width: f32) -> (f32, usize) {
        let Some(lines) = self.shape(text, level, max_width) else {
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
            // Widest wrapped line, so a wrapped label hugs its text.
            let runs = &l.unwrapped_layout.runs;
            let mut start = 0.0_f32;
            for b in l.wrap_boundaries() {
                let x: f32 = runs.get(b.run_ix).and_then(|r| r.glyphs.get(b.glyph_ix)).map(|g| g.position.x.into()).unwrap_or(max_width);
                w = w.max(x - start);
                start = x;
            }
            w = w.max(total - start);
        }
        ((w + 2.0).min(max_width), count.max(1))
    }

    /// Exact wrapped lines from GPUI's wrapper (for export).
    fn lines(&self, text: &str, level: Level, max_width: f32) -> Vec<String> {
        let Some(lines) = self.shape(text, level, max_width) else {
            return vec![text.to_string()];
        };
        let mut out = vec![];
        for l in lines.iter() {
            let runs = &l.unwrapped_layout.runs;
            let src = l.text.to_string();
            let mut start = 0;
            for b in l.wrap_boundaries() {
                let idx = runs.get(b.run_ix).and_then(|r| r.glyphs.get(b.glyph_ix)).map(|g| g.index).unwrap_or(src.len());
                out.push(src[start..idx].trim_end().to_string());
                start = idx;
            }
            out.push(src[start..].trim_end().to_string());
        }
        out
    }
}

// ---- key normalization ----------------------------------------------------------

/// Turn a GPUI keystroke into the token the keymap uses.
pub fn normalize(ks: &Keystroke) -> String {
    let m = &ks.modifiers;
    let named = matches!(
        ks.key.as_str(),
        "enter" | "tab" | "escape" | "backspace" | "delete" | "left" | "right" | "up" | "down" | "home" | "end" | "pageup" | "pagedown" | "space"
    ) || (ks.key.len() > 1 && ks.key.starts_with('f'));
    if !m.control && !m.alt && !m.platform && !named {
        if let Some(t) = &ks.key_char {
            if t.chars().count() == 1 {
                return t.clone();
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
    s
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
                    "cmd" if cfg!(target_os = "macos") => "Cmd".to_string(),
                    "cmd" => "Ctrl".to_string(),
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

// ---- windows ------------------------------------------------------------------------

/// Open a window on `path` (or an untitled map; `pick_template` shows the
/// New map list first).
pub fn open_map_window(cx: &mut GpuiApp, path: Option<PathBuf>, pick_template: bool) {
    let mut app = App::new(crate::app::default_config_dir());
    if let Some(p) = &path {
        app.open_initial(p);
    } else if pick_template {
        app.apply(keys::Action::NewMap { force: true });
    }
    let (w, h) = std::env::var("MIND_WINDOW")
        .ok()
        .and_then(|s| {
            let (a, b) = s.split_once('x')?;
            Some((a.parse().ok()?, b.parse().ok()?))
        })
        .unwrap_or((1280.0, 800.0));
    let bounds = Bounds::centered(None, gpui::size(px(w), px(h)), cx);
    let _ = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(gpui::TitlebarOptions { title: Some("mind".into()), ..Default::default() }),
            window_min_size: Some(gpui::size(px(640.), px(420.))),
            ..Default::default()
        },
        |window, cx| cx.new(|cx| MindView::new(app, window, cx)),
    );
}

// ---- the view -------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum DragKind {
    Pan,
    Node(crate::doc::NodeId),
    /// Graph: hold a node and pull the network with it.
    Pull(crate::doc::NodeId),
}

#[derive(Clone, Copy)]
struct Drag {
    kind: DragKind,
    start: (f32, f32),
    last: (f32, f32),
    active: bool,
    target: Option<(crate::doc::NodeId, DropPos)>,
}

pub struct MindView {
    pub app: App,
    focus: FocusHandle,
    title: String,
    outline_scroll: f32,
    viewport: (f32, f32),
    drag: Option<Drag>,
    /// What is on screen between layouts: camera glide, sliding nodes, fades.
    motion: crate::motion::Motion,
    last_frame: Option<std::time::Instant>,
    /// Screen rect of the active text field, for the input method's popup.
    text_rect: Bounds<Pixels>,
    text_hit: Option<TextHit>,
    /// Lines of the note panel, for clicks.
    note_lines: Vec<NoteLineHit>,
    note_scroll: ScrollHandle,
    /// (cursor, text length) the note panel last scrolled for.
    note_followed: Option<(usize, usize)>,
    /// A drag that started in the note text selects.
    note_drag: bool,
    _quit_sub: gpui::Subscription,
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
        let quit_sub = cx.on_app_quit(|this: &mut MindView, _cx| {
            this.app.save_for_quit();
            async {}
        });
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(400)).await;
            if this
                .update(cx, |v, cx| {
                    v.app.tick(Instant::now());
                    cx.notify();
                })
                .is_err()
            {
                break;
            }
        })
        .detach();
        MindView {
            app,
            focus,
            title: String::new(),
            outline_scroll: 0.0,
            viewport: (1280.0, 800.0),
            drag: None,
            motion: crate::motion::Motion::default(),
            last_frame: None,
            text_rect: Bounds::default(),
            text_hit: None,
            note_lines: vec![],
            note_scroll: ScrollHandle::new(),
            note_followed: None,
            note_drag: false,
            _quit_sub: quit_sub,
        }
    }

    /// Apply requests the app made that need the window or the platform.
    fn after_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.app.theme_changed) {
            cx.refresh_windows();
        }
        if let Some(p) = self.app.new_window.take() {
            let pick = p.is_none();
            cx.defer(move |cx| open_map_window(cx, p, pick));
        }
        if self.app.quit_app {
            self.app.quit_app = false;
            cx.quit();
        } else if self.app.quit {
            window.remove_window();
        }
        cx.notify();
    }

    fn on_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let mut tok = normalize(&ev.keystroke);
        if !cfg!(target_os = "macos") {
            tok = keys::pc_keys(&tok, self.app.mode != Mode::Normal);
        }
        if std::env::var_os("MIND_DEBUG_KEYS").is_some() {
            eprintln!("key {:?} char {:?} mods {:?} -> {tok:?}", ev.keystroke.key, ev.keystroke.key_char, ev.keystroke.modifiers);
        }
        if matches!(tok.as_str(), "shift" | "control" | "alt" | "platform" | "function" | "capslock") {
            return;
        }
        if tok == "cmd-w" {
            if self.app.prepare_close() {
                window.remove_window();
            }
            cx.stop_propagation();
            cx.notify();
            return;
        }
        // Clipboard in text fields (the app has no Edit menu to do it).
        if matches!(tok.as_str(), "cmd-c" | "cmd-x" | "cmd-v") && self.app.mode != Mode::Normal {
            if let Some(f) = self.app.text_field() {
                let mut changed = false;
                match tok.as_str() {
                    "cmd-v" => {
                        if let Some(t) = cx.read_from_clipboard().and_then(|c| c.text()) {
                            f.insert(&t);
                            changed = true;
                        }
                    }
                    _ => {
                        if let Some(t) = f.selected_text() {
                            cx.write_to_clipboard(ClipboardItem::new_string(t));
                            if tok == "cmd-x" {
                                changed = f.delete_selection();
                            }
                        }
                    }
                }
                if changed {
                    self.app.text_changed();
                }
                cx.stop_propagation();
                self.after_change(window, cx);
                return;
            }
        }
        // Keys the app does not use in a text field go on to the platform
        // input method, which turns them into text (including IME and dead keys).
        if self.app.key(&tok) {
            cx.stop_propagation();
        }
        self.after_change(window, cx);
    }

    fn to_map(&self, sx: f32, sy: f32) -> (f32, f32) {
        let (vw, vh) = (self.viewport.0, self.viewport.1 - STATUS_H);
        let (z, cam) = (self.motion.zoom.max(0.01), self.motion.cam);
        ((sx - vw / 2.0) / z + cam.0, (sy - vh / 2.0) / z + cam.1)
    }

    fn badge_hit(&self, p: &Placed, mx: f32) -> bool {
        let n = self.app.doc.get(p.id);
        if !n.folded || n.children.is_empty() {
            return false;
        }
        if p.badge_before {
            mx <= p.x + BADGE_W + 8.0
        } else {
            mx >= p.x + p.w - BADGE_W - 8.0 - if n.note.is_empty() { 0.0 } else { NOTE_W } - if n.refs.is_empty() { 0.0 } else { NOTE_W }
        }
    }

    fn on_mouse_down(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (sx, sy): (f32, f32) = (ev.position.x.into(), ev.position.y.into());
        if self.app.outline {
            return;
        }
        let (mx, my) = self.to_map(sx, sy);
        let hit = self.app.layout.node_at(mx, my);
        let on_badge = hit.and_then(|id| self.app.layout.get(id)).map(|p| self.badge_hit(p, mx)).unwrap_or(false);
        self.app.click(hit, ev.click_count, on_badge);
        let graph = self.app.doc.layout == crate::doc::LayoutKind::Graph;
        let kind = match hit {
            // On a graph, dragging a node pulls the network; it springs back on release.
            Some(id) if graph && ev.button == MouseButton::Left && ev.click_count == 1 && self.app.mode == Mode::Normal => DragKind::Pull(id),
            Some(id) if ev.button == MouseButton::Left && !self.app.doc.is_root(id) && ev.click_count == 1 && !on_badge && self.app.mode == Mode::Normal => {
                DragKind::Node(id)
            }
            _ => DragKind::Pan,
        };
        self.drag = Some(Drag { kind, start: (sx, sy), last: (sx, sy), active: false, target: None });
        self.focus.focus(window);
        self.after_change(window, cx);
    }

    fn on_mouse_move(&mut self, ev: &MouseMoveEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut d) = self.drag else { return };
        if ev.pressed_button.is_none() {
            self.drag = None;
            self.motion.held = None;
            cx.notify();
            return;
        }
        let (sx, sy): (f32, f32) = (ev.position.x.into(), ev.position.y.into());
        if !d.active && ((sx - d.start.0).powi(2) + (sy - d.start.1).powi(2)).sqrt() > 4.0 {
            d.active = true;
        }
        if d.active {
            match d.kind {
                DragKind::Pan => {
                    let z = self.motion.zoom.max(0.01);
                    self.app.camera = (self.motion.cam.0 - (sx - d.last.0) / z, self.motion.cam.1 - (sy - d.last.1) / z);
                    self.motion.snap_camera(self.app.camera, self.app.zoom);
                    self.app.follow = false;
                }
                DragKind::Pull(id) => {
                    self.motion.held = Some((id, self.to_map(sx, sy)));
                }
                DragKind::Node(dragged) => {
                    let (mx, my) = self.to_map(sx, sy);
                    d.target = self.drop_target(dragged, mx, my);
                }
            }
        }
        d.last = (sx, sy);
        self.drag = Some(d);
        cx.notify();
    }

    fn drop_target(&self, dragged: crate::doc::NodeId, mx: f32, my: f32) -> Option<(crate::doc::NodeId, DropPos)> {
        let lay = &self.app.layout;
        let t = lay.nodes.iter().rev().find(|n| n.id != dragged && n.contains(mx, my))?;
        if self.app.doc.is_root(t.id) {
            return Some((t.id, DropPos::Child));
        }
        // The axis its siblings lie along decides before/after.
        let parent = self.app.doc.get(t.id).parent?;
        let horizontal = lay.get(parent).map(|p| p.flow == Flow::Down && p.side != Side::Root || p.flow == Flow::Down && !matches!(self.app.doc.layout, crate::doc::LayoutKind::Balanced | crate::doc::LayoutKind::RightTree)).unwrap_or(false);
        let f = if horizontal { (mx - t.x) / t.w } else { (my - t.y) / t.h };
        let pos = if f < 0.28 {
            DropPos::Before
        } else if f > 0.72 {
            DropPos::After
        } else {
            DropPos::Child
        };
        Some((t.id, pos))
    }

    fn on_mouse_up(&mut self, _ev: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.motion.held = None;
        if let Some(d) = self.drag.take() {
            if let (true, DragKind::Node(dragged), Some((target, pos))) = (d.active, d.kind, d.target) {
                self.app.drop_node(dragged, target, pos);
            }
        }
        self.after_change(window, cx);
    }

    fn on_scroll(&mut self, ev: &ScrollWheelEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let delta = ev.delta.pixel_delta(px(20.));
        let (dx, dy): (f32, f32) = (delta.x.into(), delta.y.into());
        if self.app.outline {
            self.outline_scroll = (self.outline_scroll - dy).max(0.0);
            self.app.follow = false;
            cx.notify();
            return;
        }
        if ev.modifiers.platform || ev.modifiers.control {
            // Zoom around the pointer.
            let (sx, sy): (f32, f32) = (ev.position.x.into(), ev.position.y.into());
            let (mx, my) = self.to_map(sx, sy);
            let z = (self.motion.zoom * (dy * 0.002).exp()).clamp(0.2, 4.0);
            self.app.zoom = z;
            let (vw, vh) = (self.viewport.0, self.viewport.1 - STATUS_H);
            self.app.camera = (mx - (sx - vw / 2.0) / z, my - (sy - vh / 2.0) / z);
        } else {
            let z = self.motion.zoom.max(0.01);
            self.app.camera = (self.motion.cam.0 - dx / z, self.motion.cam.1 - dy / z);
        }
        self.motion.snap_camera(self.app.camera, self.app.zoom);
        self.app.follow = false;
        cx.notify();
    }

    /// Fit or follow the selection before drawing.
    fn update_camera(&mut self, vw: f32, vh: f32) {
        self.app.update_camera(vw, vh);
    }

    fn click_text(&mut self, pos: gpui::Point<Pixels>, window: &mut Window) {
        let Some(h) = self.text_hit.clone() else { return };
        let Some(b) = h.bounds.get() else { return };
        let local: (f32, f32) = ((pos.x - b.origin.x).into(), (pos.y - b.origin.y).into());
        let idx = index_for_point(window.text_system(), &h, b.size.width.into(), local);
        // The drawn text has the caret glyph in it; map back to the real text.
        let real = if idx > h.caret_byte { idx - 1 } else { idx };
        self.app.set_cursor(real);
    }

    /// Put the note caret where a click landed in the note panel.
    fn click_note(&mut self, pos: gpui::Point<Pixels>, extend: bool, window: &mut Window) {
        // The line under the pointer, else the nearest one above it.
        let mut pick = None;
        for (i, l) in self.note_lines.iter().enumerate() {
            let Some(b) = l.hit.bounds.get() else { continue };
            if pos.y >= b.origin.y {
                pick = Some(i);
            }
            if pos.y < b.origin.y + b.size.height {
                break;
            }
        }
        let Some(l) = pick.or(if self.note_lines.is_empty() { None } else { Some(0) }).map(|i| &self.note_lines[i]) else { return };
        let Some(b) = l.hit.bounds.get() else { return };
        let local: (f32, f32) = ((pos.x - b.origin.x).into(), (pos.y - b.origin.y).into());
        let idx = index_for_point(window.text_system(), &l.hit, b.size.width.into(), local);
        let d = match l.caret {
            Some(c) if idx > c => idx - 1,
            _ => idx,
        };
        let src = l.line.to_source(d.min(l.line.display.len()));
        if extend {
            self.app.extend_to(src);
        } else {
            self.app.set_cursor(src);
        }
    }

    /// Render a pending SVG/PNG/PDF export or print job.
    fn run_visual_job(&mut self, measure: &GpuiMeasure) {
        let Some(job) = self.app.visual_job.take() else { return };
        let svg = export::svg(&self.app.doc, &self.app.layout, measure);
        let bytes = match job.format {
            keys::ExportFormat::Svg => Ok(svg.into_bytes()),
            keys::ExportFormat::Png => export::png(&svg),
            _ => export::pdf(&svg),
        };
        let bytes = match bytes {
            Ok(b) => b,
            Err(e) => return self.app.error(format!("Export failed: {e:#}")),
        };
        let path = if job.print {
            let stem = self.app.path.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "untitled".into());
            std::env::temp_dir().join(format!("{stem} (print).pdf"))
        } else {
            match self.app.export_path(job.format) {
                Some(p) => p,
                None => return,
            }
        };
        if let Err(e) = crate::doc::write_atomic(&path, &bytes) {
            return self.app.error(format!("Export failed: {e:#}"));
        }
        if job.print {
            let opener = if cfg!(target_os = "macos") {
                std::process::Command::new("open").arg(&path).spawn()
            } else if cfg!(target_os = "windows") {
                std::process::Command::new("cmd").args(["/C", "start", ""]).arg(&path).spawn()
            } else {
                std::process::Command::new("xdg-open").arg(&path).spawn()
            };
            match opener {
                Ok(_) => self.app.info("Opened the diagram as a PDF in your viewer. Print from there."),
                Err(e) => self.app.error(format!("Could not open {}: {e}", display_path(&path))),
            }
        } else {
            self.app.info(format!("Exported to {}", display_path(&path)));
        }
    }
}

// ---- platform text input ------------------------------------------------------------

impl EntityInputHandler for MindView {
    fn text_for_range(&mut self, range_utf16: Range<usize>, actual: &mut Option<Range<usize>>, _: &mut Window, _: &mut Context<Self>) -> Option<String> {
        let f = self.app.text_field()?;
        let r = f.range_from_utf16(&range_utf16);
        actual.replace(f.range_to_utf16(&r));
        Some(f.text[r].to_string())
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        let f = self.app.text_field()?;
        if let Some(r) = f.selection() {
            return Some(UTF16Selection { range: f.range_to_utf16(&r), reversed: f.cursor < r.end });
        }
        let c = f.to_utf16(f.cursor);
        Some(UTF16Selection { range: c..c, reversed: false })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        let f = match self.app.mode {
            Mode::Insert => self.app.edit.as_ref().map(|(_, e)| e),
            Mode::Palette => self.app.palette.as_ref().map(|p| &p.input),
            Mode::Normal => None,
        }?;
        f.marked.as_ref().map(|r| f.range_to_utf16(r))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(f) = self.app.text_field() {
            f.marked = None;
        }
        cx.notify();
    }

    fn replace_text_in_range(&mut self, range_utf16: Option<Range<usize>>, text: &str, _: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = self.app.text_field() else { return };
        let range = range_utf16.map(|r| f.range_from_utf16(&r)).or(f.marked.clone()).or(f.selection()).unwrap_or(f.cursor..f.cursor);
        f.replace(range, text, false);
        self.app.text_changed();
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        text: &str,
        new_selected_utf16: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(f) = self.app.text_field() else { return };
        let range = range_utf16.map(|r| f.range_from_utf16(&r)).or(f.marked.clone()).or(f.selection()).unwrap_or(f.cursor..f.cursor);
        f.replace(range.clone(), text, true);
        if let Some(sel) = new_selected_utf16 {
            // Offsets are relative to the inserted text.
            let inserted = TextEdit::new(text, true, f.multiline);
            f.cursor = range.start + inserted.from_utf16(sel.end);
        }
        self.app.text_changed();
        cx.notify();
    }

    fn bounds_for_range(&mut self, _: Range<usize>, _: Bounds<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<Bounds<Pixels>> {
        Some(self.text_hit.as_ref().and_then(|h| h.bounds.get()).unwrap_or(self.text_rect))
    }

    fn character_index_for_point(&mut self, _: gpui::Point<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        None
    }
}

// ---- rendering helpers --------------------------------------------------------------------

fn styled(text: &str, marks: &[usize], mark: HighlightStyle) -> StyledText {
    let ranges = char_marks_to_byte_ranges(text, marks);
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

/// Text with a caret inserted, and the composition underlined.
fn edit_text(ed: &TextEdit, caret_color: u32, underline_color: u32) -> StyledText {
    let mut s = String::with_capacity(ed.text.len() + 3);
    s.push_str(&ed.text[..ed.cursor]);
    let cs = s.len();
    s.push('|');
    let ce = s.len();
    s.push_str(&ed.text[ed.cursor..]);
    let mut hl = vec![(cs..ce, HighlightStyle { color: Some(c(caret_color)), font_weight: Some(FontWeight::BOLD), ..Default::default() })];
    if let Some(m) = &ed.marked {
        let shift = |b: usize| if b >= ed.cursor { b + (ce - cs) } else { b };
        let (a, b) = (shift(m.start), shift(m.end));
        let underline = HighlightStyle { underline: Some(UnderlineStyle { thickness: px(1.), color: Some(c(underline_color)), wavy: false }), ..Default::default() };
        // Split around the caret so ranges do not overlap.
        if a < cs && b > ce {
            hl.push((a..cs, underline));
            hl.push((ce..b, underline));
        } else if b <= cs || a >= ce {
            hl.push((a..b, underline));
        }
        hl.sort_by_key(|(r, _)| r.start);
    }
    StyledText::new(SharedString::from(s)).with_highlights(hl)
}

/// One line of live-preview Markdown, with the caret glyph inserted at
/// display byte `caret`. Returns the element and what a click needs.
fn md_line(l: &crate::md::Line, caret: Option<usize>, sel: Option<Range<usize>>, base: f32) -> (gpui::Div, TextHit) {
    use crate::md::Block;
    let t = th();
    let (size, weight) = match l.block {
        Block::Heading(1) => (base + 7.0, FontWeight::SEMIBOLD),
        Block::Heading(2) => (base + 4.0, FontWeight::SEMIBOLD),
        Block::Heading(3) => (base + 2.0, FontWeight::SEMIBOLD),
        Block::Heading(_) => (base, FontWeight::SEMIBOLD),
        Block::Code | Block::Fence => (base - 1.0, FontWeight::NORMAL),
        _ => (base, FontWeight::NORMAL),
    };
    let family = if matches!(l.block, Block::Code | Block::Fence) { MONO } else { SANS };
    let line_height = (size * 1.46).round();
    let hl_for = |st: crate::md::Style| {
        let mut h = HighlightStyle::default();
        if st.bold {
            h.font_weight = Some(FontWeight::BOLD);
        }
        if st.italic {
            h.font_style = Some(FontStyle::Italic);
        }
        if st.code && !matches!(l.block, Block::Code | Block::Fence) {
            h.background_color = Some(c(t.column_bg));
        }
        if st.strike {
            h.strikethrough = Some(StrikethroughStyle { thickness: px(1.), color: Some(c(t.muted)) });
            h.color = Some(c(t.muted));
        }
        if st.link {
            h.color = Some(c(t.accent()));
            h.underline = Some(UnderlineStyle { thickness: px(1.), color: Some(c(t.accent())), wavy: false });
        }
        if st.marker {
            h.color = Some(c(t.muted));
        }
        h
    };
    // Highlights must not overlap: cut the line at every run, selection and
    // caret boundary and style each piece from what covers it.
    let n = l.display.len();
    let sel = sel.filter(|r| r.start < r.end);
    let mut cuts: Vec<usize> = vec![0, n];
    for (r, _) in &l.runs {
        cuts.extend([r.start, r.end]);
    }
    if let Some(r) = &sel {
        cuts.extend([r.start, r.end]);
    }
    if let Some(cp) = caret {
        cuts.push(cp);
    }
    cuts.retain(|c| *c <= n);
    cuts.sort_unstable();
    cuts.dedup();
    let sel_bg: Hsla = rgba((t.accent() << 8) | 0x40).into();
    let mut display = l.display.clone();
    let mut hl: Vec<(Range<usize>, HighlightStyle)> = vec![];
    let mut bold: Vec<Range<usize>> = vec![];
    // After the caret glyph goes in at `cp`, later bytes move up by one.
    let s0 = |a: usize| if caret.is_some_and(|cp| a >= cp) { a + 1 } else { a };
    let s1 = |b: usize| if caret.is_some_and(|cp| b > cp) { b + 1 } else { b };
    for w in cuts.windows(2) {
        let (a, b) = (w[0], w[1]);
        if a >= b {
            continue;
        }
        let st = l.runs.iter().find(|(r, _)| r.start <= a && a < r.end).map(|(_, s)| *s).unwrap_or_default();
        let mut h = hl_for(st);
        if sel.as_ref().is_some_and(|r| r.start <= a && b <= r.end) {
            h.background_color = Some(sel_bg);
        }
        let range = s0(a)..s1(b);
        if h != HighlightStyle::default() {
            hl.push((range.clone(), h));
        }
        if st.bold {
            bold.push(range);
        }
    }
    if let Some(cp) = caret {
        display.insert(cp, '|');
        hl.push((cp..cp + 1, HighlightStyle { color: Some(c(t.accent())), font_weight: Some(FontWeight::BOLD), ..Default::default() }));
        bold.push(cp..cp + 1);
    }
    hl.sort_by_key(|(r, _)| r.start);
    bold.sort_by_key(|r| r.start);
    let cell: Rc<Cell<Option<Bounds<Pixels>>>> = Rc::new(Cell::new(None));
    let hit = TextHit { bounds: cell.clone(), display: display.clone(), caret_byte: caret.unwrap_or(usize::MAX), family, size, weight, line_height, align: Align::Left, bold };
    let text: gpui::AnyElement = if display.is_empty() {
        div().h(px(line_height)).into_any_element()
    } else {
        StyledText::new(SharedString::from(display)).with_highlights(hl).into_any_element()
    };
    let inner = div()
        .relative()
        .w_full()
        .min_h(px(line_height))
        .font_family(family)
        .text_size(px(size))
        .line_height(px(line_height))
        .font_weight(weight)
        .child(text)
        .child(canvas(move |b, _, _| cell.set(Some(b)), |_, _, _, _| {}).absolute().top_0().left_0().size_full());
    let mut row = div().w_full().flex().flex_row().text_color(c(t.ink));
    if !l.active && l.indent > 0 {
        row = row.pl(px(l.indent as f32 * 7.0));
    }
    match l.block {
        Block::Heading(n) if n <= 2 => row = row.pt(px(4.)),
        Block::Quote => row = row.child(div().flex_none().w(px(3.)).mr(px(9.)).rounded(px(1.5)).bg(c(t.line))).text_color(c(t.muted)),
        Block::Code | Block::Fence => row = row.bg(c(t.column_bg)).px(px(8.)),
        Block::Rule if !l.active => {
            let rule = div().absolute().left_0().right_0().top(px((line_height / 2.0).floor())).h(px(1.)).bg(c(t.line));
            return (row.child(inner.child(rule)), hit);
        }
        _ => {}
    }
    (row.child(inner), hit)
}

fn kc(label: &str) -> gpui::Div {
    div()
        .flex_none()
        .min_w(px(20.))
        .px(px(5.))
        .border_1()
        .border_color(c(th().sheet_muted))
        .rounded(px(3.))
        .font_family(MONO)
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(c(th().sheet_text))
        .flex()
        .justify_center()
        .child(label.to_string())
}

fn key_token(label: &str) -> String {
    match label {
        "Esc" => "escape".into(),
        "Enter" => "enter".into(),
        o => o.to_string(),
    }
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
        self.viewport = (vw, vh);
        self.text_hit = None;
        crate::theme::apply(matches!(window.appearance(), gpui::WindowAppearance::Dark | gpui::WindowAppearance::VibrantDark));
        let map_h = vh - STATUS_H;
        let measure = GpuiMeasure { ts: window.text_system().clone() };
        self.app.relayout(&measure);
        self.run_visual_job(&measure);
        self.update_camera(vw, map_h);
        let now = std::time::Instant::now();
        let dt = self.last_frame.map(|t| now.duration_since(t).as_secs_f32()).unwrap_or(0.0);
        self.last_frame = Some(now);
        let lit = crate::theme::focus_mode().then(|| crate::motion::lit(&self.app.doc, self.app.selected));
        let app = &self.app;
        if self.motion.step(&app.doc, &app.layout, app.camera, app.zoom, lit.as_ref(), crate::theme::motion() && !app.outline, dt) {
            window.request_animation_frame();
        }

        let mut root = div()
            .id("mind")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(c(th().ground))
            .font_family(SANS)
            .text_color(c(th().ink));

        let mut bottom = STATUS_H;
        let bar = self.render_bar(&mut bottom, cx);
        if self.app.note_page_edit().is_some() {
            if let Some(page) = self.render_note_page(vw, map_h, bar.is_some(), cx) {
                root = root.child(page);
            }
        } else if self.app.outline {
            root = root.child(self.render_outline(vw, map_h, cx));
        } else {
            root = root.child(self.render_map(vw, map_h, cx));
        }

        if let Some(sheet) = self.render_sheet(vw, vh, bottom, cx) {
            root = root.child(sheet);
        } else if self.app.note_page_edit().is_some() {
        } else if let Some(note) = self.render_note(bottom, cx) {
            root = root.child(note);
        }
        if let Some(bar) = bar {
            root = root.child(bar);
        }
        root = root.child(self.render_status(vw));

        // Let the platform input method talk to the active text field.
        if self.app.mode != Mode::Normal {
            let entity = cx.entity();
            let focus = self.focus.clone();
            let r = self.text_rect;
            root = root.child(
                canvas(|_, _, _| {}, move |bounds, _, window, cx| {
                    let b = if r.size.width > px(0.) { r } else { bounds };
                    window.handle_input(&focus, ElementInputHandler::new(b, entity), cx);
                })
                .absolute()
                .left_0()
                .top_0()
                .size(px(1.)),
            );
        }
        root
    }
}

impl MindView {
    fn render_map(&mut self, vw: f32, vh: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let mut text_rect = None;
        let app = &self.app;
        let z = self.motion.zoom.max(0.01);
        let cam = self.motion.cam;
        let (disp, edge_ends) = self.motion.display(&app.layout);
        let motion = &self.motion;
        // Zoomed far out, labels fade and nodes become dots (node map types only).
        let detail = crate::motion::animates(app.doc.layout);
        let label_a = |p: &Placed| if detail && p.id != app.selected { crate::motion::label_alpha(p, z) } else { 1.0 };
        let to_screen = move |x: f32, y: f32| ((x - cam.0) * z + vw / 2.0, (y - cam.1) * z + vh / 2.0);

        #[derive(Clone)]
        struct E {
            pts: Vec<(f32, f32)>,
            shape: EdgeShape,
            color: u32,
            /// Opacity (focus mode fades edges outside the lit branch).
            a: f32,
            w: f32,
            /// Hand-drawn strokes, already in screen coordinates.
            rough: Option<[Vec<Seg>; 2]>,
        }
        let ns = crate::theme::node_style();
        let to_screen_seg = move |s: &Seg| match *s {
            Seg::Move(x, y) => {
                let p = to_screen(x, y);
                Seg::Move(p.0, p.1)
            }
            Seg::Line(x, y) => {
                let p = to_screen(x, y);
                Seg::Line(p.0, p.1)
            }
            Seg::Cubic(a, b, c) => Seg::Cubic(to_screen(a.0, a.1), to_screen(b.0, b.1), to_screen(c.0, c.1)),
            Seg::Close => Seg::Close,
        };
        let edges: Vec<E> = disp
            .edges
            .iter()
            .zip(&edge_ends)
            .map(|(e, ends)| E {
                a: ends.0.map(|n| motion.alpha(n)).unwrap_or(1.0).min(ends.1.map(|n| motion.alpha(n)).unwrap_or(1.0)),
                pts: e.pts.iter().map(|(x, y)| to_screen(*x, *y)).collect(),
                shape: e.shape,
                color: if matches!(e.shape, EdgeShape::Stroke | EdgeShape::Dashed) {
                    th().ink
                } else if e.shape == EdgeShape::Link && ns == crate::theme::NodeStyle::Sketch {
                    th().neutral()
                } else {
                    branch(e.color)
                },
                w: (e.width * ns.edge_scale() * z).max(1.0),
                rough: (ns == crate::theme::NodeStyle::Sketch).then(|| shape::sketch_edge(e.shape, &e.pts).map(|v| v.iter().map(to_screen_seg).collect())),
            })
            .collect();

        let mut layer = div()
            .absolute()
            .left_0()
            .top_0()
            .w(px(vw))
            .h(px(vh))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::on_mouse_down))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up(MouseButton::Middle, cx.listener(Self::on_mouse_up))
            .on_scroll_wheel(cx.listener(Self::on_scroll))
            .font_family(ns.font());

        // Hand-drawn: paper grain under everything. Specks are placed per map
        // cell so they scroll with the map; far out, coarser cells keep the
        // density on screen about the same.
        if ns == crate::theme::NodeStyle::Sketch {
            let level = (0.7 / z).log2().ceil().max(0.0);
            let cell = 36.0 * 2f32.powf(level);
            let (mx0, my0) = (cam.0 - vw / 2.0 / z, cam.1 - vh / 2.0 / z);
            let (mx1, my1) = (cam.0 + vw / 2.0 / z, cam.1 + vh / 2.0 / z);
            let grain = shape::paper(mx0, my0, mx1, my1, cell, 1.6 / z);
            let grain = vec![(Shape { segs: grain.segs.iter().map(to_screen_seg).collect(), ..grain }, 1.0)];
            layer = layer.child(canvas(|_, _, _| {}, move |bounds, _, window, _| paint_shapes(window, bounds, &grain, z)).absolute().left_0().top_0().size_full());
        }

        // Frames (board columns and cards, matrix cells) sit behind everything.
        let mut card_shapes: Vec<(Shape, f32)> = vec![];
        for f in &disp.frames {
            if f.kind == FrameKind::Card {
                if let Some(sh) = shape::card_shapes(f.x, f.y, f.w, f.h, (f.x.to_bits() as u64) << 32 | f.y.to_bits() as u64) {
                    card_shapes.extend(sh.into_iter().map(|s| (Shape { segs: s.segs.iter().map(to_screen_seg).collect(), ..s }, 1.0)));
                    continue;
                }
            }
            let (sx, sy) = to_screen(f.x, f.y);
            let mut d = div().absolute().left(px(sx)).top(px(sy)).w(px(f.w * z)).h(px(f.h * z));
            d = match f.kind {
                FrameKind::Column => d.bg(c(th().column_bg)).rounded(px(6. * z)),
                FrameKind::Card => d.bg(c(th().surface)).border_1().border_color(c(th().box_line)).rounded(px(4. * z)),
                FrameKind::Rule => d.h(px(1.)).bg(c(th().line)),
            };
            layer = layer.child(d);
        }
        if !card_shapes.is_empty() {
            layer = layer.child(canvas(|_, _, _| {}, move |bounds, _, window, _| paint_shapes(window, bounds, &card_shapes, z)).absolute().left_0().top_0().size_full());
        }

        layer = layer.child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let ox: f32 = bounds.origin.x.into();
                    let oy: f32 = bounds.origin.y.into();
                    let pt = |(x, y): (f32, f32)| point(px(ox + x), px(oy + y));
                    for e in &edges {
                        if let Some(rough) = &e.rough {
                            for (i, segs) in rough.iter().enumerate() {
                                let w = if i == 0 { e.w * 0.8 } else { e.w * 0.5 };
                                let mut b = PathBuilder::stroke(px(w.max(0.8)));
                                if matches!(e.shape, EdgeShape::Link | EdgeShape::Dashed) {
                                    b = b.dash_array(&[px(6. * z.max(0.5)), px(4. * z.max(0.5))]);
                                }
                                add_segs(&mut b, segs, ox, oy);
                                if let Ok(path) = b.build() {
                                    window.paint_path(path, { let mut h = c(e.color); h.a = e.a; h });
                                }
                            }
                            if e.shape == EdgeShape::Link {
                                let tri = export::arrow_head(e.pts[2], e.pts[3]);
                                let mut f = PathBuilder::fill();
                                f.move_to(pt(tri[0]));
                                f.line_to(pt(tri[1]));
                                f.line_to(pt(tri[2]));
                                f.close();
                                if let Ok(path) = f.build() {
                                    window.paint_path(path, { let mut h = c(e.color); h.a = e.a; h });
                                }
                            }
                            continue;
                        }
                        let mut b = PathBuilder::stroke(px(e.w));
                        if matches!(e.shape, EdgeShape::Link | EdgeShape::Dashed) {
                            b = b.dash_array(&[px(6. * z.max(0.5)), px(4. * z.max(0.5))]);
                        }
                        match e.shape {
                            EdgeShape::HCurve => {
                                let ((x1, y1), (x2, y2)) = (e.pts[0], e.pts[1]);
                                let mid = (x1 + x2) / 2.0;
                                b.move_to(pt((x1, y1)));
                                b.cubic_bezier_to(pt((x2, y2)), pt((mid, y1)), pt((mid, y2)));
                            }
                            EdgeShape::Poly | EdgeShape::Stroke | EdgeShape::Dashed => {
                                for (i, p) in e.pts.iter().enumerate() {
                                    if i == 0 {
                                        b.move_to(pt(*p));
                                    } else {
                                        b.line_to(pt(*p));
                                    }
                                }
                            }
                            EdgeShape::Link => {
                                let (a, c1, c2, t) = (e.pts[0], e.pts[1], e.pts[2], e.pts[3]);
                                b.move_to(pt(a));
                                b.cubic_bezier_to(pt(t), pt(c1), pt(c2));
                                let tri = export::arrow_head(c2, t);
                                let mut f = PathBuilder::fill();
                                f.move_to(pt(tri[0]));
                                f.line_to(pt(tri[1]));
                                f.line_to(pt(tri[2]));
                                f.close();
                                if let Ok(path) = f.build() {
                                    window.paint_path(path, { let mut h = c(e.color); h.a = e.a; h });
                                }
                            }
                        }
                        if let Ok(path) = b.build() {
                            window.paint_path(path, { let mut h = c(e.color); h.a = e.a; h });
                        }
                    }
                },
            )
            .absolute()
            .left_0()
            .top_0()
            .size_full(),
        );

        // Table: the selected cell, and the cell being edited.
        let table_cell = match (app.doc.layout == crate::doc::LayoutKind::TreeTable, app.col) {
            (true, col) if col > 0 => app.layout.rows.get(&app.selected).and_then(|(ry, rh)| app.layout.columns.get(col - 1).map(|cl| (cl.x, *ry, cl.w, *rh))),
            _ => None,
        };
        let field_editing = app.editing_field().map(|(f, ed)| (f.clone(), ed.clone()));
        for t in &disp.texts {
            if let (Some((cx0, cy0, cw, ch)), Some(_)) = (table_cell, &field_editing) {
                if t.x >= cx0 && t.x < cx0 + cw && t.y >= cy0 && t.y < cy0 + ch {
                    continue; // the editor draws this cell
                }
            }
            let (sx, sy) = to_screen(t.x, t.y);
            if sy > vh + 40.0 || sy + t.h * z < -40.0 {
                continue;
            }
            layer = layer.child(
                div()
                    .absolute()
                    .left(px(sx))
                    .top(px(sy))
                    .w(px(t.w * z + 1.0))
                    .text_size(px(t.level.font_size() * z))
                    .line_height(px(t.level.line_height() * z))
                    .font_weight(if t.strong { FontWeight::SEMIBOLD } else { level_weight(t.level) })
                    .text_color(c(if t.muted { th().muted } else { th().ink }))
                    .child(t.text.clone()),
            );
        }
        let mut cell_editor = None;
        if let Some((x, y, w, h)) = table_cell {
            let (sx, sy) = to_screen(x, y);
            let mut r = div().absolute().left(px(sx)).top(px(sy)).w(px(w * z)).h(px(h * z)).border(px(RING * z)).border_color(c(th().ink)).rounded(px(3. * z));
            if let Some((_, ed)) = &field_editing {
                r = r.border_color(c(th().branch[0])).bg(c(th().surface)).px(px(8. * z)).py(px((RING + 2.0) * z)).text_size(px(14. * z)).line_height(px(20. * z));
                text_rect = Some(Bounds::new(point(px(sx), px(sy)), gpui::size(px(w * z), px(h * z))));
                cell_editor = Some((r, ed.clone()));
            } else {
                layer = layer.child(r);
            }
        }

        // Node outlines for the drawn styles, under the node text.
        // Far out, a node whose label has faded is drawn as a dot in its branch color.
        let mut node_shapes: Vec<(Shape, f32)> = vec![];
        for p in &disp.nodes {
            let a = motion.alpha(p.id);
            let la = label_a(p);
            if la > 0.0 {
                for s in shape::node_shapes(p, shape::seed_of(&app.doc.get(p.id).uid), crate::layout::needs_mask(app.doc.layout, p.style)) {
                    node_shapes.push((Shape { segs: s.segs.iter().map(to_screen_seg).collect(), ..s }, a * la));
                }
            }
            if la < 1.0 {
                let r = 3.5 / z;
                let dot = shape::dot(p, r);
                node_shapes.push((Shape { segs: dot.segs.iter().map(to_screen_seg).collect(), ..dot }, a * (1.0 - la)));
            }
        }
        // Claude: its pending edits are tinted; nodes it wrote carry a small mark.
        for p in &disp.nodes {
            if app.ai_review.as_ref().map(|r| r.nodes.contains(&p.id)).unwrap_or(false) {
                let t = shape::review_tint(p);
                node_shapes.push((Shape { segs: t.segs.iter().map(to_screen_seg).collect(), ..t }, 0.2));
            }
            if app.doc.get(p.id).ai && label_a(p) > 0.5 {
                let m = shape::ai_mark(p, 3.0 / z);
                node_shapes.push((Shape { segs: m.segs.iter().map(to_screen_seg).collect(), ..m }, motion.alpha(p.id)));
            }
        }

        // The selection marker: a tint over the node and a ring around it.
        let show_sel = app.mode != Mode::Palette || matches!(app.palette.as_ref().map(|p| p.kind), Some(PaletteKind::FindNode | PaletteKind::FullText | PaletteKind::MoveTo | PaletteKind::LinkTo));
        if show_sel && app.editing_title().is_none() && !(app.doc.layout == crate::doc::LayoutKind::TreeTable && app.col > 0) {
            if let Some(p) = disp.get(app.selected) {
                for (s, a) in shape::selection(p, shape::seed_of(&app.doc.get(p.id).uid)) {
                    node_shapes.push((Shape { segs: s.segs.iter().map(to_screen_seg).collect(), ..s }, a));
                }
            }
        }
        if !node_shapes.is_empty() {
            layer = layer.child(canvas(|_, _, _| {}, move |bounds, _, window, _| paint_shapes(window, bounds, &node_shapes, z)).absolute().left_0().top_0().size_full());
        }

        let editing = app.editing_title();
        let searching = app.search.is_some();
        let drag = self.drag.filter(|d| d.active);
        let mut new_hit: Option<TextHit> = None;
        for p in &disp.nodes {
            let (sx, sy) = to_screen(p.x, p.y);
            let (sw, sh) = (p.w * z, p.h * z);
            if sx + sw < -40.0 || sx > vw + 40.0 || sy + sh < -40.0 || sy > vh + 40.0 {
                continue;
            }
            let fade = motion.alpha(p.id) * label_a(p);
            if fade <= 0.01 {
                continue;
            }
            let n = app.doc.get(p.id);
            let color = match (p.level, p.color) {
                _ if p.style == Style::Cartoon => c(th().ink),
                (Level::Branch, Some(col)) => c(branch(Some(col))),
                _ => c(th().ink),
            };
            let is_sel = p.id == app.selected;
            let is_edit = editing.map(|(id, _)| id == p.id).unwrap_or(false);
            let mut node = div()
                .absolute()
                .left(px(sx))
                .top(px(sy))
                .w(px(sw))
                .h(px(sh))
                .px(px(p.pad_x * z))
                .flex()
                .items_center()
                .gap(px(4.0 * z))
                .border(px(RING * z))
                .border_color(rgba(0x00000000))
                .rounded(px(4.0 * z))
                .text_size(px(p.level.font_size() * z))
                .line_height(px(p.level.line_height() * z))
                .font_weight(if p.strong { FontWeight::SEMIBOLD } else { level_weight(p.level) })
                .text_color(color);
            match p.style {
                Style::Boxed => node = node.bg(c(th().surface)).border(px(1.5 * z)).border_color(c(th().box_line)),
                Style::Marker => node = node.bg(c(th().ground)).rounded(px(sh / 2.0)).border_color(c(branch(p.color))),
                Style::Ellipse => node = node.rounded(px(sh / 2.0)),
                Style::Cartoon => node = node.rounded(px(10.0 * z)),
                Style::Dot => node = node.items_start().pt(px(p.pad_y * z)),
                Style::Plain | Style::Underline | Style::Sketch => {}
            }
            match p.align {
                Align::Right => node = node.flex_row_reverse().text_right(),
                Align::Center => node = node.justify_center().text_center(),
                Align::Left => {}
            }
            if searching && app.is_search_hit(p.id) && !is_edit {
                node = node.bg(c(th().hit_bg));
            }
            let palette_previews = matches!(app.palette.as_ref().map(|p| p.kind), Some(PaletteKind::FindNode | PaletteKind::FullText | PaletteKind::MoveTo | PaletteKind::LinkTo));
            if is_edit {
                node = node.border(px(RING * z)).border_color(c(th().branch[0])).bg(c(th().surface)).text_color(c(th().ink));
                text_rect = Some(Bounds::new(point(px(sx), px(sy)), gpui::size(px(sw), px(sh))));
            } else if is_sel && table_cell.is_none() && (app.mode != Mode::Palette || palette_previews) {
                // The ring and tint are drawn under the node (shape::selection).
                if crate::theme::focus_mode() {
                    // A soft glow in the accent color around the selection.
                    let mut glow = c(th().accent());
                    glow.a = 0.55;
                    node = node.shadow(vec![gpui::BoxShadow { color: glow, offset: point(px(0.), px(0.)), blur_radius: px(16.0 * z.max(0.5)), spread_radius: px(1.0) }]);
                }
            }
            if fade < 1.0 {
                node = node.opacity(fade);
            }
            if let Some(d) = drag {
                if d.kind == DragKind::Node(p.id) {
                    node = node.opacity(0.45);
                }
                if let Some((t, pos)) = d.target {
                    if t == p.id {
                        node = node.border(px(RING * z)).border_color(c(th().branch[0]));
                        if pos == DropPos::Child {
                            node = node.bg({ let mut h = c(th().accent()); h.a = 0.14; h });
                        }
                    }
                }
            }
            let editing_this = editing.filter(|(id, _)| *id == p.id).map(|(_, ed)| ed.clone());
            let text_el = if let Some(ed) = &editing_this {
                div().w(px(p.text_w * z + 8.0 * z)).child(edit_text(ed, th().branch[0], th().branch[0]))
            } else {
                div().w(px(p.text_w * z + 1.0)).child(n.text.clone())
            };
            let text_el = match &editing_this {
                Some(ed) => {
                    let (hit, el) = caret_wrap(text_el, ed, ns.font(), p.level.font_size() * z, if p.strong { FontWeight::SEMIBOLD } else { level_weight(p.level) }, p.level.line_height() * z, p.align, cx);
                    new_hit = Some(hit);
                    el
                }
                None => text_el,
            };
            let mut inner = div().flex().items_center().gap(px(4.0 * z)).child(text_el);
            if editing_this.is_none() {
                // Hand-drawn labels sit a little unevenly, like handwriting.
                let (dx, dy) = shape::label_nudge(shape::seed_of(&n.uid));
                if dx != 0.0 || dy != 0.0 {
                    inner = inner.relative().left(px(dx * z)).top(px(dy * z));
                }
            }
            if p.badge_before {
                inner = inner.flex_row_reverse();
            }
            if !n.note.is_empty() {
                inner = inner.child(div().flex_none().w(px((NOTE_W - 4.0) * z)).font_family(MONO).text_size(px(12.0 * z)).text_color(c(th().muted)).font_weight(FontWeight::NORMAL).child("¶"));
            }
            if !n.refs.is_empty() {
                inner = inner.child(div().flex_none().w(px((NOTE_W - 4.0) * z)).font_family(MONO).text_size(px(12.0 * z)).text_color(c(th().muted)).font_weight(FontWeight::NORMAL).child("↗"));
            }
            if n.folded && !n.children.is_empty() {
                inner = inner.child(
                    div()
                        .flex_none()
                        .w(px((BADGE_W - 6.0) * z))
                        .h(px(16.0 * z))
                        .rounded(px(8.0 * z))
                        .border(px(1.5 * z))
                        .border_color(c(th().neutral()))
                        .flex()
                        .justify_center()
                        .items_center()
                        .text_size(px(11.0 * z))
                        .line_height(px(14.0 * z))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c(th().muted))
                        .child(format!("{}", n.children.len())),
                );
            }
            node = node.child(inner);
            layer = layer.child(node);
            // Insertion marker for before/after drops.
            if let Some(d) = drag {
                if let Some((t, pos)) = d.target {
                    if t == p.id && pos != DropPos::Child {
                        let parent_down = app.doc.get(p.id).parent.and_then(|q| app.layout.get(q)).map(|q| q.flow == Flow::Down && q.side != Side::Root).unwrap_or(false);
                        let bar = if parent_down {
                            let x = if pos == DropPos::Before { sx - 5.0 } else { sx + sw + 2.0 };
                            div().absolute().left(px(x)).top(px(sy)).w(px(3.)).h(px(sh))
                        } else {
                            let y = if pos == DropPos::Before { sy - 5.0 } else { sy + sh + 2.0 };
                            div().absolute().left(px(sx)).top(px(y)).w(px(sw)).h(px(3.))
                        };
                        layer = layer.child(bar.bg(c(th().branch[0])).rounded(px(2.)));
                    }
                }
            }
        }
        if let Some((r, ed)) = cell_editor {
            let (hit, el) = caret_wrap(div().w_full().child(edit_text(&ed, th().branch[0], th().branch[0])), &ed, SANS, 14. * z, FontWeight::NORMAL, 20. * z, Align::Left, cx);
            new_hit = Some(hit);
            layer = layer.child(r.child(el));
        }
        if let Some(h) = new_hit {
            self.text_hit = Some(h);
        }
        if let Some(r) = text_rect {
            self.text_rect = r;
        }
        layer
    }

    fn render_outline(&mut self, vw: f32, vh: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let app = &self.app;
        let rows = app.doc.visible();
        let row_h = 30.0;
        if app.follow || true {
            let idx = rows.iter().position(|n| *n == app.selected).unwrap_or(0) as f32;
            let usable = vh - 220.0;
            let top = idx * row_h - self.outline_scroll;
            if top < 40.0 && app.follow {
                self.outline_scroll = (idx * row_h - 40.0).max(0.0);
            } else if top > usable && app.follow {
                self.outline_scroll = idx * row_h - usable;
            }
        }
        self.app.follow = false;
        let app = &self.app;
        let editing = app.editing_title();
        let width = (vw - 160.0).min(860.0);
        let left = (vw - width) / 2.0;
        let mut list = div().absolute().top(px(32.0 - self.outline_scroll)).left(px(left)).w(px(width)).flex().flex_col();
        let mut text_rect = None;
        let mut new_hit: Option<TextHit> = None;
        for (i, id) in rows.into_iter().enumerate() {
            let n = app.doc.get(id);
            let depth = app.doc.depth(id);
            let level = Level::of_depth(depth);
            let color = match (level, crate::layout::color_of(&app.doc, id)) {
                (Level::Branch, Some(col)) => c(th().branch[col as usize % 6]),
                _ => c(th().ink),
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
                .text_color(color)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                        this.app.click(Some(id), ev.click_count, false);
                        this.after_change(window, cx);
                    }),
                );
            if is_edit {
                row = row.border_color(c(th().branch[0])).bg(c(th().surface)).text_color(c(th().ink));
                text_rect = Some(Bounds::new(point(px(left), px(32.0 - self.outline_scroll + i as f32 * row_h)), gpui::size(px(width), px(row_h))));
            } else if is_sel {
                row = row.border_color(c(th().ink));
            }
            if app.is_search_hit(id) && !is_edit {
                row = row.bg(c(th().hit_bg));
            }
            let text: gpui::AnyElement = if is_edit {
                let (_, ed) = editing.unwrap();
                let size = if depth == 0 { 17.0 } else { 14.0 };
                let (hit, el) = caret_wrap(div().flex_1().min_w_0().child(edit_text(ed, th().branch[0], th().branch[0])), ed, SANS, size, level_weight(level), size * 1.4, Align::Left, cx);
                new_hit = Some(hit);
                el.into_any_element()
            } else {
                div().flex_1().min_w_0().truncate().child(n.text.clone()).into_any_element()
            };
            let chev = div().w(px(14.)).text_size(px(11.)).text_color(c(th().muted)).child(chevron).on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                    this.app.click(Some(id), 1, true);
                    cx.stop_propagation();
                    this.after_change(window, cx);
                }),
            );
            row = row.child(chev).child(text);
            if n.folded && !n.children.is_empty() {
                row = row.child(div().font_family(MONO).text_size(px(11.)).text_color(c(th().muted)).child(format!("{}", n.children.len())));
            }
            if !n.note.is_empty() {
                row = row.child(div().font_family(MONO).text_size(px(12.)).text_color(c(th().muted)).child("¶"));
            }
            if !n.refs.is_empty() {
                row = row.child(div().font_family(MONO).text_size(px(12.)).text_color(c(th().muted)).child("↗"));
            }
            list = list.child(row);
        }
        if let Some(r) = text_rect {
            self.text_rect = r;
        }
        if let Some(h) = new_hit {
            self.text_hit = Some(h);
        }
        div().absolute().left_0().top_0().w(px(vw)).h(px(vh)).overflow_hidden().on_scroll_wheel(cx.listener(Self::on_scroll)).child(list)
    }

    /// Conflict or error bar above the status line.
    fn render_bar(&self, bottom: &mut f32, cx: &mut Context<Self>) -> Option<gpui::Div> {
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
                .bg(c(th().err_bg))
                .border_t_1()
                .border_color(c(th().err_line))
                .text_size(px(13.))
                .text_color(c(th().err_text))
                .occlude()
        };
        let key = |k: &'static str, label: &str| {
            div()
                .ml(px(22.))
                .flex()
                .gap(px(6.))
                .cursor_pointer()
                .child(div().font_family(MONO).font_weight(FontWeight::SEMIBOLD).child(k))
                .child(label.to_string())
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                        this.app.key(&key_token(k));
                        this.after_change(window, cx);
                    }),
                )
        };
        let el = if app.conflict {
            let mut d = base(*bottom)
                .child(div().font_weight(FontWeight::SEMIBOLD).child(format!("{} changed on disk since your last save.", app.title())))
                .child(key("r", "reload from disk"))
                .child(key("K", "keep mine and overwrite"));
            if app.mode == Mode::Insert {
                d = d.child(div().ml_auto().child("Finish editing first: Esc"));
            }
            d
        } else if app.ai_review.is_some() {
            let n = app.ai_review.as_ref().map(|r| r.nodes.len()).unwrap_or(0);
            base(*bottom)
                .bg(c(th().surface))
                .border_color(c(th().accent()))
                .text_color(c(th().ink))
                .child(div().font_weight(FontWeight::SEMIBOLD).text_color(c(th().accent())).child("Claude"))
                .child(div().ml(px(10.)).child(if n == 0 { "removed nodes".to_string() } else { format!("{n} node{} added or changed, highlighted", if n == 1 { "" } else { "s" }) }))
                .child(key("Enter", "keep"))
                .child(key("Esc", "undo"))
        } else if let Some(msg) = &app.banner {
            base(*bottom).child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(msg.clone())).child(key("Esc", "dismiss"))
        } else {
            return None;
        };
        *bottom += BAR_H;
        Some(el)
    }

    fn sheet_base(&self, bottom: f32) -> gpui::Div {
        div().absolute().left_0().right_0().bottom(px(bottom)).bg(c(th().sheet)).px(px(28.)).py(px(16.)).text_size(px(13.)).text_color(c(th().sheet_text)).occlude()
    }

    fn render_sheet(&mut self, vw: f32, vh: f32, bottom: f32, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        if self.app.help {
            return Some(
                self.render_help(bottom)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _: &MouseDownEvent, window, cx| {
                            this.app.help = false;
                            this.after_change(window, cx);
                        }),
                    )
                    .into_any_element(),
            );
        }
        if let Some(menu) = self.app.resolver.leader() {
            let mut grid = div().flex().gap(px(24.));
            for g in menu.groups {
                let mut col = div().flex_1().flex().flex_col().gap(px(6.)).child(
                    div().text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).text_color(c(th().sheet_muted)).mb(px(2.)).child(g.name.to_uppercase()),
                );
                for it in g.items {
                    let k = it.key;
                    let clickable = !matches!(it.target, Target::Info) || k == "Esc";
                    let mut row = div().flex().items_center().gap(px(10.)).child(kc(it.key)).child(it.label.to_string());
                    if clickable {
                        row = row.cursor_pointer().on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                                this.app.key(&key_token(k));
                                this.after_change(window, cx);
                            }),
                        );
                    }
                    col = col.child(row);
                }
                grid = grid.child(col);
            }
            for _ in menu.groups.len()..5 {
                grid = grid.child(div().flex_1());
            }
            let mut sheet = self.sheet_base(bottom);
            if !menu.id.is_empty() {
                sheet = sheet.child(
                    div().flex().items_center().gap(px(10.)).mb(px(12.)).child(kc("Space")).child(kc(menu.id)).child(div().text_color(c(th().sheet_muted)).child(menu.title.to_string())),
                );
            }
            return Some(sheet.child(grid).into_any_element());
        }
        if self.app.palette.is_some() {
            return Some(self.render_palette(vw, vh, bottom, cx).into_any_element());
        }
        None
    }

    fn render_palette(&mut self, vw: f32, vh: f32, bottom: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let app = &self.app;
        let pal = app.palette.as_ref().unwrap();
        let width = (vw - 80.0).min(760.0);
        let left = (vw - width) / 2.0;
        let prefix = match pal.kind {
            PaletteKind::Command => ":",
            PaletteKind::FindNode => "/",
            PaletteKind::FullText => "Search",
            PaletteKind::MoveTo => "Move under",
            PaletteKind::LinkTo => "Link to",
            PaletteKind::OpenRecent => "Open recent",
            PaletteKind::Open => "Open",
            PaletteKind::SaveAs => "Save as",
            PaletteKind::NewMap => "New map",
            PaletteKind::Fields => "Field",
            PaletteKind::Examples => "Example",
            PaletteKind::Themes => "Theme",
            PaletteKind::AskClaude => "Ask Claude",
            PaletteKind::Follow => "Follow",
            PaletteKind::LinkedFrom => "Linked from",
        };
        let node_rows = pal.rows.iter().filter(|r| matches!(r, Row::Node(_) | Row::Ext(..))).count();
        let count = match pal.kind {
            PaletteKind::FindNode | PaletteKind::FullText | PaletteKind::MoveTo | PaletteKind::LinkTo if !pal.input.text.trim().is_empty() => {
                format!("{node_rows} match{}", if node_rows == 1 { "" } else { "es" })
            }
            _ => String::new(),
        };
        let max_rows = (((vh - 220.0) / 34.0) as usize).clamp(3, 9);
        let shown = pal.rows.len().min(max_rows);
        // Approximate input position for the input method's candidate window.
        let sheet_h = 46.0 + shown as f32 * 34.0 + 40.0;
        self.text_rect = Bounds::new(point(px(left + 16.0), px(vh - bottom - sheet_h)), gpui::size(px(width - 32.0), px(44.)));

        let input = self.app.palette.as_ref().unwrap().input.clone();
        let (hit, input_el) = caret_wrap(div().flex_1().min_w_0().child(edit_text(&input, th().sheet_mark, th().sheet_text)), &input, MONO, 14., FontWeight::NORMAL, 20., Align::Left, cx);
        self.text_hit = Some(hit);
        let app = &self.app;
        let pal = app.palette.as_ref().unwrap();
        let mut sheet = div()
            .absolute()
            .bottom(px(bottom))
            .left(px(left))
            .w(px(width))
            .bg(c(th().sheet))
            .rounded_t(px(6.))
            .overflow_hidden()
            .text_size(px(13.))
            .text_color(c(th().sheet_text))
            .occlude()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(16.))
                    .py(px(12.))
                    .border_b_1()
                    .border_color(c(th().sheet_line))
                    .font_family(MONO)
                    .text_size(px(14.))
                    .text_color(c(th().sheet_text))
                    .child(div().text_color(c(th().sheet_muted)).child(prefix))
                    .child(input_el)
                    .child(div().text_size(px(12.)).text_color(c(th().sheet_muted)).child(count)),
            );
        // Tab completion: the candidates on one line, the current one marked (vim's wildmenu).
        if let Some(w) = pal.wild.as_ref().filter(|w| w.items.len() > 1) {
            // Show a window of candidates around the current one that fits the width.
            let budget = ((width - 40.0) / 8.0) as usize;
            let label = |s: &String| -> String {
                // Paths show their last part; commands their argument.
                let t = s.trim_end_matches('/');
                let last = match pal.kind {
                    PaletteKind::Command => s.rsplit(' ').next().unwrap_or(s),
                    _ => t.rsplit('/').next().unwrap_or(t),
                };
                if s.ends_with('/') { format!("{last}/") } else { last.to_string() }
            };
            let cur = w.pos.unwrap_or(0);
            let (mut a, mut b) = (cur, cur + 1);
            let mut used = label(&w.items[cur]).chars().count() + 2;
            loop {
                let mut grew = false;
                if b < w.items.len() && used + label(&w.items[b]).chars().count() + 2 <= budget {
                    used += label(&w.items[b]).chars().count() + 2;
                    b += 1;
                    grew = true;
                }
                if a > 0 && used + label(&w.items[a - 1]).chars().count() + 2 <= budget {
                    a -= 1;
                    used += label(&w.items[a]).chars().count() + 2;
                    grew = true;
                }
                if !grew {
                    break;
                }
            }
            let mut strip = div().flex().gap(px(14.)).px(px(16.)).py(px(7.)).border_b_1().border_color(c(th().sheet_line)).font_family(MONO).text_size(px(12.)).overflow_hidden();
            if a > 0 {
                strip = strip.child(div().text_color(c(th().sheet_muted)).child("<"));
            }
            for (i, item) in w.items.iter().enumerate().take(b).skip(a) {
                let on = w.pos == Some(i);
                let mut el = div().flex_none().child(label(item));
                el = if on { el.px(px(5.)).rounded(px(3.)).bg(c(th().sheet_mark)).text_color(c(th().sheet)) } else { el.text_color(c(th().sheet_muted)) };
                strip = strip.child(el);
            }
            if b < w.items.len() {
                strip = strip.child(div().text_color(c(th().sheet_muted)).child(">"));
            }
            strip = strip.child(div().ml_auto().flex_none().text_color(c(th().sheet_muted)).child(format!("{}/{}", w.pos.map(|p| p + 1).unwrap_or(0), w.items.len())));
            sheet = sheet.child(strip);
        }

        let start = if pal.sel >= max_rows { pal.sel + 1 - max_rows } else { 0 };
        let mut last_section = "";
        let mark = HighlightStyle { color: Some(c(th().sheet_text)), font_weight: Some(FontWeight::BOLD), ..Default::default() };
        let snip_mark = HighlightStyle { color: Some(c(th().sheet_mark)), font_weight: Some(FontWeight::SEMIBOLD), ..Default::default() };
        let mut body = div().flex().flex_col().pb(px(8.));
        if pal.rows.is_empty() && !pal.input.text.trim().is_empty() {
            let what = match pal.kind {
                PaletteKind::Command => "No command or node matches.",
                PaletteKind::FullText => "No title or note contains every word.",
                PaletteKind::OpenRecent | PaletteKind::Open => "No recent map matches.",
                PaletteKind::NewMap => "No template matches.",
                PaletteKind::Examples if app.examples.is_none() => "This build has no examples folder next to it.",
                _ => "No node matches.",
            };
            body = body.child(div().px(px(16.)).py(px(10.)).text_color(c(th().sheet_muted)).child(what));
        }
        for (i, row) in pal.rows.iter().enumerate().skip(start).take(max_rows) {
            let section = match (row, pal.kind) {
                (Row::Ex(..), _) => "Run",
                (Row::Command(..), _) => "Commands",
                (Row::Template(..), _) => "Templates",
                (Row::Node(_), PaletteKind::FullText) => "Titles and notes",
                (Row::Node(_), PaletteKind::MoveTo) => "New parent",
                (Row::Node(_), PaletteKind::LinkTo) => "In this map",
                (Row::Node(_), PaletteKind::Follow) => "In this map",
                (Row::Ext(..), PaletteKind::Follow) => "Out of this map",
                (Row::Ext(t, _), _) => match t.kind {
                    crate::app::ExtKind::MapNode => "Other maps",
                    crate::app::ExtKind::File => "Files",
                    crate::app::ExtKind::Url => "Web",
                    crate::app::ExtKind::Backlink => "Linked from",
                },
                (Row::Node(_), _) => "Nodes",
                (Row::Path(..), _) => "Recent maps",
                (Row::Field(..), _) => "Fields of this node",
                (Row::Example(..), _) => "Examples (opened as a copy you can edit)",
                (Row::Theme(i, _), _) if *i == crate::theme::AUTO => "Follow the system",
                (Row::Theme(i, _), _) => match crate::theme::THEMES[*i].kind {
                    crate::theme::Kind::Light => "Light",
                    crate::theme::Kind::Dark => "Dark",
                    crate::theme::Kind::Care => "Eye comfort and accessibility",
                },
            };
            if section != last_section {
                body = body.child(div().px(px(16.)).pt(px(8.)).pb(px(2.)).text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).text_color(c(th().sheet_muted)).child(section.to_uppercase()));
                last_section = section;
            }
            let selected = i == pal.sel;
            let mut r = div().flex().items_center().gap(px(12.)).px(px(16.)).py(px(6.)).min_h(px(32.)).cursor_pointer().on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                    this.app.palette_pick(i);
                    this.after_change(window, cx);
                }),
            );
            if selected {
                r = r.bg(c(th().sheet_row)).text_color(c(th().sheet_text)).border_l(px(3.)).border_color(c(th().sheet_text)).pl(px(13.));
            }
            r = match row {
                Row::Ex(_, label) => r.child(div().font_family(MONO).child(label.clone())).child(div().ml_auto().font_family(MONO).text_size(px(12.)).text_color(c(th().sheet_muted)).child("Enter")),
                Row::Command(ci, marks) => {
                    let cmd = &keys::COMMANDS[*ci];
                    r.child(div().flex_none().child(styled(cmd.name, marks, mark)))
                        .child(div().flex_1().min_w_0().truncate().text_color(c(th().sheet_muted)).child(cmd.detail))
                        .child(div().flex_none().font_family(MONO).text_size(px(12.)).text_color(c(th().sheet_muted)).child(cmd.keys))
                }
                Row::Field(name, marks, value) => r
                    .child(div().flex_none().w(px(160.)).child(styled(name, marks, mark)))
                    .child(div().flex_1().min_w_0().truncate().text_color(c(th().sheet_muted)).child(if value.is_empty() { "empty".to_string() } else { value.clone() })),
                Row::Theme(i, marks) => {
                    let (name, swatch_src, note): (String, Option<&crate::theme::Theme>, &str) = if *i == crate::theme::AUTO {
                        ("Auto (follow system)".into(), None, "mind Light by day, mind Dark when macOS is dark")
                    } else {
                        let t = &crate::theme::THEMES[*i];
                        let note = match t.slug {
                            "paper" => "Warm sepia, lower blue light, for long reading",
                            "night-shift" => "Dark with very little blue, for evenings",
                            "high-contrast" | "high-contrast-dark" => "Maximum contrast, for low vision",
                            _ => "",
                        };
                        (t.name.into(), Some(t), note)
                    };
                    let mut sw = div().flex().flex_none().gap(px(3.));
                    if let Some(t) = swatch_src {
                        for col in [t.ground, t.ink, t.branch[0], t.branch[1], t.branch[2], t.branch[3]] {
                            sw = sw.child(div().w(px(14.)).h(px(14.)).rounded(px(3.)).bg(c(col)).border_1().border_color(c(th().sheet_line)));
                        }
                    }
                    r.child(sw).child(div().flex_none().w(px(190.)).child(styled(&name, marks, mark))).child(div().flex_1().min_w_0().truncate().text_color(c(th().sheet_muted)).child(note))
                }
                Row::Example(p, marks, title, kind) => {
                    let file = p.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
                    r.child(div().flex_none().max_w(px(300.)).truncate().child(styled(title, marks, mark)))
                        .child(div().flex_1().min_w_0().truncate().text_color(c(th().sheet_muted)).child(format!("{kind} · {file}")))
                }
                Row::Template(ti, marks) => {
                    let t = &TEMPLATES[*ti];
                    r.child(div().flex_none().w(px(140.)).child(styled(t.name, marks, mark))).child(div().flex_1().min_w_0().truncate().text_color(c(th().sheet_muted)).child(t.detail))
                }
                Row::Node(h) => self.palette_node_row(r, h, pal.kind, mark, snip_mark),
                Row::Ext(t, marks) => {
                    let linked = pal.kind == PaletteKind::LinkTo && app.doc.contains(p_origin(app)) && app.doc.get(p_origin(app)).refs.iter().any(|x| x.to == t.to);
                    let icon = match t.kind {
                        crate::app::ExtKind::MapNode => "◇",
                        crate::app::ExtKind::File => "▤",
                        crate::app::ExtKind::Url => "↗",
                        crate::app::ExtKind::Backlink => "↙",
                    };
                    let meta = if linked { format!("linked · Enter removes · {}", t.place) } else { t.place.clone() };
                    r.child(div().flex_none().w(px(14.)).text_color(c(th().sheet_muted)).child(icon))
                        .child(div().flex_none().max_w(px(380.)).truncate().child(styled(&t.label, marks, mark)))
                        .child(div().flex_1().min_w_0().truncate().text_color(c(th().sheet_muted)).child(meta))
                }
                Row::Path(p, marks) => {
                    let s = display_path(p);
                    let current = app.path.as_ref() == Some(p);
                    r.child(div().flex_1().min_w_0().truncate().child(styled(&s, marks, mark)))
                        .child(div().text_size(px(12.)).text_color(c(th().sheet_muted)).child(if current { "open now" } else { "" }))
                }
            };
            body = body.child(r);
        }
        sheet = sheet.child(body);
        sheet
    }

    fn palette_node_row(&self, r: gpui::Div, h: &NodeHit, kind: PaletteKind, mark: HighlightStyle, snip_mark: HighlightStyle) -> gpui::Div {
        let app = &self.app;
        let n = app.doc.get(h.id);
        let title = if n.text.is_empty() { "Untitled".to_string() } else { n.text.clone() };
        let path: Vec<String> = app.doc.path(h.id).iter().rev().skip(1).rev().map(|p| app.doc.get(*p).text.clone()).collect();
        let mut meta = path.join(" › ");
        if n.folded && !n.children.is_empty() {
            meta.push_str(&format!(" · folded, {} children", n.children.len()));
        }
        if kind == PaletteKind::LinkTo && app.is_linked(p_origin(app), h.id) {
            meta = format!("linked · Enter removes · {meta}");
        }
        let main = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(div().flex_none().max_w(px(380.)).truncate().child(styled(&title, &h.title_marks, mark)))
            .child(div().flex_1().min_w_0().truncate().text_color(c(th().sheet_muted)).child(meta));
        let mut col = div().flex_1().min_w_0().flex().flex_col().gap(px(2.)).child(main);
        if let Some((snip, ranges)) = &h.snippet {
            let marks: Vec<usize> = ranges.iter().flat_map(|(a, b)| *a..*b).collect();
            col = col.child(div().truncate().text_size(px(12.)).text_color(c(th().sheet_muted)).child(styled(snip, &marks, snip_mark)));
        }
        r.child(col)
    }

    fn render_help(&self, bottom: f32) -> gpui::Div {
        let entries: Vec<(String, &str)> = keys::NORMAL.iter().filter(|(_, d, _)| !d.is_empty()).map(|(k, d, _)| (key_label(k), *d)).collect();
        let per = entries.len().div_ceil(3);
        let mut cols = div().flex().gap(px(28.));
        let line = |k: String, d: &str| div().flex().gap(px(10.)).child(div().w(px(100.)).flex_none().font_family(MONO).text_size(px(12.)).text_color(c(th().sheet_text)).child(k)).child(d.to_string());
        for (ci, chunk) in entries.chunks(per).enumerate() {
            let mut col = div().flex_1().flex().flex_col().gap(px(3.)).child(
                div().text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).text_color(c(th().sheet_muted)).mb(px(4.)).child(if ci == 0 { "NORMAL MODE" } else { " " }),
            );
            for (k, d) in chunk {
                col = col.child(line(k.clone(), d));
            }
            cols = cols.child(col);
        }
        let insert = [("Enter", "Done, add sibling"), ("Tab", "Done, add child"), ("Esc", "Done"), ("Alt+Bksp", "Delete word"), ("Home End", "Line start / end")];
        let mouse = [("Click", "Select"), ("Double-click", "Rename"), ("Drag node", "Move it (edge: before/after)"), ("Drag space", "Pan"), ("Cmd+scroll", "Zoom")];
        let palette = [(":", "Commands and nodes"), ("/", "Find node by name"), ("Space /", "Search titles and notes"), ("Enter", "Run"), (":w :q :e", "Save, close, open")];
        let header = |t: &str, top: f32| div().text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).text_color(c(th().sheet_muted)).mt(px(top)).mb(px(4.)).child(t.to_string());
        let mut extra = div().flex_1().flex().flex_col().gap(px(3.)).child(header("INSERT MODE", 0.));
        for (k, d) in insert {
            extra = extra.child(line(k.into(), d));
        }
        extra = extra.child(header("MOUSE", 10.));
        for (k, d) in mouse {
            extra = extra.child(line(k.into(), d));
        }
        extra = extra.child(header("PALETTE", 10.));
        for (k, d) in palette {
            extra = extra.child(line(k.into(), d));
        }
        self.sheet_base(bottom).child(cols.child(extra))
    }

    fn render_note(&mut self, bottom: f32, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let app = &self.app;
        // Claude's answer takes the note's place until Esc.
        if let (Some(reply), None, None) = (&app.ai_reply, app.editing_note(), app.editing_field()) {
            let mut body = div().flex().flex_col().gap(px(2.)).text_color(c(th().ink));
            for l in crate::md::lines(reply, None) {
                body = body.child(md_line(&l, None, None, 13.0).0);
            }
            return Some(
                div()
                    .absolute()
                    .left(px(20.))
                    .bottom(px(bottom + 16.))
                    .w(px(460.))
                    .max_h(px(320.))
                    .overflow_hidden()
                    .bg(c(th().surface))
                    .border_2()
                    .border_color(c(th().accent()))
                    .rounded(px(6.))
                    .px(px(14.))
                    .py(px(10.))
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .text_size(px(13.))
                    .line_height(px(19.))
                    .occlude()
                    .child(
                        div()
                            .flex()
                            .text_size(px(11.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c(th().accent()))
                            .child("CLAUDE")
                            .child(div().ml_auto().text_color(c(th().muted)).font_weight(FontWeight::NORMAL).child("Esc closes")),
                    )
                    .child(body),
            );
        }
        let in_table = app.doc.layout == crate::doc::LayoutKind::TreeTable && !app.outline;
        let field = app.editing_field().filter(|_| !in_table).map(|(f, ed)| (f.name.clone(), ed.clone()));
        // A document shows notes inline; only the editor needs the panel.
        let inline_notes = app.doc.layout == crate::doc::LayoutKind::Document && !app.outline;
        let editing = app.editing_note().map(|(id, ed)| (id, ed.clone()));
        let id = editing.as_ref().map(|(id, _)| *id).unwrap_or(app.selected);
        let n = app.doc.get(id);
        let map = app.path.clone();
        let refs: Vec<crate::app::ExtTarget> = if editing.is_none() && field.is_none() { n.refs.iter().map(|r| crate::app::ExtTarget::from_ref(r, map.as_deref())).collect() } else { vec![] };
        let backs = if editing.is_none() && field.is_none() { app.backlinks_of(id) } else { vec![] };
        let has_note = !n.note.is_empty() && !inline_notes;
        if field.is_none() && editing.is_none() && ((!has_note && refs.is_empty() && backs.is_empty()) || app.mode == Mode::Insert) {
            return None;
        }
        let label = match &field {
            Some((name, _)) => format!("FIELD · {}", name.to_uppercase()),
            None if editing.is_none() && !has_note => "LINKS".to_string(),
            None => "NOTE".to_string(),
        };
        let is_field = field.is_some();
        let editing = field.map(|(_, ed)| (id, ed)).or(editing);
        let vh = self.viewport.1;
        let body_max = crate::app::note_body_max(vh);
        let width = if is_field { 400.0 } else { 520.0 };
        let mut panel = div()
            .absolute()
            .left(px(20.))
            .bottom(px(bottom + 16.))
            .w(px(width))
            .bg(c(th().surface))
            .border_1()
            .border_color(c(th().line))
            .rounded(px(4.))
            .px(px(12.))
            .py(px(10.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .text_size(px(13.))
            .line_height(px(19.))
            .occlude()
            // Scrolling a long note must not pan the map behind it.
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .child(div().text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).text_color(c(th().muted)).child(label));
        if is_field {
            // Field values stay a plain one-line editor.
            let (_, ed) = editing?;
            panel = panel.border_2().border_color(c(th().branch[0]));
            let (hit, el) = caret_wrap(div().w_full().child(edit_text(&ed, th().branch[0], th().branch[0])), &ed, SANS, 13., FontWeight::NORMAL, 19., Align::Left, cx);
            self.text_hit = Some(hit);
            self.text_rect = Bounds::new(point(px(20.), px(vh - bottom - 16.0 - 60.0)), gpui::size(px(width), px(44.)));
            return Some(panel.child(el));
        }
        // The note as live-preview Markdown: the caret's line shows its source.
        let (text, cursor) = match &editing {
            Some((_, ed)) => (ed.text.clone(), Some(ed.cursor)),
            None => (n.note.clone(), None),
        };
        if editing.is_some() {
            panel = panel.border_2().border_color(c(th().branch[0]));
            self.text_rect = Bounds::new(point(px(20.), px(vh - bottom - 16.0 - 120.0)), gpui::size(px(width), px(120.)));
        }
        let sel = editing.as_ref().and_then(|(_, ed)| ed.selection());
        if editing.is_some() || has_note {
            let body = self.note_body(&text, cursor, sel, 13.0, cx).max_h(px(body_max));
            panel = panel.child(body);
        }
        // Links out of the map and backlinks, under the note; a click follows one.
        if !refs.is_empty() || !backs.is_empty() {
            let mut list = self.link_list(&refs, &backs, cx);
            if has_note {
                list = list.mt(px(6.)).pt(px(6.)).border_t_1().border_color(c(th().line));
            }
            let mut hint = vec![];
            if !refs.is_empty() {
                hint.push(if refs.len() == 1 { "g f follows" } else { "g f picks a link" });
            }
            if !backs.is_empty() {
                hint.push(if backs.len() == 1 { "g b goes to the backlink" } else { "g b picks a backlink" });
            }
            hint.push("Ctrl-O comes back");
            panel = panel.child(list).child(div().text_size(px(11.)).text_color(c(th().muted)).child(hint.join(" · ")));
        }
        Some(panel)
    }

    /// Links out of the node, then "Linked from"; clicking a row follows it.
    fn link_list(&self, refs: &[crate::app::ExtTarget], backs: &[crate::app::ExtTarget], cx: &mut Context<Self>) -> gpui::Div {
        let mut list = div().flex().flex_col().gap(px(2.));
        let row = |i: usize, t: &crate::app::ExtTarget, icon: &'static str, cx: &mut Context<Self>| {
            let place = match t.kind {
                crate::app::ExtKind::Url => "web".to_string(),
                _ => t.place.clone(),
            };
            let r = crate::doc::Ref { to: t.to.clone(), label: t.label.clone() };
            div()
                .id(("link", i))
                .flex()
                .gap(px(8.))
                .cursor_pointer()
                .child(div().flex_none().font_family(MONO).text_color(c(th().muted)).child(icon))
                .child(div().flex_none().max_w(px(300.)).truncate().text_color(c(th().accent())).child(t.label.clone()))
                .child(div().flex_1().min_w_0().truncate().text_size(px(11.)).text_color(c(th().muted)).child(place))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                        this.app.follow_ref_pub(&r);
                        cx.stop_propagation();
                        this.after_change(window, cx);
                    }),
                )
        };
        for (i, t) in refs.iter().enumerate() {
            list = list.child(row(i, t, "↗", cx));
        }
        if !backs.is_empty() {
            list = list.child(div().pt(px(if refs.is_empty() { 0. } else { 4. })).text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).text_color(c(th().muted)).child(format!("LINKED FROM · {}", backs.len())));
            for (i, t) in backs.iter().enumerate() {
                list = list.child(row(1000 + i, t, "↙", cx));
            }
        }
        list
    }

    /// A note as live-preview Markdown, scrolling to follow the caret.
    /// `cursor` is set while editing (that line shows its source); a click
    /// places the caret, or starts editing at that spot.
    fn note_body(&mut self, text: &str, cursor: Option<usize>, sel: Option<Range<usize>>, base: f32, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        let lines = crate::md::lines(text, cursor);
        let active_ix = cursor.map(|c| crate::md::line_index(text, c));
        let mut body = div().id("note-body").w_full().flex().flex_col().overflow_y_scroll().track_scroll(&self.note_scroll);
        self.note_lines.clear();
        for (i, l) in lines.into_iter().enumerate() {
            let caret = match (active_ix, cursor) {
                (Some(a), Some(c)) if a == i => Some(l.to_display(c)),
                _ => None,
            };
            // The part of the selection on this line, in display bytes.
            let line_sel = sel.as_ref().filter(|r| r.start <= l.src.end && r.end >= l.src.start).map(|r| l.to_display(r.start.max(l.src.start))..l.to_display(r.end.min(l.src.end)));
            let (el, hit) = md_line(&l, caret, line_sel, base);
            if caret.is_some() {
                self.text_hit = Some(hit.clone());
            }
            self.note_lines.push(NoteLineHit { hit, line: l, caret });
            body = body.child(el);
        }
        if let Some(c) = cursor {
            let key = (c, text.len());
            if self.note_followed != Some(key) {
                self.note_followed = Some(key);
                if let Some(a) = active_ix {
                    self.note_scroll.scroll_to_item(a);
                }
            }
            body.cursor_text()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                        this.click_note(ev.position, ev.modifiers.shift, window);
                        this.note_drag = true;
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
                .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, cx| {
                    // Drag to select.
                    if this.note_drag && ev.pressed_button == Some(MouseButton::Left) {
                        this.click_note(ev.position, true, window);
                        cx.notify();
                    } else {
                        this.note_drag = false;
                    }
                }))
                .on_mouse_up(MouseButton::Left, cx.listener(|this, _: &MouseUpEvent, _, _| this.note_drag = false))
        } else {
            self.note_followed = None;
            body.cursor_pointer().on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    // Start editing with the caret where the click landed.
                    this.app.apply(keys::Action::EditNote);
                    this.click_note(ev.position, false, window);
                    this.after_change(window, cx);
                }),
            )
        }
    }

    /// The note open full-window (`e`): replaces the map; the bars stay.
    fn render_note_page(&mut self, vw: f32, vh: f32, bar: bool, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let (id, ed) = self.app.note_page_edit().map(|(id, ed)| (id, ed.clone()))?;
        let title = self.app.doc.get(id).text.clone();
        let mut path = self.app.breadcrumb();
        path.pop();
        let crumb = path.join(" › ");
        let col_w = (vw - 64.0).clamp(240.0, 760.0);
        let backs = self.app.backlinks_of(id);
        let map = self.app.path.clone();
        let refs: Vec<crate::app::ExtTarget> = self.app.doc.get(id).refs.iter().map(|r| crate::app::ExtTarget::from_ref(r, map.as_deref())).collect();
        let body = self.note_body(&ed.text, Some(ed.cursor), ed.selection(), 15.0, cx).flex_1().min_h_0().pb(px(16.));
        // Obsidian-style: links and backlinks under the note.
        let links = (!refs.is_empty() || !backs.is_empty()).then(|| {
            self.link_list(&refs, &backs, cx).flex_none().max_h(px(180.)).overflow_hidden().pt(px(10.)).border_t_1().border_color(c(th().line)).text_size(px(13.)).line_height(px(20.))
        });
        let head = div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(2.))
            .pb(px(10.))
            .mb(px(12.))
            .border_b_1()
            .border_color(c(th().line))
            .child(div().text_size(px(11.)).text_color(c(th().muted)).truncate().child(crumb))
            .child(div().text_size(px(24.)).line_height(px(32.)).font_weight(FontWeight::SEMIBOLD).child(if title.trim().is_empty() { "Untitled".to_string() } else { title }))
            .child(
                div()
                    .pt(px(4.))
                    .flex()
                    .flex_wrap()
                    .gap_x(px(14.))
                    .text_size(px(11.))
                    .text_color(c(th().muted))
                    .children(
                        if cfg!(target_os = "macos") {
                            [("⌘B", "bold"), ("⌘I", "italic"), ("⌘E", "code"), ("⌘K", "link"), ("⌘1–6", "heading"), ("⌘M", "bullets"), ("⌘O", "numbers"), ("⌘T", "tasks"), ("⌘↩", "check"), ("⇥", "indent"), ("⌥↑↓", "move line"), ("⌘Z", "undo")]
                        } else {
                            [("Ctrl+B", "bold"), ("Ctrl+I", "italic"), ("Ctrl+E", "code"), ("Ctrl+K", "link"), ("Ctrl+1–6", "heading"), ("Ctrl+M", "bullets"), ("Ctrl+O", "numbers"), ("Ctrl+T", "tasks"), ("Ctrl+Enter", "check"), ("Tab", "indent"), ("Alt+↑↓", "move line"), ("Ctrl+Z", "undo")]
                        }
                        .into_iter()
                            .map(|(k, what)| div().flex().gap(px(4.)).child(div().font_family(MONO).text_color(c(th().ink)).child(k)).child(what)),
                    ),
            );
        self.text_rect = Bounds::new(point(px((vw - col_w) / 2.0), px(80.)), gpui::size(px(col_w), px(40.)));
        Some(
            div()
                .absolute()
                .left_0()
                .top_0()
                .w(px(vw))
                .h(px(vh))
                .bg(c(th().ground))
                .flex()
                .justify_center()
                .occlude()
                .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
                .child(div().w(px(col_w)).h_full().pt(px(28.)).pb(px(if bar { BAR_H + 16.0 } else { 16.0 })).flex().flex_col().child(head).child(body).children(links)),
        )
    }

    fn render_status(&self, vw: f32) -> impl IntoElement {
        let app = &self.app;
        let (mode, color) = match app.mode {
            Mode::Normal => ("NORMAL", th().ink),
            Mode::Insert => ("INSERT", th().branch[0]),
            Mode::Palette => match app.palette.as_ref().map(|p| p.kind) {
                Some(PaletteKind::FindNode) => ("FIND", th().branch[2]),
                Some(PaletteKind::FullText) => ("SEARCH", th().branch[2]),
                Some(PaletteKind::MoveTo) => ("MOVE", th().branch[1]),
                Some(PaletteKind::LinkTo) => ("LINK", th().branch[1]),
                Some(PaletteKind::Follow) => ("FOLLOW", th().branch[1]),
                Some(PaletteKind::LinkedFrom) => ("BACKLINKS", th().branch[1]),
                Some(PaletteKind::NewMap) => ("NEW", th().branch[3]),
                Some(PaletteKind::Fields) => ("FIELD", th().branch[2]),
                Some(PaletteKind::Examples) => ("OPEN", th().branch[3]),
                Some(PaletteKind::Themes) => ("THEME", th().branch[3]),
                _ => ("COMMAND", th().branch[3]),
            },
        };
        let pending = app.resolver.pending_display();
        let hint = if app.help {
            "Any key closes".to_string()
        } else {
            match app.mode {
                Mode::Insert if app.editing_field().is_some() => "Enter down · Tab next column · Esc done".into(),
                Mode::Insert if app.note_page_edit().is_some() => "Enter new line · Esc back to the map".into(),
                Mode::Insert if app.editing_note().is_some() => "Enter new line · Esc done".into(),
                Mode::Insert => "Enter sibling · Tab child · Esc normal".into(),
                Mode::Palette => match app.palette.as_ref().map(|p| p.kind) {
                    Some(PaletteKind::FullText) if app.palette.as_ref().map(|p| p.input.text.is_empty()).unwrap_or(false) => "Type to search titles and notes · Esc close".into(),
                    Some(PaletteKind::Command) => "↑↓ choose · Tab complete · Enter run · Esc close".into(),
                    Some(PaletteKind::NewMap) => "↑↓ choose · Enter start · Esc keep this map".into(),
                    _ => "↑↓ choose · Enter go · Esc back".into(),
                },
                Mode::Normal if !pending.is_empty() => "waiting for key · Esc cancel".into(),
                Mode::Normal if app.doc.layout == crate::doc::LayoutKind::TreeTable && !app.outline => "h l columns · i edit cell · Space v fields".into(),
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
                .text_color(c(if *tone == Tone::Error { th().err_text } else { th().ink }))
                .font_weight(if *tone == Tone::Error { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                .child(m.clone())
                .into_any_element(),
            None => {
                let crumb = app.breadcrumb();
                let last = crumb.last().cloned().unwrap_or_default();
                let head = if crumb.len() > 1 { format!("{} › ", crumb[..crumb.len() - 1].join(" › ")) } else { String::new() };
                div()
                    .px(px(12.))
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(StyledText::new(SharedString::from(format!("{head}{last}"))).with_highlights([(head.len()..head.len() + last.len(), HighlightStyle { color: Some(c(th().ink)), ..Default::default() })]))
                    .into_any_element()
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
            .bg(c(th().status_bg))
            .border_t_1()
            .border_color(c(th().line))
            .text_size(px(12.))
            .text_color(c(th().muted))
            .occlude()
            .child(div().h_full().flex().items_center().px(px(12.)).bg(c(color)).text_color(c(th().ground)).font_family(MONO).font_weight(FontWeight::SEMIBOLD).child(mode));
        if !pending.is_empty() {
            bar = bar.child(div().px(px(10.)).font_family(MONO).font_weight(FontWeight::SEMIBOLD).text_color(c(th().ink)).child(pending));
        }
        let zoom = if (app.zoom - 1.0).abs() > 0.01 { format!("{:.0}%", app.zoom * 100.0) } else { String::new() };
        bar.child(middle)
            .child(div().flex_none().px(px(12.)).font_family(MONO).child(if vw >= 1000.0 || app.mode != Mode::Normal { hint } else { String::new() }))
            .child(div().flex_none().px(px(8.)).font_family(MONO).child(zoom))
            .child(div().flex_none().px(px(12.)).border_l_1().border_color(c(th().line)).child(
                if app.doc.layout == crate::doc::LayoutKind::Sentence && !app.doc.is_root(app.selected) {
                    let set = app.doc.explicit_role(app.selected).is_some();
                    format!("{} · {}{}", app.doc.layout.name(), app.doc.role_label(app.selected), if set { "" } else { " (position)" })
                } else {
                    app.doc.layout.name().to_string()
                },
            ))
            .child(div().flex_none().px(px(12.)).border_l_1().border_color(c(th().line)).text_color(c(th().ink)).child(app.title()))
            .child(div().flex_none().pr(px(12.)).child(state))
    }
}

fn p_origin(app: &App) -> crate::doc::NodeId {
    app.palette_origin().unwrap_or(app.selected)
}

pub fn load_fonts(cx: &mut GpuiApp) {
    let fonts: Vec<std::borrow::Cow<'static, [u8]>> = FONTS.iter().map(|f| std::borrow::Cow::Borrowed(*f)).collect();
    if let Err(e) = cx.text_system().add_fonts(fonts) {
        eprintln!("mind: could not load bundled fonts: {e}");
    }
}

/// Append segments (screen coordinates relative to the canvas) to a path.
fn add_segs(b: &mut PathBuilder, segs: &[Seg], ox: f32, oy: f32) {
    let pt = |(x, y): (f32, f32)| point(px(ox + x), px(oy + y));
    for s in segs {
        match *s {
            Seg::Move(x, y) => b.move_to(pt((x, y))),
            Seg::Line(x, y) => b.line_to(pt((x, y))),
            Seg::Cubic(c1, c2, to) => b.cubic_bezier_to(pt(to), pt(c1), pt(c2)),
            Seg::Close => b.close(),
        }
    }
}

/// Fill then stroke each shape (already in screen coordinates), back to front.
fn paint_shapes(window: &mut Window, bounds: Bounds<gpui::Pixels>, shapes: &[(Shape, f32)], z: f32) {
    let ox: f32 = bounds.origin.x.into();
    let oy: f32 = bounds.origin.y.into();
    let col = |u: u32, a: f32| {
        let mut h = c(u);
        h.a = a;
        h
    };
    for (s, a) in shapes {
        if *a <= 0.01 {
            continue;
        }
        if let Some(fill) = s.fill {
            let mut b = PathBuilder::fill();
            add_segs(&mut b, &s.segs, ox, oy);
            if let Ok(path) = b.build() {
                window.paint_path(path, col(fill, *a));
            }
        }
        if let Some((color, w)) = s.stroke {
            let mut b = PathBuilder::stroke(px((w * z).max(0.8)));
            add_segs(&mut b, &s.segs, ox, oy);
            if let Ok(path) = b.build() {
                window.paint_path(path, col(color, *a));
            }
        }
    }
}
