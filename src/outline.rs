//! Outline exports for word processors: plain text, RTF and Word (.docx).
//!
//! All three read the tree the same way as the Document map type: the root
//! is the title, top-level nodes are headings, their children sub-headings,
//! and anything deeper is a bulleted list. Notes become paragraphs under
//! their node, fields a short "(name: value)" tail. Pages, TextEdit, Word,
//! Google Docs and LibreOffice open both RTF and .docx.

use crate::doc::{Doc, NodeId};

/// Fields as " (name: value, …)", columns first, or "".
fn fields_tail(doc: &Doc, id: NodeId) -> String {
    let f = &doc.get(id).fields;
    if f.is_empty() {
        return String::new();
    }
    let mut parts: Vec<String> = doc.columns.iter().filter_map(|c| f.get(c).map(|v| format!("{c}: {v}"))).collect();
    parts.extend(f.iter().filter(|(k, _)| !doc.columns.contains(k)).map(|(k, v)| format!("{k}: {v}")));
    format!(" ({})", parts.join(", "))
}

/// Every node below the root in document order, with its depth (1 = top level).
fn walk(doc: &Doc) -> Vec<(NodeId, usize)> {
    fn go(doc: &Doc, id: NodeId, d: usize, out: &mut Vec<(NodeId, usize)>) {
        out.push((id, d));
        for c in &doc.get(id).children {
            go(doc, *c, d + 1, out);
        }
    }
    let mut out = vec![];
    for c in &doc.get(doc.root).children {
        go(doc, *c, 1, &mut out);
    }
    out
}

// ---- plain text ---------------------------------------------------------------

/// Title, a blank line, then the tree indented two spaces per level.
/// Notes sit under their node as "> " lines, so they don't read as children.
pub fn to_text(doc: &Doc) -> String {
    let root = doc.get(doc.root);
    let mut out = format!("{}{}\n", root.text, fields_tail(doc, doc.root));
    for line in root.note.lines() {
        out.push_str(line);
        out.push('\n');
    }
    out.push('\n');
    for (id, d) in walk(doc) {
        let n = doc.get(id);
        let pad = "  ".repeat(d - 1);
        let lines: Vec<&str> = n.text.split('\n').collect();
        for (i, line) in lines.iter().enumerate() {
            out.push_str(&format!("{pad}{line}"));
            if i + 1 == lines.len() {
                out.push_str(&fields_tail(doc, id));
            }
            out.push('\n');
        }
        for line in n.note.lines() {
            out.push_str(&format!("{pad}  > {line}\n"));
        }
    }
    out
}

// ---- RTF ------------------------------------------------------------------------

fn rtf_esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            '\n' => out.push_str("\\line "),
            c if (c as u32) < 0x80 => out.push(c),
            c => {
                // RTF wants signed 16-bit code units, each with a fallback character.
                let mut buf = [0u16; 2];
                for u in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{}?", *u as i16));
                }
            }
        }
    }
    out
}

/// Title, headings, bullets and note paragraphs as RTF (opens in Pages, TextEdit and Word).
pub fn to_rtf(doc: &Doc) -> String {
    // Sizes are in half-points.
    let mut out = String::from("{\\rtf1\\ansi\\ansicpg1252\\deff0\\uc1{\\fonttbl{\\f0\\fswiss Helvetica Neue;}}\n{\\colortbl;\\red90\\green90\\blue90;}\n\\f0\\fs24\n");
    let para = |out: &mut String, fmt: &str, text: &str| {
        out.push_str(&format!("\\pard\\plain\\f0{fmt} {}\\par\n", rtf_esc(text)));
    };
    let root = doc.get(doc.root);
    para(&mut out, "\\fs48\\b\\sa240", &format!("{}{}", root.text, fields_tail(doc, doc.root)));
    for line in root.note.lines() {
        para(&mut out, "\\fs24\\sa120", line);
    }
    for (id, d) in walk(doc) {
        let n = doc.get(id);
        let text = format!("{}{}", n.text, fields_tail(doc, id));
        let indent = 360 * d.saturating_sub(2) as i32; // twips
        match d {
            1 => para(&mut out, "\\fs34\\b\\sb320\\sa120\\keepn", &text),
            2 => para(&mut out, "\\fs28\\b\\sb200\\sa80\\keepn", &text),
            _ => para(&mut out, &format!("\\fs24\\li{}\\fi-240\\sa60", indent + 240), &format!("\u{2022}\t{text}")),
        }
        for line in n.note.lines() {
            let li = if d <= 2 { 0 } else { indent + 240 };
            para(&mut out, &format!("\\fs24\\li{li}\\sa120\\cf1"), line);
        }
    }
    out.push_str("}\n");
    out
}

// ---- Word (.docx) ---------------------------------------------------------------

fn xml_esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Runs for `text`, with line breaks inside a node kept as <w:br/>.
fn runs(text: &str, extra: &str) -> String {
    let mut out = String::new();
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 {
            out.push_str(&format!("<w:r>{extra}<w:br/></w:r>"));
        }
        out.push_str(&format!("<w:r>{extra}<w:t xml:space=\"preserve\">{}</w:t></w:r>", xml_esc(line)));
    }
    out
}

