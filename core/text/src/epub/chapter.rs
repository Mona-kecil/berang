//! The paragraphs, headings, and list items of an XHTML chapter.

use std::collections::HashMap;

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::page::{BlockKind, PageBlock};

const BLOCK_NAMES: [&str; 16] = [
    "p",
    "div",
    "li",
    "blockquote",
    "dd",
    "dt",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "br",
    "section",
    "article",
    "body",
];
const SKIPPED: [&str; 12] = [
    "nav",
    "table",
    "pre",
    "figure",
    "figcaption",
    "script",
    "style",
    "aside",
    "head",
    "title",
    "sup",
    "rt",
];
const SKIPPED_TYPES: [&str; 9] = [
    "footnote",
    "endnote",
    "rearnote",
    "note",
    "noteref",
    "pagebreak",
    "toc",
    "landmarks",
    "page-list",
];
const SKIPPED_ROLES: [&str; 4] = [
    "doc-footnote",
    "doc-endnote",
    "doc-noteref",
    "doc-pagebreak",
];

/// The elements of an XML document, in order, with their attributes. Names have no namespace prefix.
/// Reading stops quietly at the first error, keeping what came before.
pub fn elements(xml: &[u8]) -> Vec<(String, HashMap<String, String>)> {
    let mut out = Vec::new();
    walk(xml, |event| {
        if let Walk::Start(name, attributes) | Walk::Empty(name, attributes) = event {
            out.push((
                name.rsplit(':').next().unwrap_or(&name).to_string(),
                attributes,
            ));
        }
    });
    out
}

enum Walk {
    Start(String, HashMap<String, String>),
    Empty(String, HashMap<String, String>),
    End,
    Text(String),
}

fn walk(xml: &[u8], mut visit: impl FnMut(Walk)) {
    let xml = xml.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(xml);
    let mut reader = Reader::from_reader(xml);
    reader.config_mut().check_comments = false;
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => visit(Walk::Start(name(&e), attributes(&e))),
            Ok(Event::Empty(e)) => visit(Walk::Empty(name(&e), attributes(&e))),
            Ok(Event::End(_)) => visit(Walk::End),
            Ok(Event::Text(t)) => {
                let text = match t.unescape() {
                    Ok(text) => text.into_owned(),
                    Err(_) => String::from_utf8_lossy(&t).into_owned(),
                };
                visit(Walk::Text(text));
            }
            Ok(Event::Eof) | Err(_) => break,
            Ok(_) => {}
        }
    }
}

fn name(e: &BytesStart) -> String {
    String::from_utf8_lossy(e.name().as_ref()).into_owned()
}

fn attributes(e: &BytesStart) -> HashMap<String, String> {
    e.attributes()
        .with_checks(false)
        .filter_map(Result::ok)
        .map(|a| {
            let value = a.unescape_value().map_or_else(
                |_| String::from_utf8_lossy(&a.value).into_owned(),
                |v| v.into_owned(),
            );
            (String::from_utf8_lossy(a.key.as_ref()).into_owned(), value)
        })
        .collect()
}

/// The paragraphs, headings, and list items of an XHTML chapter. Navigation, tables, code, figures, footnotes,
/// and note references are left out.
pub fn chapter_blocks(xhtml: &[u8]) -> Vec<PageBlock> {
    let mut reader = Chapter::default();
    let cleaned = without_html_entities(xhtml);
    walk(&cleaned, |event| match event {
        Walk::Start(name, attributes) => reader.start(&name, &attributes),
        Walk::Empty(name, attributes) => {
            reader.start(&name, &attributes);
            reader.end();
        }
        Walk::End => reader.end(),
        Walk::Text(text) => {
            if reader.skipping == 0 {
                reader.text.push_str(&text);
            }
        }
    });
    reader.flush();
    reader.blocks
}

#[derive(Default)]
struct Chapter {
    blocks: Vec<PageBlock>,
    text: String,
    heading: bool,
    skipping: usize,
    open: Vec<(String, bool)>,
}

