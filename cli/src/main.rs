//! mindctl — read and edit `.mind` maps as compact text.
//!
//! Made for scripts and AI agents: maps print as an indented outline with
//! short ids instead of JSON, edits are single commands, and several edits
//! can go in one `batch` call. It uses the app's own document model
//! (`src/doc.rs`), so files it writes are exactly what the app writes.

#[allow(dead_code)]
#[path = "../../src/doc.rs"]
mod doc;

use anyhow::{anyhow, bail, Context as _, Result};
use doc::{Doc, LayoutKind, NodeId, Subtree};
use std::collections::{BTreeMap, HashMap};
use std::io::Read as _;
use std::path::{Path, PathBuf};

const HELP: &str = "\
mindctl — read and edit .mind maps as compact text

  mindctl DIR                     list maps in a folder
  mindctl FILE [show] [ID] [-d N] [-N]
                                  outline (from ID, N levels deep; -N hides notes)
  mindctl FILE find TEXT          nodes whose text, note or fields contain TEXT
  mindctl FILE add PARENT TEXT [-f k=v]... [-n NOTE] [--at I]
                                  add a child; prints its id
  mindctl FILE sib ID TEXT [--before] [-f k=v]... [-n NOTE]
                                  add a sibling after (or before) ID; prints its id
  mindctl FILE paste PARENT [--at I] < outline
                                  add whole subtrees from indented text on stdin
  mindctl FILE edit ID [-t TEXT] [-n NOTE] [-f k=v]... [--fold|--unfold] [--color N|none]
  mindctl FILE mv ID PARENT [--at I]
  mindctl FILE rm ID...
  mindctl FILE link A B           add the link between A and B, or remove it if present
  mindctl FILE ref ID TARGET [-l LABEL]
                                  link ID out of the map, or remove that link: TARGET is
                                  other.mind#ID (a node there), other.mind, any file, or
                                  a URL. Paths are from the current directory and are
                                  stored relative to FILE
  mindctl FILE backlinks [ID]     what links into FILE (or to node ID) from maps in its
                                  folder tree: `<- other.mind#uid text [-> target]`
  mindctl FILE layout [KIND]      show or set the map type
  mindctl FILE cols [A,B,...]     set tree-table columns (no value clears them)
  mindctl FILE new ROOT [--layout KIND]
  mindctl FILE batch < commands   one command per line (without FILE), saved once;
                                  any error saves nothing

Outline format (show prints it, paste reads it):
  ID text {field=value; field=value} …N
    | note line
    -> other.mind#uid (label)
  Two spaces per level. `…N` means N descendants hidden by -d. `~ A B` lines are
  links. `->` lines are links out of the map (refs). `@` is the header (layout, columns). paste takes the same lines without ids.

IDs: the short id shown, any unique prefix of it, `root`, the exact text of a
node (case-insensitive), or `$` for the last node added in this call.
-f k= (empty value) removes a field; -n \"\" clears a note. Text after the
id needs no quotes: `add root Buy milk` works. Exit status 1 on error;
edits print nothing on success.
";

fn main() {
    if let Err(e) = run() {
        eprintln!("mindctl: {e:#}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None | Some("-h" | "--help" | "help") => {
            print!("{HELP}");
            return Ok(());
        }
        Some("-V" | "--version") => {
            println!("mindctl {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        _ => {}
    }
    let path = Path::new(&args[0]);
    let rest = &args[1..];

    if path.is_dir() {
        if !rest.is_empty() {
            bail!("{} is a folder; give a .mind file", path.display());
        }
        return list_dir(path);
    }

    if rest.first().map(String::as_str) == Some("new") {
        let o = Opts::parse(&rest[1..], &["--layout"])?;
        if path.exists() {
            bail!("{} already exists", path.display());
        }
        let root = o.text(0);
        if root.is_empty() {
            bail!("usage: new ROOT [--layout KIND]");
        }
        let mut d = Doc::new(&root);
        if let Some(k) = o.val("--layout") {
            d.layout = parse_layout(k)?;
        }
        d.save(path)?;
        return Ok(());
    }

    let doc = Doc::load(path)?;
    let abs = if path.is_absolute() { path.to_path_buf() } else { std::env::current_dir()?.join(path) };
    let mut cx = Ctx { doc, changed: false, last: None, out: String::new(), path: Some(abs) };
    if rest.is_empty() || rest[0].starts_with('-') {
        // `mindctl FILE` and `mindctl FILE -d 2` are shorthand for show.
        let words: Vec<String> = std::iter::once("show".to_string()).chain(rest.iter().cloned()).collect();
        cx.exec(&words, false)?;
    } else if rest[0] == "batch" {
        let mut input = String::new();
        std::io::stdin().read_to_string(&mut input)?;
        for (n, line) in input.lines().enumerate() {
            let t = line.trim();
            if t.is_empty() || t.starts_with('#') {
                continue;
            }
            let words = split_words(t).with_context(|| format!("line {}", n + 1))?;
            cx.exec(&words, true).with_context(|| format!("line {}: {t}", n + 1))?;
        }
    } else {
        cx.exec(rest, false)?;
    }
    if cx.changed {
        cx.doc.save(path)?;
    }
    print!("{}", cx.finish());
    Ok(())
}

fn list_dir(dir: &Path) -> Result<()> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().map(|x| x == "mind").unwrap_or(false))
        .collect();
    entries.sort();
    for p in entries {
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        match Doc::load(&p) {
            Ok(d) => println!("{name}  {} ({} nodes, {})", one_line(&d.get(d.root).text), d.len(), layout_key(d.layout)),
            Err(e) => println!("{name}  (unreadable: {e})"),
        }
    }
    Ok(())
}

