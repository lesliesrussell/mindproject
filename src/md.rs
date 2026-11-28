//! Live-preview Markdown for notes, in the style of Obsidian: every line is
//! styled, and the markup characters are hidden except on the line being
//! edited, which shows its source so the caret never sits on invisible text.
//!
//! This is deliberately line-based and small. It covers what notes need
//! (headings, bullets, tasks, quotes, code, rules, bold, italic, code spans,
//! strikethrough, links) and leaves anything it does not recognise as text.

use std::ops::Range;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Plain,
    Blank,
    /// `#` to `######`.
    Heading(u8),
    /// `- `, `* ` or `+ `.
    Bullet,
    /// `- [ ] ` / `- [x] `.
    Task(bool),
    /// `1. ` or `1) ` (the number stays visible).
    Number,
    /// `> `.
    Quote,
    /// A ``` line opening or closing a code block.
    Fence,
    /// A line inside a code block.
    Code,
    /// `---`, `***` or `___` on its own.
    Rule,
}

/// How a run of display text is drawn. Flags combine (bold inside a link…).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub strike: bool,
    pub link: bool,
    /// Markup shown on the active line, drawn faint.
    pub marker: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// Byte range of this line in the source (without the newline).
    pub src: Range<usize>,
    pub block: Block,
    /// Leading spaces of a list item or quote, for indenting nested lists.
    pub indent: usize,
    /// What is drawn.
    pub display: String,
    /// `map[i]` is the source byte (relative to `src.start`) for display
    /// byte `i`; one extra entry maps the end of the display to the end of
    /// the line.
    pub map: Vec<usize>,
    /// Non-overlapping styled runs in display bytes, in order.
    pub runs: Vec<(Range<usize>, Style)>,
    /// The line shows its source (the caret is on it).
    pub active: bool,
}

impl Line {
    /// Source byte (absolute) for a display byte.
    pub fn to_source(&self, display_byte: usize) -> usize {
        self.src.start + self.map.get(display_byte).copied().unwrap_or(self.src.len())
    }
    /// Display byte for a source byte (absolute) on this line.
    pub fn to_display(&self, source_byte: usize) -> usize {
        let rel = source_byte.saturating_sub(self.src.start);
        self.map.iter().position(|&m| m >= rel).unwrap_or(self.display.len())
    }
}

/// Index of the line holding byte `at`.
pub fn line_index(text: &str, at: usize) -> usize {
    text[..at.min(text.len())].matches('\n').count()
}

/// Lay out `text` line by line. `cursor` (a byte offset) marks the active
/// line, which keeps its markup; `None` renders everything.
pub fn lines(text: &str, cursor: Option<usize>) -> Vec<Line> {
    let active_ix = cursor.map(|c| line_index(text, c));
    let mut out = vec![];
    let mut start = 0;
    let mut in_code = false;
    for (ix, raw) in text.split('\n').enumerate() {
        let src = start..start + raw.len();
        start = src.end + 1;
        out.push(line(raw, src, &mut in_code, active_ix == Some(ix)));
    }
    out
}

