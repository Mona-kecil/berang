//! Preview and Safari show a PDF as a page node per page, and Chrome as a region per page. Each page holds one text
//! per paragraph with the paragraph's lines joined by newlines. Headers, footers, and page numbers are paragraphs too.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use fancy_regex::Regex;

use super::blocks::utf16_len;
use super::reader::Reader;
use super::{BlockKind, NodeId, PageBlock, PageRun, is_back_matter};

/// Text a node shows from `offset`.
#[derive(Clone)]
struct Part {
    text: String,
    node: NodeId,
    offset: u32,
}

/// Reads `pages` in order, leaving out running headers, footers, and page numbers, and joining a paragraph that runs
/// on from one page to the next.
pub fn read_pages(reader: &mut Reader, pages: &[NodeId], chrome: bool) {
    let tree = reader.tree;
    let paragraphs: Vec<Vec<Vec<Part>>> = if chrome {
        chrome_paragraphs(
            &pages
                .iter()
                .map(|&p| chrome_lines(reader, p))
                .collect::<Vec<_>>(),
        )
    } else {
        pages
            .iter()
            .map(|&p| {
                tree.texts(p)
                    .into_iter()
                    .map(|n| {
                        vec![Part {
                            text: tree.value(n).unwrap_or_default(),
                            node: n,
                            offset: 0,
                        }]
                    })
                    .collect()
            })
            .collect()
    };
    let texts: Vec<Vec<String>> = paragraphs
        .iter()
        .map(|page| {
            page.iter()
                .map(|parts| {
                    parts
                        .iter()
                        .map(|p| p.text.as_str())
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .collect()
        })
        .collect();
    let running = running_lines(&texts);
    let mut open: Option<Paragraph> = None;
    let mut open_page = 0;
    for (p, parts) in paragraphs.iter().enumerate() {
        for (i, paragraph) in parts.iter().enumerate() {
            if running.contains(&(p, i)) {
                continue;
            }
            if let Some(o) = open.as_mut()
                && p != open_page
                && o.runs_on()
                && paragraph[0]
                    .text
                    .chars()
                    .next()
                    .is_some_and(char::is_lowercase)
            {
                for part in paragraph {
                    o.add(part);
                }
            } else {
                if let Some(o) = open.take() {
                    add(reader, o);
                }
                if reader.done {
                    return;
                }
                let mut next = Paragraph::default();
                for part in paragraph {
                    next.add(part);
                }
                open = Some(next);
            }
            open_page = p;
        }
    }
    if let Some(o) = open {
        add(reader, o);
    }
}

fn add(reader: &mut Reader, paragraph: Paragraph) {
    let text = paragraph.text;
    if !text.chars().any(char::is_alphanumeric) {
        return;
    }
    // PDFs have no heading roles. A short line without closing punctuation reads as one.
    let words = text.split(' ').filter(|w| !w.is_empty()).count();
    let heading = utf16_len(&text) <= 80
        && words <= 10
        && text.chars().last().is_some_and(|c| !".,;:!?".contains(c))
        && text.chars().next().is_some_and(|c| !c.is_lowercase());
    if heading && is_back_matter(&text) {
        reader.done = true;
        return;
    }
    reader.blocks.push(PageBlock {
        kind: if heading {
            BlockKind::Heading
        } else {
            BlockKind::Text
        },
        text,
        runs: paragraph.runs,
    });
}

/// A paragraph built from one or more texts, with its lines joined into one.
#[derive(Default)]
struct Paragraph {
    text: String,
    runs: Vec<PageRun>,
}

static LINE_END_HYPHEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?<=\p{L})-\r?\n(?=\p{Ll})").expect("line end hyphen"));

impl Paragraph {
    /// Whether the paragraph may go on: it does not end a sentence.
    fn runs_on(&self) -> bool {
        self.text
            .chars()
            .last()
            .is_some_and(|c| !".!?:;\"”’)".contains(c))
    }

    /// Adds `part`. Line breaks become spaces, and a word hyphenated at a line end is joined: "metab-\nolic" reads
    /// as "metabolic".
    fn add(&mut self, part: &Part) {
        let (value, base) = (part.text.as_str(), part.offset);
        let mut start = 0;
        let mut joined = self.text.is_empty();
        if !joined
            && hyphenated(&self.text, value)
            && let Some(last) = self.runs.last_mut()
        {
            self.text.pop();
            last.end -= 1;
            joined = true;
        }
        for m in LINE_END_HYPHEN.find_iter(value).filter_map(Result::ok) {
            self.append(
                &value[start..m.start()],
                part.node,
                base + utf16_len(&value[..start]),
                !joined,
            );
            start = m.end();
            joined = true;
        }
        self.append(
            &value[start..],
            part.node,
            base + utf16_len(&value[..start]),
            !joined,
        );
    }

    fn append(&mut self, piece: &str, node: NodeId, offset: u32, space: bool) {
        if space
            && self.text.chars().last().is_some_and(|c| !c.is_whitespace())
            && piece.chars().next().is_some_and(|c| !c.is_whitespace())
        {
            self.text.push(' ');
        }
        let at = utf16_len(&self.text);
        self.text.extend(
            piece
                .chars()
                .map(|c| if c == '\r' || c == '\n' { ' ' } else { c }),
        );
        self.runs.push(PageRun {
            node,
            start: at,
            end: utf16_len(&self.text),
            offset,
        });
    }
}

fn hyphenated(text: &str, next: &str) -> bool {
    let mut rev = text.chars().rev();
    rev.next() == Some('-')
        && rev.next().is_some_and(char::is_alphabetic)
        && next.chars().next().is_some_and(char::is_lowercase)
}

fn is_horizontal_space(c: char) -> bool {
    c == '\t'
        || matches!(
            c,
            ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'
                ..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}'
        )
}