fn paragraph(style: &str, list_level: Option<usize>, body: &str) -> String {
    let num = list_level.map(|l| format!("<w:numPr><w:ilvl w:val=\"{l}\"/><w:numId w:val=\"1\"/></w:numPr>")).unwrap_or_default();
    format!("<w:p><w:pPr><w:pStyle w:val=\"{style}\"/>{num}</w:pPr>{body}</w:p>")
}

fn document_xml(doc: &Doc) -> String {
    let mut body = String::new();
    let root = doc.get(doc.root);
    body.push_str(&paragraph("Title", None, &format!("{}{}", runs(&root.text, ""), runs_tail(doc, doc.root))));
    for line in root.note.lines() {
        body.push_str(&paragraph("Normal", None, &runs(line, "")));
    }
    for (id, d) in walk(doc) {
        let n = doc.get(id);
        let text = format!("{}{}", runs(&n.text, ""), runs_tail(doc, id));
        let (style, level) = match d {
            1 => ("Heading1", None),
            2 => ("Heading2", None),
            _ => ("ListParagraph", Some((d - 3).min(8))),
        };
        body.push_str(&paragraph(style, level, &text));
        let note_style = if d <= 2 { "Normal" } else { "NoteInList" };
        for line in n.note.lines() {
            let p = paragraph(note_style, None, &runs(line, ""));
            // Notes under bullets line up with the bullet's text.
            let p = if d > 2 { p.replace("</w:pPr>", &format!("<w:ind w:left=\"{}\"/></w:pPr>", 720 + 360 * (d - 3).min(8))) } else { p };
            body.push_str(&p);
        }
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{body}\
<w:sectPr><w:pgSz w:w=\"12240\" w:h=\"15840\"/><w:pgMar w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" w:left=\"1440\" w:header=\"720\" w:footer=\"720\" w:gutter=\"0\"/></w:sectPr>\
</w:body></w:document>"
    )
}

/// The fields tail as a muted run.
fn runs_tail(doc: &Doc, id: NodeId) -> String {
    let t = fields_tail(doc, id);
    if t.is_empty() {
        String::new()
    } else {
        runs(&t, "<w:rPr><w:color w:val=\"6B6B6B\"/></w:rPr>")
    }
}

const STYLES_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
<w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:eastAsia="Calibri" w:cs="Calibri"/><w:sz w:val="24"/><w:szCs w:val="24"/><w:lang w:val="en-US"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="120" w:line="276" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults>
<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style>
<w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:spacing w:after="240"/></w:pPr><w:rPr><w:b/><w:sz w:val="48"/><w:szCs w:val="48"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="320" w:after="120"/><w:outlineLvl w:val="0"/></w:pPr><w:rPr><w:b/><w:sz w:val="34"/><w:szCs w:val="34"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="200" w:after="80"/><w:outlineLvl w:val="1"/></w:pPr><w:rPr><w:b/><w:sz w:val="28"/><w:szCs w:val="28"/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="ListParagraph"><w:name w:val="List Paragraph"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:spacing w:after="60"/><w:contextualSpacing/></w:pPr></w:style>
<w:style w:type="paragraph" w:styleId="NoteInList"><w:name w:val="Note in List"/><w:basedOn w:val="Normal"/><w:rPr><w:color w:val="595959"/></w:rPr></w:style>
</w:styles>"#;

fn numbering_xml() -> String {
    let bullets = ["\u{2022}", "\u{25E6}", "\u{25AA}"];
    let levels: String = (0..9)
        .map(|l| {
            format!(
                "<w:lvl w:ilvl=\"{l}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"bullet\"/><w:lvlText w:val=\"{}\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"{}\" w:hanging=\"360\"/></w:pPr></w:lvl>",
                bullets[l % 3],
                720 + 360 * l
            )
        })
        .collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<w:numbering xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\
<w:abstractNum w:abstractNumId=\"0\"><w:multiLevelType w:val=\"hybridMultilevel\"/>{levels}</w:abstractNum>\
<w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num></w:numbering>"
    )
}

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/></Types>"#;

const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#;

const DOC_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/></Relationships>"#;

fn core_xml(doc: &Doc) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:title>{}</dc:title><dc:creator>mind</dc:creator></cp:coreProperties>",
        xml_esc(&doc.get(doc.root).text.replace('\n', " "))
    )
}

/// The map as a Word document: Title, Heading 1, Heading 2, then bullets.
pub fn to_docx(doc: &Doc) -> Vec<u8> {
    zip(&[
        ("[Content_Types].xml", CONTENT_TYPES.as_bytes().to_vec()),
        ("_rels/.rels", ROOT_RELS.as_bytes().to_vec()),
        ("docProps/core.xml", core_xml(doc).into_bytes()),
        ("word/document.xml", document_xml(doc).into_bytes()),
        ("word/styles.xml", STYLES_XML.as_bytes().to_vec()),
        ("word/numbering.xml", numbering_xml().into_bytes()),
        ("word/_rels/document.xml.rels", DOC_RELS.as_bytes().to_vec()),
    ])
}