fn line(raw: &str, src: Range<usize>, in_code: &mut bool, active: bool) -> Line {
    let fence = raw.trim_start().starts_with("```");
    if fence || *in_code {
        if fence {
            *in_code = !*in_code;
        }
        let block = if fence { Block::Fence } else { Block::Code };
        let style = Style { code: true, marker: fence, ..Default::default() };
        return plain_line(raw, src, block, style, active);
    }
    let (block, prefix, replacement) = block_of(raw);
    if block == Block::Blank {
        return plain_line(raw, src, block, Style::default(), active);
    }
    if block == Block::Rule {
        let display = if active { raw } else { "" };
        let style = Style { marker: true, ..Default::default() };
        return plain_line(display, src, block, style, active);
    }
    let indent = raw.len() - raw.trim_start_matches(' ').len();
    // Per source byte: shown, and how.
    let mut keep = vec![true; raw.len()];
    let mut styles = vec![Style::default(); raw.len()];
    for i in indent..prefix {
        styles[i].marker = true;
        keep[i] = active;
    }
    // A numbered item keeps its number as ordinary text.
    if block == Block::Number {
        for i in indent..prefix {
            styles[i].marker = false;
            keep[i] = true;
        }
    }
    // Leading spaces become the line's indent when rendered.
    if !active && matches!(block, Block::Bullet | Block::Task(_) | Block::Number | Block::Quote) {
        for k in keep.iter_mut().take(indent) {
            *k = false;
        }
    }
    inline(raw, prefix, &mut keep, &mut styles, active);

    let mut display = String::with_capacity(raw.len() + 4);
    let mut map = vec![];
    let mut runs: Vec<(Range<usize>, Style)> = vec![];
    let mut push = |s: &str, at: usize, st: Style, display: &mut String, map: &mut Vec<usize>| {
        let d0 = display.len();
        display.push_str(s);
        map.extend(std::iter::repeat_n(at, s.len()));
        match runs.last_mut() {
            Some((r, last)) if *last == st && r.end == d0 => r.end = display.len(),
            _ => runs.push((d0..display.len(), st)),
        }
    };
    if !active {
        if let Some(rep) = replacement {
            push(rep, prefix, Style { marker: true, ..Default::default() }, &mut display, &mut map);
        }
    }
    for (i, ch) in raw.char_indices() {
        if keep[i] {
            push(&raw[i..i + ch.len_utf8()], i, styles[i], &mut display, &mut map);
        }
    }
    map.push(raw.len());
    Line { src, block, indent, display, map, runs, active }
}

fn plain_line(shown: &str, src: Range<usize>, block: Block, style: Style, active: bool) -> Line {
    let mut map: Vec<usize> = (0..shown.len()).collect();
    map.push(src.len());
    let runs = if shown.is_empty() { vec![] } else { vec![(0..shown.len(), style)] };
    Line { src, block, indent: 0, display: shown.to_string(), map, runs, active }
}

/// The block kind, where the content starts (bytes), and what replaces the
/// hidden prefix when the line is not active.
fn block_of(raw: &str) -> (Block, usize, Option<&'static str>) {
    let t = raw.trim_start_matches(' ');
    let indent = raw.len() - t.len();
    if t.trim().is_empty() {
        return (Block::Blank, 0, None);
    }
    let hashes = t.bytes().take_while(|b| *b == b'#').count();
    if (1..=6).contains(&hashes) && indent < 4 && (t.len() == hashes || t.as_bytes()[hashes] == b' ') {
        let after = (hashes + 1).min(t.len());
        return (Block::Heading(hashes as u8), indent + after, None);
    }
    let rule = t.trim_end();
    if let Some(ch) = rule.chars().next().filter(|c| matches!(c, '-' | '*' | '_')) {
        if rule.chars().all(|x| x == ch || x == ' ') && rule.chars().filter(|x| *x == ch).count() >= 3 {
            return (Block::Rule, raw.len(), None);
        }
    }
    for b in ["- ", "* ", "+ "] {
        if let Some(rest) = t.strip_prefix(b) {
            for (mark, done) in [("[ ] ", false), ("[x] ", true), ("[X] ", true)] {
                if rest.starts_with(mark) {
                    let rep = if done { "☑ " } else { "☐ " };
                    return (Block::Task(done), indent + 2 + mark.len(), Some(rep));
                }
            }
            return (Block::Bullet, indent + 2, Some("•  "));
        }
    }
    let digits = t.bytes().take_while(|b| b.is_ascii_digit()).count();
    if (1..=9).contains(&digits) && t[digits..].starts_with(". ") || (1..=9).contains(&digits) && t[digits..].starts_with(") ") {
        return (Block::Number, indent + digits + 2, None);
    }
    if let Some(rest) = t.strip_prefix('>') {
        let n = if rest.starts_with(' ') { 2 } else { 1 };
        return (Block::Quote, indent + n, None);
    }
    (Block::Plain, 0, None)
}