// ---- options -------------------------------------------------------------

struct Opts {
    pos: Vec<String>,
    flags: Vec<(String, String)>,
}

impl Opts {
    /// Flags in `valued` take the next argument. `--` ends options.
    fn parse(args: &[String], valued: &[&str]) -> Result<Opts> {
        let mut pos = vec![];
        let mut flags = vec![];
        let mut i = 0;
        let mut done = false;
        while i < args.len() {
            let a = &args[i];
            if done || !a.starts_with('-') || a == "-" || a.len() == 1 || a[1..].chars().all(|c| c.is_ascii_digit()) {
                pos.push(a.clone());
            } else if a == "--" {
                done = true;
            } else if valued.contains(&a.as_str()) {
                let v = args.get(i + 1).ok_or_else(|| anyhow!("{a} needs a value"))?;
                flags.push((a.clone(), v.clone()));
                i += 1;
            } else {
                flags.push((a.clone(), String::new()));
            }
            i += 1;
        }
        Ok(Opts { pos, flags })
    }
    fn has(&self, f: &str) -> bool {
        self.flags.iter().any(|(k, _)| k == f)
    }
    fn val(&self, f: &str) -> Option<&str> {
        self.flags.iter().rev().find(|(k, _)| k == f).map(|(_, v)| v.as_str())
    }
    fn vals<'a>(&'a self, f: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.flags.iter().filter(move |(k, _)| k == f).map(|(_, v)| v.as_str())
    }
    /// Positionals from `from` on, joined with spaces (so text needs no quotes).
    fn text(&self, from: usize) -> String {
        self.pos.get(from..).map(|p| p.join(" ")).unwrap_or_default()
    }
    fn pos(&self, i: usize, what: &str) -> Result<&str> {
        self.pos.get(i).map(String::as_str).ok_or_else(|| anyhow!("missing {what}"))
    }
    fn usize(&self, f: &str) -> Result<Option<usize>> {
        self.val(f).map(|v| v.parse::<usize>().map_err(|_| anyhow!("{f} wants a number, got \"{v}\""))).transpose()
    }
    fn check(&self, allowed: &[&str]) -> Result<()> {
        for (k, _) in &self.flags {
            if !allowed.contains(&k.as_str()) {
                bail!("unknown option {k}");
            }
        }
        Ok(())
    }
}

// ---- commands -------------------------------------------------------------

struct Ctx {
    doc: Doc,
    changed: bool,
    /// The last node created in this call, `$` in ids.
    last: Option<NodeId>,
    out: String,
    /// The map's file (absolute), for refs relative to it.
    path: Option<PathBuf>,
}

