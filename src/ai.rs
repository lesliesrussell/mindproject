//! Ask Claude about the selected node.
//!
//! The map goes to Claude as the same compact outline mindctl prints (short
//! ids, two spaces per level), and Claude answers in a small line language:
//! `say` lines to show the user, and `add` / `sib` / `edit` / `mv` / `rm` /
//! `link` lines that change the map. Plain text rather than tool calls, so
//! the reply is cheap, easy to check, and applied in one undoable step.
//!
//! Two ways to reach Claude, both run as a child process off the UI thread:
//! - Claude Code (`claude -p`), which uses the Claude plan you are logged in
//!   with. ANTHROPIC_API_KEY is removed from its environment so it never
//!   switches to API billing behind your back.
//! - The Claude API through `curl`, with the key read from the macOS Keychain
//!   (`security find-generic-password -s mind -a anthropic-api-key -w`), or
//!   elsewhere from the MIND_ANTHROPIC_API_KEY environment variable.

use crate::doc::{Doc, NodeId};
use std::collections::HashMap;
use std::io::{Read as _, Write as _};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Via {
    /// Claude Code, on your Claude plan.
    Code,
    /// The Claude API, with a key from the Keychain (MIND_ANTHROPIC_API_KEY off the Mac).
    Api,
}

impl Via {
    pub fn slug(self) -> &'static str {
        match self {
            Via::Code => "code",
            Via::Api => "api",
        }
    }
    pub fn parse(s: &str) -> Option<Via> {
        match s.trim().to_lowercase().as_str() {
            "code" | "claude-code" | "plan" | "subscription" => Some(Via::Code),
            "api" | "key" => Some(Via::Api),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub via: Via,
    /// Model alias or id; None uses Claude Code's default, or Sonnet on the API.
    pub model: Option<String>,
    /// Path to the `claude` executable when it is not found on its own.
    pub claude_path: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { via: Via::Code, model: None, claude_path: None }
    }
}

static SETTINGS: Mutex<Option<Settings>> = Mutex::new(None);

/// The app-wide Claude settings (saved in settings.json).
pub fn settings() -> Settings {
    SETTINGS.lock().ok().and_then(|s| s.clone()).unwrap_or_default()
}
pub fn set_settings(s: Settings) {
    if let Ok(mut g) = SETTINGS.lock() {
        *g = Some(s);
    }
}

const API_DEFAULT_MODEL: &str = "claude-sonnet-5-5";
const TIMEOUT: Duration = Duration::from_secs(180);

// ---- the outline Claude sees -------------------------------------------------------