/// Mark inline markup from `from` on: styles for content, markers hidden
/// unless `active`.
fn inline(raw: &str, from: usize, keep: &mut [bool], styles: &mut [Style], active: bool) {
    let b = raw.as_bytes();
    let n = b.len();
    // Bytes already claimed by a code span or link markup.
    let mut taken = vec![false; n];
    let hide = |keep: &mut [bool], styles: &mut [Style], r: Range<usize>| {
        for i in r {
            styles[i].marker = true;
            keep[i] = active;
        }
    };

    // Code spans first: nothing inside them is markup.
    let mut i = from;
    while i < n {
        if b[i] == b'`' {
            if let Some(j) = raw[i + 1..].find('`').map(|j| i + 1 + j) {
                if j > i + 1 {
                    hide(keep, styles, i..i + 1);
                    hide(keep, styles, j..j + 1);
                    for k in i..=j {
                        taken[k] = true;
                        styles[k].code = true;
                    }
                    i = j + 1;
                    continue;
                }
            }
        }
        i += 1;
    }

    // Links: [text](url).
    let mut i = from;
    while i < n {
        if b[i] == b'[' && !taken[i] {
            if let Some(close) = raw[i + 1..].find("](").map(|j| i + 1 + j) {
                if let Some(end) = raw[close + 2..].find(')').map(|j| close + 2 + j) {
                    let clean = (i..=end).all(|k| !taken[k]) && close > i + 1;
                    if clean {
                        hide(keep, styles, i..i + 1);
                        hide(keep, styles, close..end + 1);
                        for t in taken.iter_mut().take(end + 1).skip(i) {
                            *t = true;
                        }
                        for s in styles.iter_mut().take(close).skip(i + 1) {
                            s.link = true;
                        }
                        i = end + 1;
                        continue;
                    }
                }
            }
        }
        i += 1;
    }

    // Paired delimiters, longest first so `**` is not read as two `*`.
    for (tok, apply) in [
        ("**", (|s: &mut Style| s.bold = true) as fn(&mut Style)),
        ("__", |s: &mut Style| s.bold = true),
        ("~~", |s: &mut Style| s.strike = true),
        ("*", |s: &mut Style| s.italic = true),
        ("_", |s: &mut Style| s.italic = true),
    ] {
        let len = tok.len();
        let mut i = from;
        while i + len <= n {
            if !opens(raw, &taken, i, tok) {
                i += 1;
                continue;
            }
            // Find a matching closer on the same line.
            let mut j = i + len + 1;
            let mut found = None;
            while j + len <= n {
                if closes(raw, &taken, j, tok, i + len) {
                    found = Some(j);
                    break;
                }
                j += 1;
            }
            let Some(j) = found else {
                i += 1;
                continue;
            };
            hide(keep, styles, i..i + len);
            hide(keep, styles, j..j + len);
            for st in styles.iter_mut().take(j).skip(i + len) {
                apply(st);
            }
            for t in taken.iter_mut().take(i + len).skip(i) {
                *t = true;
            }
            for t in taken.iter_mut().take(j + len).skip(j) {
                *t = true;
            }
            i = j + len;
        }
    }
}

fn is_run(raw: &str, taken: &[bool], i: usize, tok: &str) -> bool {
    let b = raw.as_bytes();
    let len = tok.len();
    if i + len > b.len() || &raw.as_bytes()[i..i + len] != tok.as_bytes() || (i..i + len).any(|k| taken[k]) {
        return false;
    }
    // A single `*`/`_` must not be part of a longer run (`**` is bold).
    if len == 1 {
        let c = b[i];
        if (i > 0 && b[i - 1] == c && !taken[i - 1]) || (i + 1 < b.len() && b[i + 1] == c && !taken[i + 1]) {
            return false;
        }
    }
    true
}

fn opens(raw: &str, taken: &[bool], i: usize, tok: &str) -> bool {
    if !is_run(raw, taken, i, tok) {
        return false;
    }
    let after = raw[i + tok.len()..].chars().next();
    let before = raw[..i].chars().next_back();
    if after.is_none_or(char::is_whitespace) {
        return false;
    }
    // `snake_case_words` are not italic.
    !(tok.starts_with('_') && before.is_some_and(char::is_alphanumeric))
}

fn closes(raw: &str, taken: &[bool], j: usize, tok: &str, content_start: usize) -> bool {
    if j <= content_start || !is_run(raw, taken, j, tok) {
        return false;
    }
    let before = raw[..j].chars().next_back();
    let after = raw[j + tok.len()..].chars().next();
    if before.is_none_or(char::is_whitespace) {
        return false;
    }
    !(tok.starts_with('_') && after.is_some_and(char::is_alphanumeric))
}

// ---- editing commands -------------------------------------------------------
//
// Keys for writing Markdown in a note: inline toggles, headings, lists,
// tasks, indenting and moving lines. They act on the selection, or on the
// word or line at the caret.