impl Ctx {
    fn exec(&mut self, words: &[String], in_batch: bool) -> Result<()> {
        let (cmd, args) = words.split_first().ok_or_else(|| anyhow!("empty command"))?;
        match cmd.as_str() {
            "show" | "s" => {
                let o = Opts::parse(args, &["-d"])?;
                o.check(&["-d", "-N"])?;
                let from = match o.pos.first() {
                    Some(s) => self.resolve(s)?,
                    None => self.doc.root,
                };
                let depth = o.usize("-d")?;
                self.show(from, depth, !o.has("-N"));
            }
            "find" | "f" => {
                let q = Opts::parse(args, &[])?.text(0).to_lowercase();
                if q.is_empty() {
                    bail!("usage: find TEXT");
                }
                let ids = short_ids(&self.doc);
                for id in self.doc.preorder() {
                    let n = self.doc.get(id);
                    let hit = n.text.to_lowercase().contains(&q)
                        || n.note.to_lowercase().contains(&q)
                        || n.fields.values().any(|v| v.to_lowercase().contains(&q));
                    if hit {
                        let under = n.parent.map(|p| format!("  < {}", one_line(&self.doc.get(p).text))).unwrap_or_default();
                        self.out.push_str(&format!("{} {}{}\n", ids[&id], one_line(&n.text), under));
                    }
                }
            }
            "add" | "a" => {
                let o = Opts::parse(args, &["-f", "-n", "--at"])?;
                o.check(&["-f", "-n", "--at"])?;
                let parent = self.resolve(o.pos(0, "PARENT")?)?;
                let text = o.text(1);
                let id = self.doc.add_child(parent, &text);
                if let Some(at) = o.usize("--at")? {
                    self.doc.reparent(id, parent, Some(at));
                }
                self.apply_node_opts(id, &o)?;
                self.created(id);
            }
            "sib" => {
                let o = Opts::parse(args, &["-f", "-n"])?;
                o.check(&["-f", "-n", "--before"])?;
                let of = self.resolve(o.pos(0, "ID")?)?;
                let id = self.doc.add_sibling(of, &o.text(1), !o.has("--before"));
                self.apply_node_opts(id, &o)?;
                self.created(id);
            }
            "paste" | "p" => {
                if in_batch {
                    bail!("paste reads stdin, so it cannot run inside batch; use add with $");
                }
                let o = Opts::parse(args, &["--at"])?;
                o.check(&["--at"])?;
                let parent = self.resolve(o.pos(0, "PARENT")?)?;
                let mut input = String::new();
                std::io::stdin().read_to_string(&mut input)?;
                let trees = parse_outline(&input)?;
                if trees.is_empty() {
                    bail!("nothing on stdin to paste");
                }
                let mut at = o.usize("--at")?;
                let mut made = vec![];
                for t in &trees {
                    let id = self.doc.insert_subtree(parent, at, t);
                    at = at.map(|a| a + 1);
                    made.push(id);
                }
                self.changed = true;
                self.last = made.last().copied();
                for id in made {
                    self.show_tree(id, None, false);
                }
            }
            "edit" | "e" => {
                let o = Opts::parse(args, &["-t", "-n", "-f", "--color"])?;
                o.check(&["-t", "-n", "-f", "--color", "--fold", "--unfold"])?;
                let id = self.resolve(o.pos(0, "ID")?)?;
                if o.pos.len() > 1 {
                    bail!("unexpected \"{}\" (new text goes after -t)", o.text(1));
                }
                if let Some(t) = o.val("-t") {
                    self.doc.get_mut(id).text = t.to_string();
                }
                if o.has("--fold") && !self.doc.is_root(id) && !self.doc.get(id).children.is_empty() {
                    self.doc.get_mut(id).folded = true;
                }
                if o.has("--unfold") {
                    self.doc.get_mut(id).folded = false;
                }
                if let Some(c) = o.val("--color") {
                    self.doc.get_mut(id).color = match c {
                        "none" | "" => None,
                        n => Some(n.parse::<u8>().map_err(|_| anyhow!("--color wants a number or none"))?),
                    };
                }
                self.apply_node_opts(id, &o)?;
                self.changed = true;
            }
            "mv" | "m" => {
                let o = Opts::parse(args, &["--at"])?;
                o.check(&["--at"])?;
                let id = self.resolve(o.pos(0, "ID")?)?;
                let parent = self.resolve(o.pos(1, "PARENT")?)?;
                if self.doc.is_root(id) {
                    bail!("the root cannot move");
                }
                if !self.doc.reparent(id, parent, o.usize("--at")?) {
                    bail!("cannot move a node under itself");
                }
                self.changed = true;
            }
            "rm" => {
                let o = Opts::parse(args, &[])?;
                if o.pos.is_empty() {
                    bail!("usage: rm ID...");
                }
                let ids: Vec<NodeId> = o.pos.iter().map(|s| self.resolve(s)).collect::<Result<_>>()?;
                for id in ids {
                    if self.doc.is_root(id) {
                        bail!("the root cannot be removed");
                    }
                    // Already gone if an ancestor was removed earlier in the list.
                    if self.doc.contains(id) {
                        self.doc.delete(id);
                    }
                }
                self.changed = true;
            }
            "link" | "l" => {
                let o = Opts::parse(args, &[])?;
                let a = self.resolve(o.pos(0, "A")?)?;
                let b = self.resolve(o.pos(1, "B")?)?;
                if a == b {
                    bail!("a node cannot link to itself");
                }
                let added = self.doc.toggle_link(a, b);
                self.out.push_str(if added { "linked\n" } else { "unlinked\n" });
                self.changed = true;
            }
            "ref" | "r" => {
                let o = Opts::parse(args, &["-l"])?;
                o.check(&["-l"])?;
                let id = self.resolve(o.pos(0, "ID")?)?;
                let target = o.text(1);
                if target.trim().is_empty() {
                    bail!("missing TARGET");
                }
                let (to, label) = self.ref_for(target.trim())?;
                let label = o.val("-l").map(str::to_string).unwrap_or(label);
                let added = self.doc.toggle_ref(id, doc::Ref { to, label });
                self.out.push_str(if added { "linked\n" } else { "unlinked\n" });
                self.changed = true;
            }
            "backlinks" | "bl" => {
                let o = Opts::parse(args, &[])?;
                o.check(&[])?;
                let Some(here) = self.path.clone() else { bail!("backlinks needs the map's file") };
                let only = o.pos.first().map(|s| self.resolve(s)).transpose()?;
                let (maps, _) = doc::nearby(&here);
                let mut found = doc::backlinks_from(&maps, &here);
                found.extend(doc::backlinks_in(&self.doc, &here, &here));
                let ids = short_ids(&self.doc);
                let by_uid: HashMap<&str, NodeId> = self.doc.preorder().into_iter().map(|id| (self.doc.get(id).uid.as_str(), id)).collect();
                for b in found {
                    let target = b.to.as_deref().and_then(|u| by_uid.get(u).copied());
                    let wanted = match only {
                        Some(n) => target == Some(n) || (n == self.doc.root && b.to.is_none()),
                        None => true,
                    };
                    if !wanted {
                        continue;
                    }
                    let from = if b.map == here { format!("#{}", b.uid) } else { format!("{}#{}", doc::ref_path(Some(&here), &b.map), b.uid) };
                    let to = match (only, target, &b.to) {
                        (Some(_), _, _) => String::new(),
                        (None, Some(t), _) => format!(" -> {}", ids[&t]),
                        (None, None, Some(u)) => format!(" -> {u} (not in this map)"),
                        (None, None, None) => " -> (the map)".to_string(),
                    };
                    self.out.push_str(&format!("<- {from} {}{to}\n", b.text));
                }
            }
            "layout" => {
                let o = Opts::parse(args, &[])?;
                if o.pos.is_empty() {
                    let all: Vec<&str> = LayoutKind::ALL.iter().map(|k| layout_key(*k)).collect();
                    self.out.push_str(&format!("{}  (one of: {})\n", layout_key(self.doc.layout), all.join(" ")));
                } else {
                    self.doc.layout = parse_layout(&o.text(0))?;
                    self.changed = true;
                }
            }
            "cols" => {
                let o = Opts::parse(args, &[])?;
                self.doc.columns = o.text(0).split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                self.changed = true;
            }
            "new" => bail!("new goes right after FILE and only on its own: mindctl FILE new ROOT"),
            "batch" => bail!("batch cannot nest"),
            other => bail!("unknown command \"{other}\" (mindctl --help lists them)"),
        }
        Ok(())
    }