/// Shortest unique id prefix, at least three characters (as mindctl prints them).
pub fn short_ids(doc: &Doc) -> HashMap<NodeId, String> {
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

/// The subtree at `from`, `depth` levels deep (None: all), at most `max` lines.
fn outline(doc: &Doc, ids: &HashMap<NodeId, String>, from: NodeId, depth: Option<usize>, max: usize) -> String {
    let mut out = String::new();
    let mut lines = 0;
    let mut stack = vec![(from, 0usize)];
    while let Some((id, d)) = stack.pop() {
        if lines >= max {
            out.push_str("  …(more not shown)\n");
            break;
        }
        let n = doc.get(id);
        let pad = "  ".repeat(d);
        let mut line = format!("{pad}{} {}", ids[&id], n.text.replace('\n', "\\n"));
        if !n.fields.is_empty() {
            let f: Vec<String> = n.fields.iter().map(|(k, v)| format!("{k}={v}")).collect();
            line.push_str(&format!(" {{{}}}", f.join("; ")));
        }
        let cut = depth.map(|m| d >= m).unwrap_or(false) && !n.children.is_empty();
        if cut {
            line.push_str(&format!(" …{}", doc.descendant_count(id)));
        }
        out.push_str(&line);
        out.push('\n');
        lines += 1;
        for l in n.note.lines() {
            out.push_str(&format!("{pad}  | {l}\n"));
        }
        if !cut {
            for c in n.children.iter().rev() {
                stack.push((*c, d + 1));
            }
        }
    }
    out
}

pub const SYSTEM: &str = "\
You help someone build a mind map in the app \"mind\". You see the map as an outline: each line \
is a short node id, the node's text, optional {field=value; …}, and \"…N\" when N descendants are \
not shown. Lines starting with \"| \" are the note of the node above. Two spaces per level.

Reply ONLY with lines in this language. No other text, no code fences, no numbering:
say TEXT                                  a line to show the person (answers, explanations)
add PARENT TEXT [-f name=value] [-n NOTE]  add a child under PARENT
sib ID TEXT [--before]                    add a sibling after (or before) ID
edit ID [-t TEXT] [-n NOTE] [-f name=value]
mv ID PARENT [--at INDEX]
rm ID
link A B

IDs: only ids that appear in the outline, `root`, or `$` for the node you added last. \
Put text with spaces in double quotes when an option follows it. Keep node text short, like a \
mind-map label (two to six words); put detail in a note with -n. Add under the selected node \
unless asked otherwise. If the person only asks a question, answer with say lines and change \
nothing. Never remove or rewrite nodes unless asked. Keep say lines brief.";

/// What Claude is asked: the map's top levels, the path to the selection, the
/// selected branch in full, and the question.
pub fn user_message(doc: &Doc, sel: NodeId, question: &str) -> String {
    let ids = short_ids(doc);
    let path: Vec<String> = doc.path(sel).iter().map(|id| format!("{} {}", ids[id], doc.get(*id).text.replace('\n', " "))).collect();
    let mut m = format!("Map type: {}\n\nTop of the map:\n{}", doc.layout.name(), outline(doc, &ids, doc.root, Some(1), 60));
    m.push_str(&format!("\nSelected node, from the root down: {}\n", path.join(" > ")));
    m.push_str(&format!("\nSelected branch:\n{}", outline(doc, &ids, sel, None, 300)));
    m.push_str(&format!("\nRequest: {}\n", question.trim()));
    m
}

// ---- the reply ------------------------------------------------------------------------

/// Shell-like word splitting: spaces separate, "double" and 'single' quotes
/// group, backslash escapes (\n is a newline inside double quotes).
pub fn split_words(line: &str) -> Result<Vec<String>, String> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut in_word = false;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' | '\'' | '“' | '”' => {
                let close = match c {
                    '“' => '”',
                    other => other,
                };
                in_word = true;
                loop {
                    match chars.next() {
                        Some(x) if x == close || (close == '"' && x == '”') => break,
                        Some('\\') if close != '\'' => match chars.next() {
                            Some('n') => cur.push('\n'),
                            Some(x) => cur.push(x),
                            None => return Err("unclosed quote".into()),
                        },
                        Some(x) => cur.push(x),
                        None => return Err("unclosed quote".into()),
                    }
                }
            }
            '\\' => {
                in_word = true;
                if let Some(n) = chars.next() {
                    cur.push(n);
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

/// What a reply did to the map.
#[derive(Debug, Default, PartialEq)]
pub struct Applied {
    pub say: Vec<String>,
    /// Nodes added or changed, for review.
    pub touched: Vec<NodeId>,
    pub added: usize,
    pub changed: usize,
    pub removed: usize,
    /// Lines that could not be applied, with the reason.
    pub skipped: Vec<String>,
}

impl Applied {
    pub fn edits(&self) -> usize {
        self.added + self.changed + self.removed
    }
}

/// Apply a reply to `doc`. Lines that don't parse or name unknown nodes are
/// skipped (and reported); the rest still apply.
pub fn apply(doc: &mut Doc, reply: &str) -> Applied {
    let ids = short_ids(doc);
    let by_short: HashMap<String, NodeId> = ids.iter().map(|(id, s)| (s.clone(), *id)).collect();
    let mut out = Applied::default();
    let mut last: Option<NodeId> = None;
    for raw in reply.lines() {
        let line = raw.trim().trim_start_matches(['-', '*', '•']).trim();
        if line.is_empty() || line.starts_with("```") || line.starts_with('#') {
            continue;
        }
        if let Some(text) = line.strip_prefix("say ").or_else(|| (line == "say").then_some("")) {
            let t = text.trim().trim_matches('"').to_string();
            if !t.is_empty() {
                out.say.push(t);
            }
            continue;
        }
        if let Err(e) = apply_line(doc, &by_short, &mut last, line, &mut out) {
            out.skipped.push(format!("{line}  ({e})"));
        }
    }
    out.touched.retain(|id| doc.contains(*id));
    out.touched.dedup();
    out
}

fn resolve(doc: &Doc, ids: &HashMap<String, NodeId>, s: &str, last: &Option<NodeId>) -> Result<NodeId, String> {
    let s = s.trim_end_matches([',', ':']);
    if s == "$" {
        return last.ok_or_else(|| "$ before anything was added".to_string());
    }
    if s == "root" {
        return Ok(doc.root);
    }
    if let Some(id) = ids.get(s).filter(|id| doc.contains(**id)) {
        return Ok(*id);
    }
    // A longer or shorter prefix of a stored id.
    let hits: Vec<NodeId> = doc
        .preorder()
        .into_iter()
        .filter(|id| {
            let u = &doc.get(*id).uid;
            s.len() >= 3 && (u.starts_with(s) || s.starts_with(u.as_str()))
        })
        .collect();
    match hits.as_slice() {
        [one] => Ok(*one),
        [] => Err(format!("no node {s}")),
        _ => Err(format!("{s} is ambiguous")),
    }
}

fn apply_line(doc: &mut Doc, ids: &HashMap<String, NodeId>, last: &mut Option<NodeId>, line: &str, out: &mut Applied) -> Result<(), String> {
    let words = split_words(line)?;
    let (cmd, args) = words.split_first().ok_or("empty")?;
    // Positionals, plus flags that take a value.
    let mut pos: Vec<String> = vec![];
    let mut flags: Vec<(String, String)> = vec![];
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if matches!(a.as_str(), "-t" | "-n" | "-f" | "--at") {
            let v = args.get(i + 1).ok_or(format!("{a} needs a value"))?;
            flags.push((a.clone(), v.clone()));
            i += 2;
        } else if a == "--before" {
            flags.push((a.clone(), String::new()));
            i += 1;
        } else {
            pos.push(a.clone());
            i += 1;
        }
    }
    let flag = |f: &str| flags.iter().rev().find(|(k, _)| k == f).map(|(_, v)| v.clone());
    let set_opts = |doc: &mut Doc, id: NodeId| -> Result<(), String> {
        if let Some(t) = flag("-t") {
            doc.get_mut(id).text = t;
        }
        if let Some(n) = flag("-n") {
            doc.get_mut(id).note = n.replace("\\n", "\n");
        }
        for (k, v) in flags.iter().filter(|(k, _)| k == "-f") {
            let _ = k;
            let (name, value) = v.split_once('=').ok_or(format!("-f wants name=value, got {v}"))?;
            doc.set_field(id, name.trim(), value);
        }
        Ok(())
    };
    match cmd.as_str() {
        "add" => {
            let parent = resolve(doc, ids, pos.first().ok_or("add needs a parent")?, last)?;
            let text = pos[1..].join(" ");
            if text.trim().is_empty() {
                return Err("add needs text".into());
            }
            let id = doc.add_child(parent, &text);
            if let Some(at) = flag("--at").and_then(|a| a.parse::<usize>().ok()) {
                doc.reparent(id, parent, Some(at));
            }
            set_opts(doc, id)?;
            doc.get_mut(id).ai = true;
            *last = Some(id);
            out.added += 1;
            out.touched.push(id);
        }
        "sib" => {
            let of = resolve(doc, ids, pos.first().ok_or("sib needs an id")?, last)?;
            let text = pos[1..].join(" ");
            if text.trim().is_empty() {
                return Err("sib needs text".into());
            }
            let id = doc.add_sibling(of, &text, flag("--before").is_none());
            set_opts(doc, id)?;
            doc.get_mut(id).ai = true;
            *last = Some(id);
            out.added += 1;
            out.touched.push(id);
        }
        "edit" => {
            let id = resolve(doc, ids, pos.first().ok_or("edit needs an id")?, last)?;
            set_opts(doc, id)?;
            out.changed += 1;
            out.touched.push(id);
        }
        "mv" => {
            let id = resolve(doc, ids, pos.first().ok_or("mv needs an id")?, last)?;
            let parent = resolve(doc, ids, pos.get(1).ok_or("mv needs a parent")?, last)?;
            let at = flag("--at").and_then(|a| a.parse::<usize>().ok());
            if doc.is_root(id) || !doc.reparent(id, parent, at) {
                return Err("can't move there".into());
            }
            out.changed += 1;
            out.touched.push(id);
        }
        "rm" => {
            for s in &pos {
                let id = resolve(doc, ids, s, last)?;
                if doc.is_root(id) {
                    return Err("the root stays".into());
                }
                out.removed += 1 + doc.descendant_count(id);
                doc.delete(id);
            }
        }
        "link" => {
            let a = resolve(doc, ids, pos.first().ok_or("link needs two ids")?, last)?;
            let b = resolve(doc, ids, pos.get(1).ok_or("link needs two ids")?, last)?;
            if a == b {
                return Err("a node can't link to itself".into());
            }
            doc.toggle_link(a, b);
            out.changed += 1;
        }
        other => return Err(format!("unknown command {other}")),
    }
    Ok(())
}

// ---- running a request -------------------------------------------------------------

/// A request in flight.
pub struct Job {
    rx: Receiver<Result<String, String>>,
    child: Arc<Mutex<Option<std::process::Child>>>,
    pub started: Instant,
    pub question: String,
}

impl Job {
    /// The reply, once it has arrived.
    pub fn poll(&self) -> Option<Result<String, String>> {
        self.rx.try_recv().ok()
    }
    pub fn cancel(&self) {
        if let Some(c) = self.child.lock().ok().and_then(|mut c| c.take()) {
            let mut c = c;
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// Where `claude` is: the setting, then PATH, then the usual install places
/// (apps opened from Finder get a short PATH).
pub fn find_claude(setting: Option<&str>) -> Option<std::path::PathBuf> {
    if let Some(p) = setting.filter(|p| !p.trim().is_empty()) {
        return Some(crate::app::expand_path(p));
    }
    let home = crate::doc::home_dir().unwrap_or_default();
    // Windows: the native installer makes claude.exe; npm makes claude.cmd.
    let names: &[&str] = if cfg!(windows) { &["claude.exe", "claude.cmd"] } else { &["claude"] };
    let mut places: Vec<std::path::PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).flat_map(|d| names.iter().map(move |n| d.join(n))).collect()).unwrap_or_default();
    if cfg!(windows) {
        places.push(home.join(".local/bin/claude.exe"));
        if let Some(a) = std::env::var_os("APPDATA") {
            places.push(std::path::PathBuf::from(a).join("npm/claude.cmd"));
        }
    }
    places.extend([
        home.join(".local/bin/claude"),
        home.join(".claude/local/claude"),
        "/opt/homebrew/bin/claude".into(),
        "/usr/local/bin/claude".into(),
        home.join(".npm-global/bin/claude"),
        home.join(".bun/bin/claude"),
    ]);
    places.into_iter().find(|p| p.is_file())
}

/// Start asking. Runs on a background thread; poll the job for the reply.
pub fn ask(settings: &Settings, system: &str, user: String, question: &str) -> Result<Job, String> {
    let (cmd, stdin_data) = match settings.via {
        Via::Code => {
            let exe = find_claude(settings.claude_path.as_deref())
                .ok_or("Claude Code isn't installed or can't be found. Install it, or set its path with :claude path /path/to/claude")?;
            // An empty folder, so no project's CLAUDE.md, hooks or MCP servers load.
            let dir = std::env::temp_dir().join("mind-claude");
            let _ = std::fs::create_dir_all(&dir);
            // The system prompt goes in a file: it has newlines, and Windows won't
            // pass those as arguments to claude.cmd (the npm install).
            let prompt = dir.join(format!("system-{}.txt", std::process::id()));
            std::fs::write(&prompt, system).map_err(|e| format!("could not write the system prompt: {e}"))?;
            let mut c = Command::new(exe);
            c.args(["-p", "--output-format", "json", "--no-session-persistence", "--tools", "", "--system-prompt-file"]);
            c.arg(&prompt);
            if let Some(m) = &settings.model {
                c.args(["--model", m]);
            }
            // Use the logged-in Claude plan, never an API key from the environment.
            c.env_remove("ANTHROPIC_API_KEY");
            c.current_dir(dir);
            (c, user)
        }
        Via::Api => {
            let key = api_key().ok_or(if cfg!(target_os = "macos") {
                "No Claude API key in the Keychain. Add one in Terminal: security add-generic-password -s mind -a anthropic-api-key -w"
            } else {
                "No Claude API key. Set the MIND_ANTHROPIC_API_KEY environment variable to your key."
            })?;
            let body = serde_json::json!({
                "model": settings.model.clone().unwrap_or_else(|| API_DEFAULT_MODEL.to_string()),
                "max_tokens": 2048,
                "system": system,
                "messages": [{ "role": "user", "content": user }],
            });
            let mut c = Command::new("curl");
            // Headers come from stdin (-H @-) so the key never appears in the process list.
            c.args(["-sS", "--max-time", "170", "https://api.anthropic.com/v1/messages", "-H", "@-", "--data-binary", &body.to_string()]);
            (c, format!("x-api-key: {key}\nanthropic-version: 2023-06-01\ncontent-type: application/json\n"))
        }
    };
    let mut cmd = cmd;
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("could not start: {e}"))?;
    let mut stdin = child.stdin.take().ok_or("no stdin")?;
    let mut stdout = child.stdout.take().ok_or("no stdout")?;
    let mut stderr = child.stderr.take().ok_or("no stderr")?;
    let child = Arc::new(Mutex::new(Some(child)));
    let (tx, rx) = channel();
    let via = settings.via;
    let holder = child.clone();
    std::thread::spawn(move || {
        let _ = stdin.write_all(stdin_data.as_bytes());
        drop(stdin);
        let err_reader = std::thread::spawn(move || {
            let mut e = String::new();
            let _ = stderr.read_to_string(&mut e);
            e
        });
        let mut out = String::new();
        let _ = stdout.read_to_string(&mut out);
        let err = err_reader.join().unwrap_or_default();
        let status = holder.lock().ok().and_then(|mut c| c.take()).and_then(|mut c| c.wait().ok());
        let result = match status {
            None => Err("cancelled".to_string()),
            Some(s) => match via {
                Via::Code => parse_code_reply(&out, &err, s.success()),
                Via::Api => parse_api_reply(&out, &err),
            },
        };
        let _ = tx.send(result);
    });
    // A watchdog: give up after the timeout.
    let watch = child.clone();
    std::thread::spawn(move || {
        std::thread::sleep(TIMEOUT);
        if let Some(mut c) = watch.lock().ok().and_then(|mut c| c.take()) {
            let _ = c.kill();
            let _ = c.wait();
        }
    });
    Ok(Job { rx, child, started: Instant::now(), question: question.to_string() })
}

fn api_key() -> Option<String> {
    if !cfg!(target_os = "macos") {
        return std::env::var("MIND_ANTHROPIC_API_KEY").ok().map(|k| k.trim().to_string()).filter(|k| !k.is_empty());
    }
    let out = Command::new("security").args(["find-generic-password", "-s", "mind", "-a", "anthropic-api-key", "-w"]).output().ok()?;
    let k = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (out.status.success() && !k.is_empty()).then_some(k)
}

/// `claude -p --output-format json` prints one JSON object with `result` and `is_error`.
pub fn parse_code_reply(out: &str, err: &str, ok: bool) -> Result<String, String> {
    let v: Option<serde_json::Value> = out.lines().rev().find_map(|l| serde_json::from_str(l.trim()).ok()).or_else(|| serde_json::from_str(out.trim()).ok());
    match v {
        Some(v) => {
            let text = v.get("result").and_then(|r| r.as_str()).unwrap_or("").to_string();
            if v.get("is_error").and_then(|e| e.as_bool()).unwrap_or(false) || !ok {
                Err(if text.is_empty() { first_line(err).unwrap_or("Claude Code reported an error").to_string() } else { text })
            } else {
                Ok(text)
            }
        }
        None if ok && !out.trim().is_empty() => Ok(out.to_string()),
        None => Err(first_line(err).or_else(|| first_line(out)).unwrap_or("Claude Code exited without a reply").to_string()),
    }
}

/// Messages API response: text blocks in `content`, or an `error`.
pub fn parse_api_reply(out: &str, err: &str) -> Result<String, String> {
    let v: serde_json::Value = serde_json::from_str(out.trim()).map_err(|_| first_line(err).or_else(|| first_line(out)).unwrap_or("no reply from the Claude API").to_string())?;
    if let Some(e) = v.get("error") {
        return Err(e.get("message").and_then(|m| m.as_str()).unwrap_or("Claude API error").to_string());
    }
    let text: Vec<&str> = v.get("content").and_then(|c| c.as_array()).map(|a| a.iter().filter_map(|b| b.get("text").and_then(|t| t.as_str())).collect()).unwrap_or_default();
    if text.is_empty() {
        Err("the Claude API reply had no text".into())
    } else {
        Ok(text.join("\n"))
    }
}

fn first_line(s: &str) -> Option<&str> {
    s.lines().map(str::trim).find(|l| !l.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::tests::sample;

    fn short(d: &Doc, id: NodeId) -> String {
        short_ids(d)[&id].clone()
    }

    #[test]
    fn context_has_path_branch_and_request() {
        let d = sample();
        let b = d.get(d.root).children[1];
        let m = user_message(&d, b, " What is missing? ");
        assert!(m.contains(&format!("{} Root > {} Navigation", short(&d, d.root), short(&d, b))));
        assert!(m.contains("Selected branch:\n") && m.contains("Navigation item 2"));
        assert!(m.contains("Navigation …4"), "top of the map is cut at one level:\n{m}");
        assert!(m.ends_with("Request: What is missing?\n"));
    }

    #[test]
    fn replies_apply_in_order_and_mark_new_nodes() {
        let mut d = sample();
        let b = d.get(d.root).children[0];
        let gone = d.get(b).children[2];
        let (sb, sg) = (short(&d, b), short(&d, gone));
        let reply = format!(
            "```\nsay Here are a few ideas.\nadd {sb} \"Keyboard macros\" -n \"Record and replay\"\nadd $ Recording\n- sib {sb} Plugins --before\nedit {sb} -f Status=Doing\nrm {sg}\nadd nope Lost\nfrobnicate x\n```"
        );
        let r = apply(&mut d, &reply);
        assert_eq!(r.say, vec!["Here are a few ideas."]);
        assert_eq!((r.added, r.changed, r.removed), (3, 1, 1));
        assert_eq!(r.skipped.len(), 2, "{:?}", r.skipped);
        let km = d.get(b).children.iter().copied().find(|c| d.get(*c).text == "Keyboard macros").unwrap();
        assert!(d.get(km).ai && d.get(km).note == "Record and replay");
        assert_eq!(d.get(d.get(km).children[0]).text, "Recording", "$ is the last node added");
        assert_eq!(d.get(d.get(d.root).children[0]).text, "Plugins", "sib --before");
        assert_eq!(d.get(b).fields["Status"], "Doing");
        assert!(!d.contains(gone));
        assert!(!d.get(b).ai, "edited nodes keep their author");
        // Round trip: the mark is saved.
        let e = Doc::from_json(&d.to_json()).unwrap();
        assert!(e.preorder().into_iter().any(|id| e.get(id).ai));
    }

    #[test]
    fn reply_parsers() {
        assert_eq!(parse_code_reply(r#"{"type":"result","is_error":false,"result":"say hi"}"#, "", true), Ok("say hi".into()));
        assert_eq!(parse_code_reply(r#"{"type":"result","is_error":true,"result":"Not logged in"}"#, "", false), Err("Not logged in".into()));
        assert_eq!(parse_code_reply("", "error: unknown option\n", false), Err("error: unknown option".into()));
        assert_eq!(parse_api_reply(r#"{"content":[{"type":"text","text":"add root X"}]}"#, ""), Ok("add root X".into()));
        assert_eq!(parse_api_reply(r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#, ""), Err("invalid x-api-key".into()));
        assert_eq!(split_words("add a1 “Smart quotes” -n 'x y'").unwrap(), vec!["add", "a1", "Smart quotes", "-n", "x y"]);
    }

    #[test]
    #[cfg(unix)] // the stand-in is a shell script; Windows can't exec it
    fn claude_code_round_trip_with_a_stand_in() {
        // A fake `claude` that checks its arguments and environment, then replies.
        let dir = std::env::temp_dir().join(format!("mind-ai-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let fake = dir.join("claude");
        std::fs::write(
            &fake,
            "#!/bin/sh\n\
             [ -n \"$ANTHROPIC_API_KEY\" ] && { echo '{\"is_error\":true,\"result\":\"api key leaked\"}'; exit 1; }\n\
             case \"$*\" in *'-p --output-format json --no-session-persistence --tools  --system-prompt-file '*) ;; *) echo \"{\\\"is_error\\\":true,\\\"result\\\":\\\"bad args: $*\\\"}\"; exit 1;; esac\n\
             input=$(cat)\n\
             case \"$input\" in *'Request: more please'*) printf '%s\\n' '{\"type\":\"result\",\"is_error\":false,\"result\":\"say ok\\nadd root \\\"From Claude\\\"\"}';; *) echo '{\"is_error\":true,\"result\":\"no request\"}';; esac\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        std::env::set_var("ANTHROPIC_API_KEY", "sk-should-not-be-used");
        let mut d = sample();
        let s = Settings { via: Via::Code, model: None, claude_path: Some(fake.to_string_lossy().into()) };
        let job = ask(&s, SYSTEM, user_message(&d, d.root, "more please"), "more please").unwrap();
        let reply = loop {
            if let Some(r) = job.poll() {
                break r;
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        let reply = reply.unwrap();
        let r = apply(&mut d, &reply);
        assert_eq!(r.say, vec!["ok"]);
        assert_eq!(r.added, 1);
        assert!(d.get(d.root).children.iter().any(|c| d.get(*c).text == "From Claude"));
        std::fs::remove_dir_all(dir).ok();
    }
}