use crate::keys::{Snap, TextEdit};

/// A line's leading markup: indent, then a block marker, then the content.
struct Prefix<'a> {
    indent: &'a str,
    marker: Marker,
    rest: &'a str,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum Marker {
    None,
    Heading(usize),
    Bullet,
    Number,
    Task(bool),
    Quote,
}

fn prefix(line: &str) -> Prefix<'_> {
    let t = line.trim_start_matches(' ');
    let indent = &line[..line.len() - t.len()];
    let p = |marker, n: usize| Prefix { indent, marker, rest: &t[n..] };
    let hashes = t.bytes().take_while(|b| *b == b'#').count();
    if (1..=6).contains(&hashes) && t[hashes..].starts_with(' ') {
        return p(Marker::Heading(hashes), hashes + 1);
    }
    for b in ["- ", "* ", "+ "] {
        if let Some(r) = t.strip_prefix(b) {
            if r.starts_with("[ ] ") {
                return p(Marker::Task(false), 6);
            }
            if r.starts_with("[x] ") || r.starts_with("[X] ") {
                return p(Marker::Task(true), 6);
            }
            return p(Marker::Bullet, 2);
        }
    }
    let digits = t.bytes().take_while(|b| b.is_ascii_digit()).count();
    if (1..=9).contains(&digits) && (t[digits..].starts_with(". ") || t[digits..].starts_with(") ")) {
        return p(Marker::Number, digits + 2);
    }
    if let Some(r) = t.strip_prefix("> ") {
        return Prefix { indent, marker: Marker::Quote, rest: r };
    }
    p(Marker::None, 0)
}

impl TextEdit {
    /// Markdown editing keys; true if `key` was one (and the text changed).
    pub fn md_key(&mut self, key: &str) -> bool {
        match key {
            "cmd-b" => self.toggle_wrap("**"),
            "cmd-i" => self.toggle_wrap("*"),
            "cmd-e" => self.toggle_wrap("`"),
            "cmd-shift-x" => self.toggle_wrap("~~"),
            "cmd-k" => self.link(),
            "cmd-0" => self.heading(0),
            "cmd-1" | "cmd-2" | "cmd-3" | "cmd-4" | "cmd-5" | "cmd-6" => self.heading(key[4..].parse().unwrap_or(1)),
            "cmd-m" => self.list(Marker::Bullet),
            "cmd-o" => self.list(Marker::Number),
            "cmd-t" => self.list(Marker::Task(false)),
            // macOS reports Cmd-Shift-. as cmd->.
            "cmd->" | "cmd-shift-." => self.list(Marker::Quote),
            "cmd-enter" => self.toggle_task(),
            "tab" => self.indent(true),
            "shift-tab" => self.indent(false),
            "alt-up" => self.move_lines(-1),
            "alt-down" => self.move_lines(1),
            _ => return false,
        }
        true
    }

    /// The selection, or the word around the caret (possibly empty).
    fn target(&self) -> (usize, usize, bool) {
        if let Some(r) = self.selection() {
            return (r.start, r.end, true);
        }
        let word = |c: char| c.is_alphanumeric() || c == '_' || c == '\'';
        let a = self.text[..self.cursor].char_indices().rev().take_while(|(_, c)| word(*c)).last().map(|(i, _)| i).unwrap_or(self.cursor);
        let b = self.text[self.cursor..].char_indices().find(|(_, c)| !word(*c)).map(|(i, _)| self.cursor + i).unwrap_or(self.text.len());
        (a, b, false)
    }