    /// Output with created-node placeholders turned into short ids of the final map.
    fn finish(&self) -> String {
        let ids = short_ids(&self.doc);
        let by_uid: HashMap<&str, &str> = ids.iter().map(|(id, s)| (self.doc.get(*id).uid.as_str(), s.as_str())).collect();
        let mut out = String::with_capacity(self.out.len());
        for line in self.out.lines() {
            match line.strip_prefix('\u{0}') {
                Some(uid) => out.push_str(by_uid.get(uid).copied().unwrap_or("(removed)")),
                None => out.push_str(line),
            }
            out.push('\n');
        }
        out
    }

    fn created(&mut self, id: NodeId) {
        self.changed = true;
        self.last = Some(id);
        // Ids are printed after all commands run, so they reflect the final map.
        self.out.push_str(&format!("\u{0}{}\n", self.doc.get(id).uid));
    }

    fn apply_node_opts(&mut self, id: NodeId, o: &Opts) -> Result<()> {
        if let Some(n) = o.val("-n") {
            self.doc.get_mut(id).note = n.replace("\\n", "\n");
        }
        for kv in o.vals("-f") {
            let (k, v) = kv.split_once('=').ok_or_else(|| anyhow!("-f wants name=value, got \"{kv}\""))?;
            let k = k.trim();
            if k.is_empty() {
                bail!("-f needs a field name");
            }
            self.doc.set_field(id, k, v);
        }
        Ok(())
    }

    /// A ref (as stored) and its label for TARGET as typed: a URL, or a
    /// path from the current directory, with `#ID` to name a node of a map.
    fn ref_for(&self, t: &str) -> Result<(String, String)> {
        if doc::is_url(t) {
            return Ok((t.to_string(), String::new()));
        }
        let (p, frag) = match t.rsplit_once('#') {
            Some((p, f)) if p.ends_with(".mind") => (p, Some(f)),
            _ => (t, None),
        };
        let abs = doc::resolve_ref_path(None, p);
        let abs = if abs.is_absolute() { abs } else { std::env::current_dir()?.join(abs) };
        if !abs.exists() {
            bail!("{p} does not exist");
        }
        let to = doc::ref_path(self.path.as_deref(), &abs);
        let name = abs.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
        if !p.ends_with(".mind") {
            return Ok((to, name));
        }
        let other = Ctx { doc: Doc::load(&abs)?, changed: false, last: None, out: String::new(), path: Some(abs.clone()) };
        let node = match frag.filter(|f| !f.is_empty()) {
            Some(f) => other.resolve(f).with_context(|| format!("in {p}"))?,
            None => other.doc.root,
        };
        let n = other.doc.get(node);
        let to = if frag.is_some() { format!("{to}#{}", n.uid) } else { to };
        Ok((to, n.text.lines().next().unwrap_or("").to_string()))
    }

