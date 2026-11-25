//! Fuzzy matching (node titles, command names) and full-text search
//! (titles and notes).

use crate::doc::{Doc, NodeId};

/// A fuzzy match: higher score is better; `indices` are char positions in the
/// candidate that matched, for highlighting.
#[derive(Clone, Debug, PartialEq)]
pub struct Fuzzy {
    pub score: i32,
    pub indices: Vec<usize>,
}

/// Subsequence match, case-insensitive. Rewards consecutive runs, matches at
/// word starts and at the very start, and penalises gaps. Returns the best
/// alignment found by a small dynamic program.
pub fn fuzzy(query: &str, candidate: &str) -> Option<Fuzzy> {
    let q: Vec<char> = query.chars().filter(|c| !c.is_whitespace()).flat_map(|c| c.to_lowercase()).collect();
    if q.is_empty() {
        return Some(Fuzzy { score: 0, indices: vec![] });
    }
    let orig: Vec<char> = candidate.chars().collect();
    let c: Vec<char> = orig.iter().map(|ch| ch.to_lowercase().next().unwrap_or(*ch)).collect();
    let n = c.len();
    let m = q.len();
    if m > n {
        return None;
    }
    let word_start = |i: usize| -> bool {
        if i == 0 {
            return true;
        }
        let p = orig[i - 1];
        let cur = orig[i];
        !p.is_alphanumeric() || (p.is_lowercase() && cur.is_uppercase())
    };
    const NEG: i32 = i32::MIN / 4;
    // best[i][j]: best score with q[..=i] matched and q[i] at c[j]
    let mut best = vec![vec![NEG; n]; m];
    let mut from = vec![vec![usize::MAX; n]; m];
    for i in 0..m {
        for j in i..n {
            if c[j] != q[i] {
                continue;
            }
            let mut bonus = 16;
            if word_start(j) {
                bonus += 24;
            }
            if j == 0 {
                bonus += 16;
            }
            if i == 0 {
                best[i][j] = bonus - (j as i32);
                continue;
            }
            let mut b = NEG;
            let mut bf = usize::MAX;
            for k in (i - 1)..j {
                if best[i - 1][k] == NEG {
                    continue;
                }
                let gap = (j - k - 1) as i32;
                let s = best[i - 1][k] + if gap == 0 { 20 } else { -(3 + gap.min(20)) };
                if s > b {
                    b = s;
                    bf = k;
                }
            }
            if b > NEG {
                best[i][j] = b + bonus;
                from[i][j] = bf;
            }
        }
    }
    let (mut j, mut score) = (usize::MAX, NEG);
    for (k, s) in best[m - 1].iter().enumerate() {
        if *s > score {
            score = *s;
            j = k;
        }
    }
    if score == NEG {
        return None;
    }
    let mut indices = vec![0; m];
    for i in (0..m).rev() {
        indices[i] = j;
        j = from[i][j];
    }
    // Prefer shorter candidates when everything else is equal.
    score -= (n as i32) / 8;
    Some(Fuzzy { score, indices })
}

#[derive(Clone, Debug, PartialEq)]
pub struct NodeHit {
    pub id: NodeId,
    pub score: i32,
    /// Highlight ranges in the node title, as char indices.
    pub title_marks: Vec<usize>,
    /// For full-text hits in the note: the snippet shown and char ranges to mark.
    pub snippet: Option<(String, Vec<(usize, usize)>)>,
}

/// Fuzzy search over node titles. Best first, ties in document order.
pub fn find_nodes(doc: &Doc, query: &str, limit: usize) -> Vec<NodeHit> {
    let mut hits: Vec<(usize, NodeHit)> = doc
        .preorder()
        .into_iter()
        .enumerate()
        .filter_map(|(order, id)| {
            let f = fuzzy(query, &doc.get(id).text)?;
            Some((order, NodeHit { id, score: f.score, title_marks: f.indices, snippet: None }))
        })
        .collect();
    hits.sort_by(|a, b| b.1.score.cmp(&a.1.score).then(a.0.cmp(&b.0)));
    hits.into_iter().take(limit).map(|(_, h)| h).collect()
}

/// Full-text search over titles and notes. Every whitespace-separated term
/// must appear (case-insensitive substring) in the title or the note. Title
/// hits rank above note-only hits; results otherwise stay in document order.
pub fn full_text(doc: &Doc, query: &str, limit: usize) -> Vec<NodeHit> {
    let terms: Vec<String> = query.split_whitespace().map(|t| t.to_lowercase()).collect();
    if terms.is_empty() {
        return vec![];
    }
    let mut out = vec![];
    for id in doc.preorder() {
        let n = doc.get(id);
        let title_l = n.text.to_lowercase();
        // Field values are searched along with the note.
        let mut note_l = n.note.to_lowercase();
        for v in n.fields.values() {
            note_l.push('\n');
            note_l.push_str(&v.to_lowercase());
        }
        if !terms.iter().all(|t| title_l.contains(t.as_str()) || note_l.contains(t.as_str())) {
            continue;
        }
        let title_marks = char_marks(&n.text, &terms);
        let in_title = terms.iter().filter(|t| title_l.contains(t.as_str())).count() as i32;
        let snippet = if terms.iter().any(|t| n.note.to_lowercase().contains(t.as_str())) {
            Some(snippet(&n.note, &terms, 72))
        } else if !terms.iter().all(|t| title_l.contains(t.as_str())) {
            let f: Vec<String> = n.fields.iter().map(|(k, v)| format!("{k}: {v}")).collect();
            let text = f.join(" · ");
            Some(snippet(&text, &terms, 72))
        } else {
            None
        };
        out.push(NodeHit { id, score: in_title, title_marks, snippet });
        if out.len() >= 500 {
            break;
        }
    }
    out.sort_by(|a, b| b.score.cmp(&a.score));
    out.truncate(limit);
    out
}