    /// Wrap the selection or word in `tok` (`**`, `*`, `` ` ``, `~~`), or
    /// unwrap it if it already is.
    fn toggle_wrap(&mut self, tok: &str) {
        let n = tok.len();
        let (a, b, selected) = self.target();
        self.snap(Snap::Other);
        let star = tok.starts_with('*');
        // How many `*` sit right outside the range, to tell *x* from **x**.
        let run = |s: &str| s.chars().take_while(|c| *c == '*').count();
        let before = run(&self.text[..a].chars().rev().collect::<String>());
        let after = run(&self.text[b..]);
        let wrapped_outside = a >= n
            && self.text[..a].ends_with(tok)
            && self.text[b..].starts_with(tok)
            && (!star || (if n == 1 { before % 2 == 1 && after % 2 == 1 } else { before >= 2 && after >= 2 && before != 4 }));
        let inner = &self.text[a..b];
        let wrapped_inside = selected && inner.len() >= 2 * n && inner.starts_with(tok) && inner.ends_with(tok);
        let (na, nb, shift_at) = if wrapped_outside {
            self.text.replace_range(b..b + n, "");
            self.text.replace_range(a - n..a, "");
            (a - n, b - n, -(n as isize))
        } else if wrapped_inside {
            self.text.replace_range(b - n..b, "");
            self.text.replace_range(a..a + n, "");
            (a, b - 2 * n, 0)
        } else {
            self.text.insert_str(b, tok);
            self.text.insert_str(a, tok);
            (a + n, b + n, n as isize)
        };
        if selected {
            self.anchor = Some(na);
            self.cursor = nb;
        } else if a == b {
            self.cursor = na;
        } else {
            self.cursor = (self.cursor as isize + shift_at).clamp(na as isize, nb as isize) as usize;
        }
    }

    /// `[text]()` with the caret in the parentheses, or `[](url)` around a URL.
    fn link(&mut self) {
        let (mut a, mut b, selected) = self.target();
        if !selected {
            // A URL under the caret counts as one word.
            let sa = self.text[..self.cursor].rfind(char::is_whitespace).map(|i| i + 1).unwrap_or(0);
            let sb = self.text[self.cursor..].find(char::is_whitespace).map(|i| self.cursor + i).unwrap_or(self.text.len());
            if self.text[sa..sb].starts_with("http://") || self.text[sa..sb].starts_with("https://") {
                (a, b) = (sa, sb);
            }
        }
        self.snap(Snap::Other);
        let t = self.text[a..b].to_string();
        let (s, caret) = if t.starts_with("http://") || t.starts_with("https://") {
            (format!("[]({t})"), a + 1)
        } else if t.is_empty() {
            ("[]()".to_string(), a + 1)
        } else {
            (format!("[{t}]()"), a + t.len() + 3)
        };
        self.text.replace_range(a..b, &s);
        self.cursor = caret;
        self.anchor = None;
    }

    /// Start and end of the lines the selection (or caret) touches.
    fn line_span(&self) -> (usize, usize) {
        let (a, b) = self.selection().map(|r| (r.start, r.end)).unwrap_or((self.cursor, self.cursor));
        let s = self.text[..a].rfind('\n').map(|i| i + 1).unwrap_or(0);
        let e = self.text[b..].find('\n').map(|i| b + i).unwrap_or(self.text.len());
        (s, e)
    }

    /// Rewrite each line in the span with `f(index, line)`; the caret and
    /// the selection keep their distance from the end of their line.
    fn map_lines(&mut self, mut f: impl FnMut(usize, &str) -> String) {
        let (s, e) = self.line_span();
        self.snap(Snap::Other);
        let old: Vec<String> = self.text[s..e].split('\n').map(str::to_string).collect();
        let new: Vec<String> = old.iter().enumerate().map(|(i, l)| f(i, l)).collect();
        let place = |p: usize| -> usize {
            let rel = p - s;
            let i = self.text[s..p].matches('\n').count();
            let start_old: usize = old[..i].iter().map(|l| l.len() + 1).sum();
            let from_end = (start_old + old[i].len()).saturating_sub(rel);
            let start_new: usize = new[..i].iter().map(|l| l.len() + 1).sum();
            s + start_new + new[i].len().saturating_sub(from_end)
        };
        let cursor = place(self.cursor);
        let anchor = self.anchor.map(&place);
        self.text.replace_range(s..e, &new.join("\n"));
        self.cursor = cursor;
        self.anchor = anchor;
    }

    /// Make the lines headings of `level` (again: back to text; 0: text).
    fn heading(&mut self, level: usize) {
        let (s, e) = self.line_span();
        let all = self.text[s..e].split('\n').all(|l| prefix(l).marker == Marker::Heading(level));
        self.map_lines(|_, l| {
            let p = prefix(l);
            if level == 0 || all {
                if matches!(p.marker, Marker::Heading(_)) {
                    return p.rest.to_string();
                }
                return l.to_string();
            }
            let rest = if p.marker == Marker::None { l.trim_start() } else { p.rest };
            format!("{} {rest}", "#".repeat(level))
        });
    }