    fn resolve(&self, s: &str) -> Result<NodeId> {
        if s.is_empty() {
            bail!("empty id");
        }
        if s == "$" {
            return self.last.ok_or_else(|| anyhow!("$ means the last node added, but none was added yet"));
        }
        if s == "root" {
            return Ok(self.doc.root);
        }
        let all = self.doc.preorder();
        let ids = short_ids(&self.doc);
        let describe = |hits: &[NodeId]| hits.iter().map(|h| format!("{} {}", ids[h], one_line(&self.doc.get(*h).text))).collect::<Vec<_>>().join(", ");
        let hits: Vec<NodeId> = all.iter().copied().filter(|id| self.doc.get(*id).uid.starts_with(s)).collect();
        match hits.len() {
            1 => return Ok(hits[0]),
            0 => {}
            _ => bail!("id {s} matches several nodes: {}", describe(&hits)),
        }
        let low = s.to_lowercase();
        let hits: Vec<NodeId> = all.iter().copied().filter(|id| self.doc.get(*id).text.to_lowercase() == low).collect();
        match hits.len() {
            1 => Ok(hits[0]),
            0 => bail!("no node with id or text \"{s}\""),
            _ => bail!("\"{s}\" is the text of several nodes: {}", describe(&hits)),
        }
    }

    fn show(&mut self, from: NodeId, depth: Option<usize>, notes: bool) {
        if from == self.doc.root {
            let mut head = vec![];
            if self.doc.layout != LayoutKind::default() {
                head.push(format!("layout={}", layout_key(self.doc.layout)));
            }
            if !self.doc.columns.is_empty() {
                head.push(format!("cols={}", self.doc.columns.join(",")));
            }
            if !head.is_empty() {
                self.out.push_str(&format!("@ {}\n", head.join(" ")));
            }
        }
        let shown = self.show_tree(from, depth, notes);
        let ids = short_ids(&self.doc);
        for l in &self.doc.links {
            if shown.contains(&l.from) && shown.contains(&l.to) {
                self.out.push_str(&format!("~ {} {}\n", ids[&l.from], ids[&l.to]));
            }
        }
    }

    /// Print the subtree at `from`; returns the nodes printed.
    fn show_tree(&mut self, from: NodeId, depth: Option<usize>, notes: bool) -> Vec<NodeId> {
        let ids = short_ids(&self.doc);
        let mut shown = vec![];
        let mut stack = vec![(from, 0usize)];
        while let Some((id, d)) = stack.pop() {
            shown.push(id);
            let n = self.doc.get(id);
            let pad = "  ".repeat(d);
            let mut line = format!("{pad}{} {}", ids[&id], n.text.replace('\n', "\\n"));
            if !n.fields.is_empty() {
                let f: Vec<String> = n.fields.iter().map(|(k, v)| format!("{k}={v}")).collect();
                line.push_str(&format!(" {{{}}}", f.join("; ")));
            }
            let cut = depth.map(|max| d >= max).unwrap_or(false) && !n.children.is_empty();
            if cut {
                line.push_str(&format!(" …{}", self.doc.descendant_count(id)));
            }
            self.out.push_str(&line);
            self.out.push('\n');
            if notes {
                for l in n.note.lines() {
                    self.out.push_str(&format!("{pad}  | {l}\n"));
                }
            }
            for r in &n.refs {
                let label = if r.label.is_empty() { String::new() } else { format!(" ({})", r.label) };
                self.out.push_str(&format!("{pad}  -> {}{label}\n", r.to));
            }
            if !cut {
                for c in n.children.iter().rev() {
                    stack.push((*c, d + 1));
                }
            }
        }
        shown
    }
}

/// Shortest prefix (at least 3 characters) that tells each node's id apart from every other.
fn short_ids(doc: &Doc) -> HashMap<NodeId, String> {
    let mut v: Vec<(String, NodeId)> = doc.preorder().into_iter().map(|id| (doc.get(id).uid.clone(), id)).collect();
    v.sort();
    let lcp = |a: &str, b: &str| a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
    let mut m = HashMap::new();
    for i in 0..v.len() {
        let mut need = 3;
        if i > 0 {
            need = need.max(lcp(&v[i].0, &v[i - 1].0) + 1);
        }
        if i + 1 < v.len() {
            need = need.max(lcp(&v[i].0, &v[i + 1].0) + 1);
        }
        m.insert(v[i].1, v[i].0.chars().take(need).collect());
    }
    m
}