/// Char indices of every term occurrence in `text`.
fn char_marks(text: &str, terms: &[String]) -> Vec<usize> {
    let mut marks = vec![];
    for (s, e) in term_ranges(text, terms) {
        marks.extend(s..e);
    }
    marks.sort();
    marks.dedup();
    marks
}

/// Char ranges `[start, end)` of each term occurrence (case-insensitive).
pub fn term_ranges(text: &str, terms: &[String]) -> Vec<(usize, usize)> {
    let lower: Vec<char> = text.chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect();
    let mut out = vec![];
    for t in terms {
        let tc: Vec<char> = t.chars().collect();
        if tc.is_empty() || tc.len() > lower.len() {
            continue;
        }
        let mut i = 0;
        while i + tc.len() <= lower.len() {
            if lower[i..i + tc.len()] == tc[..] {
                out.push((i, i + tc.len()));
                i += tc.len();
            } else {
                i += 1;
            }
        }
    }
    out.sort();
    out
}

/// A one-line excerpt of `note` around the first term hit, with ranges to mark.
fn snippet(note: &str, terms: &[String], width: usize) -> (String, Vec<(usize, usize)>) {
    let flat: String = note.split_whitespace().collect::<Vec<_>>().join(" ");
    let chars: Vec<char> = flat.chars().collect();
    let first = term_ranges(&flat, terms).first().map(|r| r.0).unwrap_or(0);
    let start = first.saturating_sub(width / 3);
    let end = (start + width).min(chars.len());
    let mut s: String = chars[start..end].iter().collect();
    let mut shift = 0;
    if start > 0 {
        s = format!("…{s}");
        shift = 1;
    }
    if end < chars.len() {
        s.push('…');
    }
    let ranges = term_ranges(&s, terms).into_iter().filter(|(a, _)| *a >= shift).collect();
    let _ = shift;
    (s, ranges)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy_basics() {
        assert!(fuzzy("xyz", "Export").is_none());
        let f = fuzzy("exp", "Export as Markdown").unwrap();
        assert_eq!(f.indices, vec![0, 1, 2]);
        // word-start match beats a scattered one
        let a = fuzzy("em", "Export markdown").unwrap().score;
        let b = fuzzy("em", "lemon tree").unwrap().score;
        assert!(a > b, "{a} vs {b}");
        // case-insensitive, unicode-safe
        assert!(fuzzy("ÉT", "été").is_some());
    }

    #[test]
    fn fuzzy_prefers_consecutive() {
        let a = fuzzy("auto", "Autosave when idle").unwrap().score;
        let b = fuzzy("auto", "A unique tool order").unwrap().score;
        assert!(a > b);
    }

    #[test]
    fn find_nodes_ranks() {
        let mut d = Doc::new("Mindmap");
        let s = d.add_child(d.root, "Storage");
        d.add_child(s, "Autosave when idle");
        d.add_child(d.root, "Save button colour");
        let hits = find_nodes(&d, "sav", 10);
        assert_eq!(d.get(hits[0].id).text, "Save button colour");
        assert_eq!(hits.len(), 2);
    }

    #[test]
    fn full_text_titles_and_notes() {
        let mut d = Doc::new("Root");
        let a = d.add_child(d.root, "Storage");
        d.get_mut(a).note = "Write to a temp file first, then rename over the original so a crash never leaves half a map.".into();
        let b = d.add_child(d.root, "Rename in place");
        let hits = full_text(&d, "rename", 10);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].id, b, "title hit ranks first");
        let (snip, marks) = hits[1].snippet.clone().unwrap();
        let (s, e) = marks[0];
        let marked: String = snip.chars().skip(s).take(e - s).collect();
        assert_eq!(marked.to_lowercase(), "rename");
        // all terms required
        assert_eq!(full_text(&d, "rename crash", 10).len(), 1);
        // field values are searchable and shown as the snippet
        d.set_field(b, "Owner", "Priya");
        let hits = full_text(&d, "priya", 10);
        assert_eq!(hits.len(), 1);
        assert!(hits[0].snippet.as_ref().unwrap().0.contains("Owner: Priya"));
        assert!(full_text(&d, "   ", 10).is_empty());
    }
}