    /// Make the lines bullets, numbers, tasks or quotes, or undo that if
    /// they all already are. Blank lines are left alone.
    fn list(&mut self, kind: Marker) {
        let (s, e) = self.line_span();
        let same = |m: Marker| m == kind || matches!((m, kind), (Marker::Task(_), Marker::Task(_)));
        let all = self.text[s..e].split('\n').filter(|l| !l.trim().is_empty()).all(|l| same(prefix(l).marker));
        let mut n = 0;
        self.map_lines(|_, l| {
            if l.trim().is_empty() {
                return l.to_string();
            }
            let p = prefix(l);
            if all {
                return format!("{}{}", p.indent, p.rest);
            }
            n += 1;
            let marker = match kind {
                Marker::Bullet => "- ".to_string(),
                Marker::Number => format!("{n}. "),
                Marker::Task(_) => "- [ ] ".to_string(),
                _ => "> ".to_string(),
            };
            format!("{}{marker}{}", p.indent, p.rest)
        });
    }

    /// Check or uncheck tasks; other lines become unchecked tasks.
    fn toggle_task(&mut self) {
        self.map_lines(|_, l| {
            if l.trim().is_empty() {
                return l.to_string();
            }
            let p = prefix(l);
            match p.marker {
                Marker::Task(done) => format!("{}- [{}] {}", p.indent, if done { " " } else { "x" }, p.rest),
                Marker::Bullet | Marker::None | Marker::Number => format!("{}- [ ] {}", p.indent, p.rest),
                _ => l.to_string(),
            }
        });
    }

    /// Tab / Shift-Tab: indent list lines (or the selected lines) by two
    /// spaces; on a plain line with no selection Tab types two spaces.
    fn indent(&mut self, deeper: bool) {
        let listy = matches!(prefix(&self.text[self.line_start()..self.line_end()]).marker, Marker::Bullet | Marker::Number | Marker::Task(_) | Marker::Quote);
        if deeper && !listy && self.selection().is_none() {
            self.insert("  ");
            return;
        }
        self.map_lines(|_, l| {
            if deeper {
                if l.is_empty() {
                    String::new()
                } else {
                    format!("  {l}")
                }
            } else {
                let n = l.len() - l.trim_start_matches(' ').len();
                l[n.min(2)..].to_string()
            }
        });
    }