fn one_line(s: &str) -> String {
    s.replace('\n', " ")
}

fn layout_key(k: LayoutKind) -> &'static str {
    match k {
        LayoutKind::Balanced => "balanced",
        LayoutKind::RightTree => "right-tree",
        LayoutKind::OrgChart => "org-chart",
        LayoutKind::Timeline => "timeline",
        LayoutKind::Fishbone => "fishbone",
        LayoutKind::Board => "board",
        LayoutKind::Matrix => "matrix",
        LayoutKind::Document => "document",
        LayoutKind::TreeTable => "tree-table",
        LayoutKind::Bracket => "bracket",
        LayoutKind::Radial => "radial",
        LayoutKind::Graph => "graph",
        LayoutKind::Sentence => "sentence",
    }
}

/// Accepts the file key (`tree-table`) or the display name (`Tree table`), any case.
fn parse_layout(s: &str) -> Result<LayoutKind> {
    let norm = |x: &str| x.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let want = norm(s);
    LayoutKind::ALL
        .iter()
        .copied()
        .find(|k| norm(layout_key(*k)) == want || norm(k.name()) == want || (want == "mindmap" && *k == LayoutKind::Balanced))
        .ok_or_else(|| {
            let all: Vec<&str> = LayoutKind::ALL.iter().map(|k| layout_key(*k)).collect();
            anyhow!("unknown layout \"{s}\" (one of: {})", all.join(" "))
        })
}

// ---- parsing ----------------------------------------------------------------

/// Indented outline → subtrees. Any deeper indent is a child; `| text` is a
/// note line for the node above; `- ` / `* ` bullets are dropped; a trailing
/// `{k=v; k=v}` sets fields.
fn parse_outline(s: &str) -> Result<Vec<Subtree>> {
    let mut roots: Vec<Subtree> = vec![];
    let mut stack: Vec<(usize, Subtree)> = vec![];
    fn attach(stack: &mut [(usize, Subtree)], roots: &mut Vec<Subtree>, t: Subtree) {
        match stack.last_mut() {
            Some((_, p)) => p.children.push(t),
            None => roots.push(t),
        }
    }
    for (n, raw) in s.lines().enumerate() {
        let raw = raw.replace('\t', "    ");
        let body = raw.trim();
        if body.is_empty() {
            continue;
        }
        let indent = raw.len() - raw.trim_start().len();
        if let Some(r) = body.strip_prefix("-> ") {
            let (_, top) = stack.last_mut().ok_or_else(|| anyhow!("line {}: a -> line needs a node above it", n + 1))?;
            let r = r.trim();
            let (to, label) = match r.strip_suffix(')').and_then(|x| x.split_once(" (")) {
                Some((to, label)) => (to.trim(), label),
                None => (r, ""),
            };
            top.refs.push(doc::Ref { to: to.to_string(), label: label.to_string() });
            continue;
        }
        if let Some(note) = body.strip_prefix('|') {
            let note = note.strip_prefix(' ').unwrap_or(note);
            let (_, top) = stack.last_mut().ok_or_else(|| anyhow!("line {}: a note line needs a node above it", n + 1))?;
            if !top.note.is_empty() {
                top.note.push('\n');
            }
            top.note.push_str(note);
            continue;
        }
        let body = body.strip_prefix("- ").or_else(|| body.strip_prefix("* ")).unwrap_or(body);
        let (text, fields) = split_fields(body);
        let node = Subtree { text: text.replace("\\n", "\n"), note: String::new(), fields, folded: false, color: None, refs: vec![], children: vec![] };
        while stack.last().map(|(i, _)| *i >= indent).unwrap_or(false) {
            let (_, done) = stack.pop().unwrap();
            attach(&mut stack, &mut roots, done);
        }
        stack.push((indent, node));
    }
    while let Some((_, done)) = stack.pop() {
        attach(&mut stack, &mut roots, done);
    }
    Ok(roots)
}

fn split_fields(body: &str) -> (String, BTreeMap<String, String>) {
    let mut fields = BTreeMap::new();
    if let (true, Some(i)) = (body.ends_with('}'), body.rfind(" {")) {
        let inner = &body[i + 2..body.len() - 1];
        let pairs: Option<Vec<(String, String)>> = inner
            .split(';')
            .map(|p| p.split_once('=').map(|(k, v)| (k.trim().to_string(), v.trim().to_string())))
            .collect();
        if let Some(pairs) = pairs.filter(|p| p.iter().all(|(k, _)| !k.is_empty())) {
            for (k, v) in pairs {
                if !v.is_empty() {
                    fields.insert(k, v);
                }
            }
            return (body[..i].trim_end().to_string(), fields);
        }
    }
    (body.to_string(), fields)
}