/// The lines of a page of Chrome's PDF viewer. Chrome ends every line with "\r\n", and a text can hold several
/// lines, or part of one when a link splits it.
fn chrome_lines(reader: &Reader, page: NodeId) -> Vec<Vec<Part>> {
    let tree = reader.tree;
    let mut lines: Vec<Vec<Part>> = vec![Vec::new()];
    for node in tree.texts(page) {
        let value: Vec<u16> = tree
            .value(node)
            .unwrap_or_default()
            .encode_utf16()
            .collect();
        let mut start = 0;
        while start < value.len() {
            let end = value[start..]
                .windows(2)
                .position(|w| w == [13, 10])
                .map(|i| start + i);
            let stop = end.unwrap_or(value.len());
            let piece = String::from_utf16_lossy(&value[start..stop]);
            if piece.chars().any(|c| !c.is_whitespace()) {
                lines.last_mut().expect("a line").push(Part {
                    text: piece,
                    node,
                    offset: start as u32,
                });
            }
            let Some(end) = end else { break };
            if !lines.last().expect("a line").is_empty() {
                lines.push(Vec::new());
            }
            start = end + 2;
        }
    }
    lines.retain(|l| !l.is_empty());
    lines
}

/// Each page's paragraphs, from its lines. A paragraph ends with a line that ends a sentence before a line that starts
/// with a capital. A heading, a line much shorter than most with no closing punctuation, is a paragraph of its own,
/// as is a page number. Table rows and lines without words, like a chart's axis labels, are left out.
fn chrome_paragraphs(pages: &[Vec<Vec<Part>>]) -> Vec<Vec<Vec<Part>>> {
    let text = |line: &[Part]| {
        line.iter()
            .map(|p| p.text.trim_matches(is_horizontal_space))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let mut lengths: Vec<u32> = pages
        .iter()
        .flatten()
        .map(|l| utf16_len(&text(l)))
        .collect();
    lengths.sort_unstable();
    let typical = lengths.get(lengths.len() / 2).copied().unwrap_or(0);
    let is_heading = |line: &str| {
        let first = line.chars().next();
        utf16_len(line) <= 60.min(typical * 6 / 10)
            && line.split(' ').filter(|w| !w.is_empty()).count() <= 8
            && (first.is_some_and(char::is_uppercase)
                || first.is_some_and(char::is_numeric) && !is_page_number(line))
            && line
                .chars()
                .last()
                .is_some_and(|c| !".,;:!?\"”’)".contains(c))
    };
    pages
        .iter()
        .map(|lines| {
            let mut out: Vec<Vec<Part>> = Vec::new();
            let mut group: Vec<Part> = Vec::new();
            let mut last: Option<String> = None;
            let flush = |group: &mut Vec<Part>, out: &mut Vec<Vec<Part>>| {
                let t = text(group);
                if is_page_number(&t) || t.chars().any(char::is_alphabetic) && !is_table_row(&t) {
                    out.push(std::mem::take(group));
                }
                group.clear();
            };
            for line in lines {
                let b = text(line);
                if let Some(a) = &last {
                    let ends_sentence = a.chars().last().is_some_and(|c| ".!?:\"”’)".contains(c));
                    let starts_new = b
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_uppercase() || c.is_numeric());
                    if is_heading(a)
                        || is_heading(&b)
                        || is_page_number(a)
                        || is_page_number(&b)
                        || ends_sentence && starts_new
                    {
                        flush(&mut group, &mut out);
                    }
                }
                group.extend(line.iter().cloned());
                last = Some(b);
            }
            if !group.is_empty() {
                flush(&mut group, &mut out);
            }
            out
        })
        .collect()
}