    /// Alt-Up / Alt-Down: move the lines past the one above or below.
    fn move_lines(&mut self, dir: i32) {
        let (s, e) = self.line_span();
        let len = self.text.len();
        if (dir < 0 && s == 0) || (dir > 0 && e == len) {
            return;
        }
        self.snap(Snap::Other);
        let block = self.text[s..e].to_string();
        let shift = if dir < 0 {
            let ps = self.text[..s - 1].rfind('\n').map(|i| i + 1).unwrap_or(0);
            let other = self.text[ps..s - 1].to_string();
            self.text.replace_range(ps..e, &format!("{block}\n{other}"));
            -((other.len() + 1) as isize)
        } else {
            let ne = self.text[e + 1..].find('\n').map(|i| e + 1 + i).unwrap_or(len);
            let other = self.text[e + 1..ne].to_string();
            self.text.replace_range(s..ne, &format!("{other}\n{block}"));
            (other.len() + 1) as isize
        };
        self.cursor = (self.cursor as isize + shift) as usize;
        self.anchor = self.anchor.map(|p| (p as isize + shift) as usize);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ed(text: &str, cursor: usize) -> TextEdit {
        let mut e = TextEdit::new(text, false, true);
        e.cursor = cursor;
        e
    }

    #[test]
    fn inline_toggles_wrap_and_unwrap() {
        let mut e = ed("say hello now", 6);
        e.key("cmd-b");
        assert_eq!(e.text, "say **hello** now");
        e.key("cmd-b");
        assert_eq!(e.text, "say hello now");
        assert_eq!(e.cursor, 6);
        e.key("cmd-i");
        assert_eq!(e.text, "say *hello* now");
        e.key("cmd-b");
        assert_eq!(e.text, "say ***hello*** now");
        e.key("cmd-i");
        assert_eq!(e.text, "say **hello** now");
        // Selection.
        let mut e = ed("a b c", 0);
        e.anchor = Some(0);
        e.cursor = 3;
        e.key("cmd-e");
        assert_eq!(e.text, "`a b` c");
        assert_eq!(e.selected_text().as_deref(), Some("a b"));
        e.key("cmd-shift-x");
        assert_eq!(e.text, "`~~a b~~` c");
        // Nothing under the caret: an empty pair, caret inside.
        let mut e = ed("x ", 2);
        e.key("cmd-b");
        assert_eq!(e.text, "x ****");
        assert_eq!(e.cursor, 4);
        e.insert("y");
        assert_eq!(e.text, "x **y**");
    }

    #[test]
    fn links() {
        let mut e = ed("see docs", 5);
        e.key("cmd-k");
        assert_eq!(e.text, "see [docs]()");
        assert_eq!(&e.text[e.cursor..], ")");
        let mut e = ed("https://x.io", 3);
        e.key("cmd-k");
        assert_eq!(e.text, "[](https://x.io)");
        assert_eq!(e.cursor, 1);
    }

    #[test]
    fn headings_and_lists() {
        let mut e = ed("Title\nbody", 2);
        e.key("cmd-2");
        assert_eq!(e.text, "## Title\nbody");
        assert_eq!(e.cursor, 5);
        e.key("cmd-1");
        assert_eq!(e.text, "# Title\nbody");
        e.key("cmd-1");
        assert_eq!(e.text, "Title\nbody");
        let mut e = ed("one\n\ntwo\nthree", 0);
        e.key("cmd-a");
        e.key("cmd-o");
        assert_eq!(e.text, "1. one\n\n2. two\n3. three");
        e.key("cmd-m");
        assert_eq!(e.text, "- one\n\n- two\n- three");
        e.key("cmd-m");
        assert_eq!(e.text, "one\n\ntwo\nthree");
        e.key("cmd->");
        assert_eq!(e.text, "> one\n\n> two\n> three");
        let mut e = ed("- buy milk", 4);
        e.key("cmd-enter");
        assert_eq!(e.text, "- [ ] buy milk");
        e.key("cmd-enter");
        assert_eq!(e.text, "- [x] buy milk");
        e.key("cmd-t");
        assert_eq!(e.text, "buy milk");
        e.key("cmd-t");
        assert_eq!(e.text, "- [ ] buy milk");
        e.key("cmd-enter");
        assert_eq!(e.text, "- [x] buy milk");
    }

    #[test]
    fn indent_and_move_lines() {
        let mut e = ed("- a\n- b", 6);
        e.key("tab");
        assert_eq!(e.text, "- a\n  - b");
        assert_eq!(&e.text[e.cursor..], "b");
        e.key("shift-tab");
        assert_eq!(e.text, "- a\n- b");
        let mut e = ed("plain", 5);
        e.key("tab");
        assert_eq!(e.text, "plain  ");
        let mut e = ed("1\n2\n3", 2);
        e.key("alt-up");
        assert_eq!(e.text, "2\n1\n3");
        assert_eq!(e.cursor, 0);
        e.key("alt-down");
        e.key("alt-down");
        assert_eq!(e.text, "1\n3\n2");
        assert_eq!(&e.text[e.cursor..], "2");
    }

    #[test]
    fn selection_undo_and_redo() {
        let mut e = ed("hello world", 0);
        e.key("shift-alt-right");
        e.key("alt-shift-right");
        assert_eq!(e.selected_text().as_deref(), Some("hello world"));
        e.key("left");
        assert_eq!((e.cursor, e.selection()), (0, None));
        e.key("shift-right");
        e.key("shift-right");
        e.insert("J");
        assert_eq!(e.text, "Jllo world");
        e.key("cmd-z");
        assert_eq!(e.text, "hello world");
        e.key("cmd-shift-z");
        assert_eq!(e.text, "Jllo world");
        // A run of typing undoes in one step.
        let mut e = ed("", 0);
        for c in ["a", "b", "c"] {
            e.insert(c);
        }
        e.key("cmd-b");
        e.key("cmd-z");
        assert_eq!(e.text, "abc");
        e.key("cmd-z");
        assert_eq!(e.text, "");
        // Backspace removes a selection.
        let mut e = ed("abc", 0);
        e.key("cmd-a");
        e.key("backspace");
        assert_eq!(e.text, "");
    }

    fn shown(text: &str) -> Vec<String> {
        lines(text, None).into_iter().map(|l| l.display).collect()
    }

    fn style_of(l: &Line, word: &str) -> Style {
        let at = l.display.find(word).expect("word shown");
        l.runs.iter().find(|(r, _)| r.contains(&at)).map(|(_, s)| *s).unwrap()
    }

    #[test]
    fn blocks_hide_their_markup_when_not_active() {
        let t = "# Title\n- item\n  - nested\n- [ ] todo\n- [x] done\n1. first\n> quoted\n---\nplain";
        assert_eq!(shown(t), ["Title", "•  item", "•  nested", "☐ todo", "☑ done", "1. first", "quoted", "", "plain"]);
        let ls = lines(t, None);
        assert_eq!(ls[0].block, Block::Heading(1));
        assert_eq!(ls[2].indent, 2);
        assert_eq!(ls[3].block, Block::Task(false));
        assert_eq!(ls[4].block, Block::Task(true));
        assert_eq!(ls[7].block, Block::Rule);
    }

    #[test]
    fn the_active_line_shows_its_source() {
        let t = "# Title\n**bold** text";
        let ls = lines(t, Some(t.len()));
        assert_eq!(ls[0].display, "Title");
        assert_eq!(ls[1].display, "**bold** text");
        assert!(style_of(&ls[1], "**").marker);
        assert!(style_of(&ls[1], "bold").bold);
        let ls = lines(t, Some(0));
        assert_eq!(ls[0].display, "# Title");
        assert_eq!(ls[1].display, "bold text");
    }

    #[test]
    fn inline_styles() {
        let ls = lines("a **b** *c* `d *e*` ~~f~~ [g](http://x) h_i_j _k_", None);
        let l = &ls[0];
        assert_eq!(l.display, "a b c d *e* f g h_i_j k");
        assert!(style_of(l, "b").bold);
        assert!(style_of(l, "c").italic);
        assert!(style_of(l, "d").code);
        assert!(style_of(l, "*e*").code && !style_of(l, "*e*").italic);
        assert!(style_of(l, "f").strike);
        assert!(style_of(l, "g").link);
        assert!(!style_of(l, "h_i_j").italic);
        assert!(style_of(l, " k").italic || style_of(l, "k").italic);
    }

    #[test]
    fn unmatched_and_spaced_markers_stay_text() {
        assert_eq!(shown("2 * 3 * 4"), ["2 * 3 * 4"]);
        assert_eq!(shown("**open only"), ["**open only"]);
        assert_eq!(shown("a ` b"), ["a ` b"]);
    }

    #[test]
    fn code_blocks_are_left_alone() {
        let t = "```rust\nlet x = **y**;\n```\n**z**";
        let ls = lines(t, None);
        assert_eq!(ls.iter().map(|l| l.block).collect::<Vec<_>>(), [Block::Fence, Block::Code, Block::Fence, Block::Plain]);
        assert_eq!(ls[1].display, "let x = **y**;");
        assert_eq!(ls[3].display, "z");
    }

    #[test]
    fn display_maps_back_to_source() {
        let t = "intro\n- **bold** end";
        let ls = lines(t, None);
        let l = &ls[1];
        assert_eq!(l.display, "•  bold end");
        let b = l.display.find("bold").unwrap();
        assert_eq!(&t[l.to_source(b)..l.to_source(b) + 4], "bold");
        assert_eq!(l.to_source(l.display.len()), t.len());
        assert_eq!(l.to_display(t.find("end").unwrap()), l.display.find("end").unwrap());
        // Every line of the source is covered, in order.
        assert_eq!(ls[0].src, 0..5);
        assert_eq!(ls[1].src, 6..t.len());
    }

    #[test]
    fn utf8_is_safe() {
        let t = "- café **naïve** ☕";
        for c in 0..=t.len() {
            if t.is_char_boundary(c) {
                let ls = lines(t, Some(c));
                assert!(ls[0].display.is_char_boundary(ls[0].to_display(c)));
            }
        }
        assert_eq!(shown(t), ["•  café naïve ☕"]);
    }

    #[test]
    fn line_index_counts_newlines() {
        assert_eq!(line_index("a\nb\nc", 0), 0);
        assert_eq!(line_index("a\nb\nc", 2), 1);
        assert_eq!(line_index("a\nb\nc", 5), 2);
    }
}