/// Shell-like word splitting for batch lines: spaces separate words, "double"
/// and 'single' quotes group them, backslash escapes (\n is a newline inside "").
/// Split a batch line into words, shell style: spaces separate words,
/// '…' and "…" quote them. A backslash escapes only what needs it (a
/// space, a quote or another backslash; in "…" also \n for a new line)
/// and is kept otherwise, so Windows paths such as C:\Users\me pass
/// through unchanged.
fn split_words(line: &str) -> Result<Vec<String>> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut in_word = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' | '\'' => {
                in_word = true;
                loop {
                    match chars.next() {
                        Some(x) if x == c => break,
                        Some('\\') if c == '"' => match chars.peek().copied() {
                            Some('n') => {
                                chars.next();
                                cur.push('\n');
                            }
                            Some(x @ ('"' | '\\')) => {
                                chars.next();
                                cur.push(x);
                            }
                            Some(_) => cur.push('\\'),
                            None => bail!("unclosed quote"),
                        },
                        Some(x) => cur.push(x),
                        None => bail!("unclosed quote"),
                    }
                }
            }
            '\\' => {
                in_word = true;
                match chars.peek().copied() {
                    Some(n) if n.is_whitespace() || matches!(n, '"' | '\'' | '\\') => {
                        chars.next();
                        cur.push(n);
                    }
                    _ => cur.push('\\'),
                }
            }
            c if c.is_whitespace() => {
                if in_word {
                    out.push(std::mem::take(&mut cur));
                    in_word = false;
                }
            }
            c => {
                in_word = true;
                cur.push(c);
            }
        }
    }
    if in_word {
        out.push(cur);
    }
    Ok(out)
}

#[cfg(test)]
mod cli_tests {
    use super::*;

    fn ctx() -> Ctx {
        let mut d = Doc::new("Root");
        let a = d.add_child(d.root, "Alpha");
        d.add_child(a, "Child");
        d.add_child(d.root, "Beta");
        Ctx { doc: d, changed: false, last: None, out: String::new(), path: None }
    }
    fn run(cx: &mut Ctx, line: &str) -> Result<()> {
        cx.exec(&split_words(line)?, true)
    }