/// The paragraphs, by page and index, that are running headers, footers, or page numbers: among the first two and
/// last two of each page, those that are a page number, or a line of at most 100 characters that recurs on another
/// page, numbers aside.
pub fn running_lines(pages: &[Vec<String>]) -> HashSet<(usize, usize)> {
    let mut ends = Vec::new();
    for (p, texts) in pages.iter().enumerate() {
        let indices: HashSet<usize> = (0..texts.len().min(2))
            .chain(texts.len().saturating_sub(2)..texts.len())
            .collect();
        for i in indices {
            let key = if texts[i].chars().count() <= 100 {
                pattern(&texts[i])
            } else {
                format!("{p} {i}")
            };
            ends.push((p, i, key));
        }
    }
    let mut pages_with: HashMap<&str, HashSet<usize>> = HashMap::new();
    for (p, _, key) in &ends {
        pages_with.entry(key).or_default().insert(*p);
    }
    ends.iter()
        .filter(|(p, i, key)| is_page_number(&pages[*p][*i]) || pages_with[key.as_str()].len() > 1)
        .map(|(p, i, _)| (*p, *i))
        .collect()
}

/// The text with its numbers as "#", so "Chapter 2 · 14" and "Chapter 2 · 15" match.
fn pattern(text: &str) -> String {
    let mut out = String::new();
    let mut in_number = false;
    for c in text.to_lowercase().chars() {
        if c.is_numeric() {
            if !in_number {
                out.push('#');
            }
            in_number = true;
            continue;
        }
        in_number = false;
        out.push(if c.is_whitespace() { ' ' } else { c });
    }
    out.split(' ')
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

static PAGE_NUMBER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(page\s+)?[-–—\s]*(\d+|[ivxlcdm]+)[-–—\s]*((of|/)\s*\d+)?$")
        .expect("page number")
});

/// "12", "xiv", "- 12 -", "Page 3", or "3 of 10".
pub fn is_page_number(text: &str) -> bool {
    PAGE_NUMBER.is_match(text.trim()).unwrap_or(false)
}

/// A row of a table of numbers: at least three numbers, like "67.0%" or "3.3", and as many numbers as words.
pub fn is_table_row(text: &str) -> bool {
    let words: Vec<&str> = text.split_whitespace().collect();
    let numbers = words
        .iter()
        .filter(|word| {
            let w = word.trim_matches(|c| "()[],;".contains(c));
            w.chars()
                .next()
                .is_some_and(|c| c.is_numeric() || "−-+".contains(c))
                && w.trim_start_matches(|c: char| !c.is_alphabetic())
                    .chars()
                    .count()
                    <= 2
                && w.chars().any(char::is_numeric)
        })
        .count();
    numbers >= 3 && numbers * 2 >= words.len()
}