impl Chapter {
    fn start(&mut self, name: &str, attributes: &HashMap<String, String>) {
        let local = name.rsplit(':').next().unwrap_or(name).to_lowercase();
        let types = attributes
            .get("epub:type")
            .or_else(|| attributes.get("type"))
            .map_or("", String::as_str);
        let skips = SKIPPED.contains(&local.as_str())
            || types.split(' ').any(|t| SKIPPED_TYPES.contains(&t))
            || attributes
                .get("role")
                .is_some_and(|r| SKIPPED_ROLES.contains(&r.as_str()));
        self.open.push((local.clone(), skips));
        if skips {
            self.skipping += 1;
            return;
        }
        if self.skipping == 0 && BLOCK_NAMES.contains(&local.as_str()) {
            self.flush();
            let mut chars = local.chars();
            if local.chars().count() == 2
                && chars.next() == Some('h')
                && chars.next().is_some_and(char::is_numeric)
            {
                self.heading = true;
            }
        }
    }

    fn end(&mut self) {
        let Some((name, skips)) = self.open.pop() else {
            return;
        };
        if skips {
            self.skipping -= 1;
        } else if self.skipping == 0 && BLOCK_NAMES.contains(&name.as_str()) {
            self.flush();
        }
    }

    fn flush(&mut self) {
        let squashed = self.text.split_whitespace().collect::<Vec<_>>().join(" ");
        if squashed.chars().any(char::is_alphanumeric) {
            self.blocks.push(PageBlock {
                kind: if self.heading {
                    BlockKind::Heading
                } else {
                    BlockKind::Text
                },
                text: squashed,
                runs: Vec::new(),
            });
        }
        self.text.clear();
        self.heading = false;
    }
}

/// XHTML from EPUB 2 books can use HTML's named entities, like "&nbsp;", which an XML parser stops at.
fn without_html_entities(data: &[u8]) -> Vec<u8> {
    if !data.contains(&b'&') {
        return data.to_vec();
    }
    let text = String::from_utf8_lossy(data);
    let mut out = String::with_capacity(text.len());
    let mut rest: &str = &text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let name_end = rest[1..]
            .find(|c: char| !c.is_ascii_alphanumeric())
            .map(|i| i + 1);
        match name_end {
            Some(end)
                if end > 1
                    && rest.as_bytes()[1].is_ascii_alphabetic()
                    && rest[end..].starts_with(';') =>
            {
                let name = &rest[1..end];
                if ["amp", "lt", "gt", "quot", "apos"].contains(&name) {
                    out.push_str(&rest[..=end]);
                } else {
                    out.push_str(entity(name).unwrap_or(" "));
                }
                rest = &rest[end + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out.into_bytes()
}

fn entity(name: &str) -> Option<&'static str> {
    Some(match name {
        "nbsp" | "ensp" | "emsp" | "thinsp" => " ",
        "shy" => "",
        "mdash" => "—",
        "ndash" => "–",
        "hellip" => "…",
        "lsquo" => "‘",
        "rsquo" => "’",
        "ldquo" => "“",
        "rdquo" => "”",
        "laquo" => "«",
        "raquo" => "»",
        "copy" => "©",
        "reg" => "®",
        "trade" => "™",
        "deg" => "°",
        "times" => "×",
        "middot" => "·",
        "bull" => "•",
        "eacute" => "é",
        "egrave" => "è",
        "aacute" => "á",
        "agrave" => "à",
        "iacute" => "í",
        "oacute" => "ó",
        "uacute" => "ú",
        "ntilde" => "ñ",
        "ccedil" => "ç",
        "uuml" => "ü",
        "ouml" => "ö",
        "auml" => "ä",
        "szlig" => "ß",
        "pound" => "£",
        "euro" => "€",
        "sect" => "§",
        "para" => "¶",
        "dagger" => "†",
        "frac12" => "½",
        _ => return None,
    })
}