    #[test]
    fn backlinks_into_a_map() {
        let dir = std::env::temp_dir().join(format!("mindctl-bl-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let mut a = Doc::new("A");
        let goal = a.add_child(a.root, "Goal");
        let a_path = dir.join("a.mind");
        a.save(&a_path).unwrap();
        let mut b = Doc::new("B");
        let x = b.add_child(b.root, "Points at goal");
        b.get_mut(x).refs.push(doc::Ref { to: format!("../a.mind#{}", a.get(goal).uid), label: "Goal".into() });
        let y = b.add_child(b.root, "Points at the map");
        b.get_mut(y).refs.push(doc::Ref { to: "../a.mind".into(), label: String::new() });
        b.save(&dir.join("sub/b.mind")).unwrap();
        let mut cx = Ctx { doc: Doc::load(&a_path).unwrap(), changed: false, last: None, out: String::new(), path: Some(a_path) };
        run(&mut cx, "backlinks Goal").unwrap();
        assert_eq!(cx.out.trim(), format!("<- sub/b.mind#{} Points at goal", b.get(x).uid));
        cx.out.clear();
        run(&mut cx, "backlinks").unwrap();
        assert_eq!(cx.out.lines().count(), 2, "{}", cx.out);
        assert!(cx.out.contains("Points at the map -> (the map)"));
    }

    #[test]
    fn refs_out_of_the_map() {
        let dir = std::env::temp_dir().join(format!("mindctl-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let mut other = Doc::new("Other");
        let t = other.add_child(other.root, "Target");
        other.save(&dir.join("sub/b.mind")).unwrap();
        std::fs::write(dir.join("spec.pdf"), "x").unwrap();
        let mut cx = ctx();
        cx.path = Some(dir.join("a.mind"));
        let b = dir.join("sub/b.mind");
        run(&mut cx, &format!("ref Alpha {}#Target", b.display())).unwrap();
        run(&mut cx, &format!("ref Alpha {}", dir.join("spec.pdf").display())).unwrap();
        run(&mut cx, "ref Beta https://example.com -l Example").unwrap();
        let a = cx.resolve("Alpha").unwrap();
        let uid = other.get(t).uid.clone();
        assert_eq!(cx.doc.get(a).refs, vec![doc::Ref { to: format!("sub/b.mind#{uid}"), label: "Target".into() }, doc::Ref { to: "spec.pdf".into(), label: "spec.pdf".into() }]);
        assert!(run(&mut cx, "ref Alpha nope.txt").is_err());
        // Shown as -> lines, and paste reads them back.
        cx.out.clear();
        run(&mut cx, "show").unwrap();
        assert!(cx.out.contains(&format!("  -> sub/b.mind#{uid} (Target)")), "{}", cx.out);
        assert!(cx.out.contains("-> https://example.com (Example)"));
        let t = parse_outline("Node\n  -> x.mind#ab (Some (nested) label)\n  -> https://y.io\n").unwrap();
        assert_eq!(t[0].refs, vec![doc::Ref { to: "x.mind#ab".into(), label: "Some (nested) label".into() }, doc::Ref { to: "https://y.io".into(), label: String::new() }]);
        // Again removes.
        run(&mut cx, &format!("ref Alpha {}", dir.join("spec.pdf").display())).unwrap();
        assert_eq!(cx.doc.get(a).refs.len(), 1);
    }

    #[test]
    fn words() {
        assert_eq!(split_words(r#"add root "two words" -f 'a=b c' x\ y"#).unwrap(), vec!["add", "root", "two words", "-f", "a=b c", "x y"]);
        assert!(split_words("\"open").is_err());
        // Windows paths keep their backslashes; only escapes that mean something are taken.
        assert_eq!(split_words(r"ref A C:\Users\me\b.mind#x").unwrap(), vec!["ref", "A", r"C:\Users\me\b.mind#x"]);
        assert_eq!(split_words(r#"x "C:\a b\c.txt" 'C:\d\e'"#).unwrap(), vec!["x", r"C:\a b\c.txt", r"C:\d\e"]);
        assert_eq!(split_words(r#"a\\b "q\"t" "l1\nl2" "\\""#).unwrap(), vec![r"a\b", r#"q"t"#, "l1\nl2", r"\"]);
    }

    #[test]
    fn outline_roundtrip_through_paste() {
        let src = "Goals {Status=Doing; Owner=Me}\n  | first note\n  | second\n  Fast\n    Under 1s\n  - Keyboard\nRisks\n";
        let t = parse_outline(src).unwrap();
        assert_eq!(t.len(), 2);
        assert_eq!(t[0].text, "Goals");
        assert_eq!(t[0].fields["Owner"], "Me");
        assert_eq!(t[0].note, "first note\nsecond");
        assert_eq!(t[0].children.len(), 2);
        assert_eq!(t[0].children[0].children[0].text, "Under 1s");
        assert_eq!(t[0].children[1].text, "Keyboard");
        assert_eq!(split_fields("Set {a, b}").0, "Set {a, b}", "braces without k=v stay text");
    }

    #[test]
    fn edit_commands_and_ids() {
        let mut cx = ctx();
        run(&mut cx, "add alpha New one -f Status=Done --at 0").unwrap();
        let new = cx.last.unwrap();
        assert_eq!(cx.doc.get(cx.doc.resolve_text("Alpha")).children[0], new);
        run(&mut cx, "add $ Grandchild").unwrap();
        run(&mut cx, "edit child -t Renamed -n \"a\\nb\" -f k=v").unwrap();
        let r = cx.resolve("renamed").unwrap();
        assert_eq!(cx.doc.get(r).note, "a\nb");
        run(&mut cx, "mv renamed beta").unwrap();
        assert_eq!(cx.doc.get(r).parent, Some(cx.resolve("beta").unwrap()));
        assert!(run(&mut cx, "mv alpha \"new one\"").is_err(), "no cycles");
        run(&mut cx, "link alpha beta").unwrap();
        assert_eq!(cx.doc.links.len(), 1);
        run(&mut cx, "layout tree table").unwrap();
        assert_eq!(cx.doc.layout, LayoutKind::TreeTable);
        run(&mut cx, "cols Status, Owner").unwrap();
        assert_eq!(cx.doc.columns, vec!["Status", "Owner"]);
        run(&mut cx, "rm alpha grandchild").unwrap();
        assert!(cx.doc.links.is_empty());
        assert!(run(&mut cx, "rm root").is_err());
        let uid = cx.doc.get(r).uid.clone();
        assert_eq!(cx.resolve(&uid[..4]).unwrap(), r, "prefix ids resolve");
    }

    #[test]
    fn show_format() {
        let mut cx = ctx();
        run(&mut cx, "edit alpha -f s=1 -n hi").unwrap();
        cx.out.clear();
        run(&mut cx, "show -d 1").unwrap();
        let lines: Vec<&str> = cx.out.lines().collect();
        assert_eq!(lines.len(), 4, "{}", cx.out);
        assert!(lines[1].starts_with("  ") && lines[1].ends_with("Alpha {s=1} …1"), "{}", lines[1]);
        assert_eq!(lines[2], "    | hi");
        let ids = short_ids(&cx.doc);
        assert!(ids.values().all(|s| s.len() >= 3));
    }

    impl Doc {
        fn resolve_text(&self, t: &str) -> NodeId {
            self.preorder().into_iter().find(|id| self.get(*id).text == t).unwrap()
        }
    }
}