// ---- a minimal zip writer (stored entries, no compression) ------------------------

fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (i, t) in table.iter_mut().enumerate() {
        let mut c = i as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
        *t = c;
    }
    let mut crc = 0xFFFF_FFFFu32;
    for b in data {
        crc = table[((crc ^ *b as u32) & 0xFF) as usize] ^ (crc >> 8);
    }
    crc ^ 0xFFFF_FFFF
}

fn zip(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    // 1980-01-01 00:00, the earliest zip date: output is the same for the same map.
    const DATE: u16 = 0x0021;
    let mut out = vec![];
    let mut central = vec![];
    for (name, data) in files {
        let crc = crc32(data);
        let offset = out.len() as u32;
        let header = |sig: u32, central: bool| {
            let mut h = vec![];
            h.extend_from_slice(&sig.to_le_bytes());
            if central {
                h.extend_from_slice(&20u16.to_le_bytes()); // made by
            }
            h.extend_from_slice(&20u16.to_le_bytes()); // needed to extract
            h.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 names
            h.extend_from_slice(&0u16.to_le_bytes()); // stored
            h.extend_from_slice(&0u16.to_le_bytes()); // time
            h.extend_from_slice(&DATE.to_le_bytes());
            h.extend_from_slice(&crc.to_le_bytes());
            h.extend_from_slice(&(data.len() as u32).to_le_bytes());
            h.extend_from_slice(&(data.len() as u32).to_le_bytes());
            h.extend_from_slice(&(name.len() as u16).to_le_bytes());
            h.extend_from_slice(&0u16.to_le_bytes()); // extra
            if central {
                h.extend_from_slice(&0u16.to_le_bytes()); // comment
                h.extend_from_slice(&0u16.to_le_bytes()); // disk
                h.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
                h.extend_from_slice(&0u32.to_le_bytes()); // external attrs
                h.extend_from_slice(&offset.to_le_bytes());
            }
            h.extend_from_slice(name.as_bytes());
            h
        };
        out.extend(header(0x0403_4b50, false));
        out.extend_from_slice(data);
        central.extend(header(0x0201_4b50, true));
    }
    let cd_offset = out.len() as u32;
    let cd_len = central.len() as u32;
    out.extend(central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&[0, 0, 0, 0]); // disk numbers
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&cd_len.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Doc {
        let mut d = Doc::new("Plan");
        d.get_mut(d.root).note = "Intro".into();
        let a = d.add_child(d.root, "Goals & <aims>");
        d.get_mut(a).note = "Why it matters".into();
        let b = d.add_child(a, "Fast");
        let c = d.add_child(b, "Under 1 s");
        d.get_mut(c).note = "Measured".into();
        d.set_field(c, "Status", "Doing");
        d.add_child(d.root, "Café — naïve");
        d
    }

    #[test]
    fn text_indents_and_keeps_notes() {
        let t = to_text(&sample());
        assert_eq!(t, "Plan\nIntro\n\nGoals & <aims>\n  > Why it matters\n  Fast\n    Under 1 s (Status: Doing)\n      > Measured\nCafé — naïve\n");
    }

    #[test]
    fn rtf_escapes_and_structures() {
        let r = to_rtf(&sample());
        assert!(r.starts_with("{\\rtf1") && r.ends_with("}\n"));
        assert!(r.contains("\\fs34\\b") && r.contains("Goals & <aims>"));
        assert!(r.contains("Caf\\u233?"), "non-ASCII as \\u escapes");
        assert!(r.contains("\\u8226?\tUnder 1 s (Status: Doing)"), "depth 3 is a bullet");
        assert_eq!(r.matches('{').count() - r.matches("\\{").count(), r.matches('}').count() - r.matches("\\}").count(), "balanced groups");
    }

    #[test]
    fn docx_is_a_valid_zip_with_the_parts() {
        let z = to_docx(&sample());
        assert_eq!(&z[..4], b"PK\x03\x04");
        assert_eq!(&z[z.len() - 22..z.len() - 18], b"PK\x05\x06", "end of central directory last");
        let s = String::from_utf8_lossy(&z);
        for part in ["[Content_Types].xml", "word/document.xml", "word/styles.xml", "word/numbering.xml", "_rels/.rels"] {
            assert!(s.contains(part), "{part}");
        }
        let d = document_xml(&sample());
        assert!(d.contains("<w:pStyle w:val=\"Title\"/></w:pPr><w:r><w:t xml:space=\"preserve\">Plan</w:t>"));
        assert!(d.contains("Goals &amp; &lt;aims&gt;"));
        assert!(d.contains("<w:pStyle w:val=\"ListParagraph\"/><w:numPr><w:ilvl w:val=\"0\"/>"));
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926, "standard CRC-32 check value");
    }
}
