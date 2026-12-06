//! A PDF's text comes from the file: the app reads each page's lines, with where they sit, and this joins them into
//! paragraphs. Positions are in page points with the origin at the bottom left.

mod saved;

use std::sync::LazyLock;

use fancy_regex::Regex;

use crate::page::{BlockKind, PageBlock, is_back_matter, is_table_row, running_lines};

pub use saved::{SavedPdfError, read_saved_pdf};

/// A line of a PDF page, with the box it fills.
#[derive(Clone, Debug, PartialEq)]
pub struct PdfLine {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl PdfLine {
    fn max_x(&self) -> f64 {
        self.x + self.width
    }

    fn max_y(&self) -> f64 {
        self.y + self.height
    }
}

/// A paragraph of a PDF, with the page it starts on and how far below the page's top edge, in points.
#[derive(Clone, Debug, PartialEq)]
pub struct PdfParagraph {
    pub kind: BlockKind,
    pub text: String,
    pub page: u32,
    pub top: f64,
}

impl PdfParagraph {
    pub fn block(&self) -> PageBlock {
        PageBlock {
            kind: self.kind,
            text: self.text.clone(),
            runs: Vec::new(),
        }
    }
}

/// The paragraphs of a PDF, in reading order, without running headers and footers, page numbers, footnotes,
/// figure and table captions, or anything after the references heading. A paragraph that runs on to the next
/// page or column is one paragraph, and a word hyphenated at a line end is joined.
/// `sized_lines` says a line's height is its type size, so a change in height starts a heading or caption. Vision's
/// line boxes fit the letters instead: a line without descenders is a third shorter.
pub fn pdf_paragraphs(
    pages: &[Vec<PdfLine>],
    heights: &[f64],
    sized_lines: bool,
) -> Vec<PdfParagraph> {
    let pages: Vec<Vec<PdfLine>> = pages
        .iter()
        .enumerate()
        .map(|(p, lines)| {
            let kept: Vec<PdfLine> = lines
                .iter()
                // Text set sideways, like arXiv's stamp in the margin.
                .filter(|l| {
                    !(l.height > 3.0 * l.width && l.height > 40.0)
                        && l.text.chars().any(|c| !c.is_whitespace())
                })
                .cloned()
                .collect();
            without_footnotes(join_fragments(kept), heights.get(p).copied().unwrap_or(0.0))
                .into_iter()
                .filter(|l| !is_table_row(&l.text))
                .collect()
        })
        .collect();
    let texts: Vec<Vec<String>> = pages
        .iter()
        .map(|p| p.iter().map(|l| l.text.clone()).collect())
        .collect();
    let running = running_lines(&texts);
    let line_height = median(pages.iter().flatten().map(|l| l.height).collect()).unwrap_or(10.0);
    // The space between lines of a paragraph. Vision's line boxes are taller than PDFKit's, so this is smaller for an image.
    // The lower quartile, as in a short text the gaps between paragraphs can be half of all gaps.
    let leading = lower_quartile(
        pages
            .iter()
            .flat_map(|p| {
                p.iter()
                    .zip(p.iter().skip(1))
                    .map(|(a, b)| a.y - b.max_y())
                    .filter(|gap| *gap >= -line_height / 4.0 && *gap < line_height)
            })
            .collect(),
    )
    .unwrap_or(0.0);

    let mut out: Vec<PdfParagraph> = Vec::new();
    let mut lines: Vec<&PdfLine> = Vec::new();
    let mut start = (0usize, 0.0f64);
    let mut last_page = 0usize;
    let mut flush = |lines: &mut Vec<&PdfLine>, start: (usize, f64)| {
        if lines.is_empty() {
            return;
        }
        let text = join_lines(lines.iter().map(|l| l.text.as_str()));
        lines_to_paragraph(&mut out, lines.len(), text, start);
        lines.clear();
    };
    for (p, page) in pages.iter().enumerate() {
        let kept: Vec<&PdfLine> = page
            .iter()
            .enumerate()
            .filter(|(i, _)| !running.contains(&(p, *i)))
            .map(|(_, l)| l)
            .collect();
        for (i, line) in kept.iter().enumerate() {
            if let Some(last) = lines.last()
                && breaks(
                    last,
                    line,
                    kept.get(i + 1).copied(),
                    line_height,
                    leading,
                    sized_lines,
                    last_page == p,
                )
            {
                flush(&mut lines, start);
            }
            if lines.is_empty() {
                start = (p, heights.get(p).map_or(0.0, |h| h - line.max_y()));
            }
            lines.push(line);
            last_page = p;
        }
    }
    flush(&mut lines, start);
    clean(out)
}

fn lines_to_paragraph(
    out: &mut Vec<PdfParagraph>,
    line_count: usize,
    text: String,
    start: (usize, f64),
) {
    let words = text.split(' ').filter(|w| !w.is_empty()).count();
    let heading = line_count <= 2
        && text.encode_utf16().count() <= 80
        && words <= 12
        && !ends_sentence(&text)
        && !text.ends_with(',')
        && text.chars().next().is_some_and(|c| !c.is_lowercase());
    out.push(PdfParagraph {
        kind: if heading {
            BlockKind::Heading
        } else {
            BlockKind::Text
        },
        text,
        page: start.0 as u32,
        top: start.1,
    });
}

/// Whether a new paragraph starts at `line`, which follows `last`.
fn breaks(
    last: &PdfLine,
    line: &PdfLine,
    next: Option<&PdfLine>,
    line_height: f64,
    leading: f64,
    sized_lines: bool,
    same_page: bool,
) -> bool {
    // The first line of a paragraph is often set in from the lines after it.
    let indented = next.is_some_and(|n| line.x > n.x + 4.0 && (line.x - n.x).abs() < 40.0);
    if !same_page || line.max_y() > last.y + line_height {
        // A new page or column: the paragraph goes on unless the last one ended a sentence and this one starts anew.
        return ends_sentence(&last.text)
            && (indented || line.text.chars().next().is_some_and(|c| !c.is_lowercase()));
    }
    if starts_list_item(&line.text) {
        return true;
    }
    let gap = last.y - line.max_y();
    // A heading or caption is set in another size.
    let resized =
        sized_lines && (line.height - last.height).abs() > 0.2 * line.height.min(last.height);
    gap > leading + 0.5 * line_height
        || resized
        || indented && ends_sentence(&last.text)
        || line.x > last.max_x()
}

/// "• Item", "- Item", "3. Item", "12) Item", or "(a) Item".
fn starts_list_item(text: &str) -> bool {
    let t = text.trim_start_matches(char::is_whitespace);
    let Some(space) = t.find(' ') else {
        return false;
    };
    let marker: Vec<char> = t[..space].chars().collect();
    if marker.len() == 1 {
        return "•◦▪‣–-*".contains(marker[0]);
    }
    let (Some(&first), Some(&last)) = (marker.first(), marker.last()) else {
        return false;
    };
    marker.len() <= 4
        && marker[..marker.len() - 1].iter().all(|c| c.is_numeric())
        && ".)".contains(last)
        || marker.len() == 3 && first == '(' && last == ')'
}

/// Leaves out footnotes: from a line in the bottom fifth of the page that starts with a footnote mark, like "∗" or a
/// number set against its text, to the end of that column.
fn without_footnotes(lines: Vec<PdfLine>, page_height: f64) -> Vec<PdfLine> {
    // The bottom of the footnote so far. A line above it starts the next column.
    let mut note: Option<f64> = None;
    let mut out = Vec::new();
    for l in lines {
        if let Some(bottom) = note
            && l.y > bottom
        {
            note = None;
        }
        if note.is_none() && l.max_y() < 0.2 * page_height && starts_footnote(&l.text) {
            note = Some(l.y);
        }
        if note.is_some() {
            note = Some(l.y);
        } else {
            out.push(l);
        }
    }
    out
}

/// Leaves out figure and table captions, tables of numbers, and what follows the references heading.
fn clean(paragraphs: Vec<PdfParagraph>) -> Vec<PdfParagraph> {
    let mut out = Vec::new();
    for p in paragraphs {
        let title = p
            .text
            .trim_start_matches(|c: char| c.is_numeric() || c == '.' || c == ' ')
            .to_lowercase();
        if p.kind == BlockKind::Heading && is_back_matter(&title) {
            break;
        }
        if CAPTION.is_match(&p.text).unwrap_or(false) {
            continue;
        }
        // Numbers with few or no words, like a chart's axis.
        let visible: Vec<char> = p.text.chars().filter(|c| !c.is_whitespace()).collect();
        let letters = visible.iter().filter(|c| c.is_alphabetic()).count();
        if letters == 0 || visible.len() >= 8 && (letters as f64) < 0.4 * visible.len() as f64 {
            continue;
        }
        out.push(p);
    }
    out
}

/// Joins pieces of one line that the app reports apart, like a word set in another font.
fn join_fragments(lines: Vec<PdfLine>) -> Vec<PdfLine> {
    let mut out: Vec<PdfLine> = Vec::new();
    for l in lines {
        if let Some(last) = out.last_mut()
            && (l.y - last.y).abs() < 0.3 * l.height.max(1.0)
            && l.x >= last.max_x() - 1.0
        {
            let space = if last.text.chars().last().is_some_and(char::is_whitespace)
                || l.text.chars().next().is_some_and(char::is_whitespace)
            {
                ""
            } else {
                " "
            };
            let (x, y) = (last.x.min(l.x), last.y.min(l.y));
            let (max_x, max_y) = (last.max_x().max(l.max_x()), last.max_y().max(l.max_y()));
            *last = PdfLine {
                text: format!("{}{space}{}", last.text, l.text),
                x,
                y,
                width: max_x - x,
                height: max_y - y,
            };
        } else {
            out.push(l);
        }
    }
    out
}

/// "Figure 2:", "Fig. 2.", or "Table 1:" at the start of a caption.
static CAPTION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(Figure|Fig\.|Table)\s*\d+[:.]").expect("caption"));

/// Whether a line starts like a footnote: "∗", "†", or a number of one or two digits set against its text.
fn starts_footnote(text: &str) -> bool {
    let t = text.trim_start_matches(char::is_whitespace);
    let Some(first) = t.chars().next() else {
        return false;
    };
    if "∗*†‡§¶".contains(first) {
        return true;
    }
    let digits = t.chars().take_while(char::is_ascii_digit).count();
    (1..=2).contains(&digits) && t[digits..].chars().next().is_some_and(char::is_alphabetic)
}

/// One paragraph's lines as one line: "metab-" and "olic" join into "metabolic".
pub fn join_lines<'a>(lines: impl IntoIterator<Item = &'a str>) -> String {
    let mut text = String::new();
    for raw in lines {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if text.ends_with('-')
            && text.chars().rev().nth(1).is_some_and(char::is_alphabetic)
            && line.chars().next().is_some_and(char::is_lowercase)
        {
            text.pop();
        } else if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(line);
    }
    text
}

fn ends_sentence(text: &str) -> bool {
    text.trim_matches(|c: char| c == '\t' || is_space_separator(c))
        .chars()
        .last()
        .is_some_and(|c| ".!?:\"”’)".contains(c))
}

fn is_space_separator(c: char) -> bool {
    matches!(
        c,
        ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}'
    )
}

fn sorted(mut values: Vec<f64>) -> Vec<f64> {
    values.sort_by(|a, b| a.total_cmp(b));
    values
}

fn median(values: Vec<f64>) -> Option<f64> {
    let v = sorted(values);
    v.get(v.len() / 2).copied()
}

fn lower_quartile(values: Vec<f64>) -> Option<f64> {
    let v = sorted(values);
    v.get(v.len() / 4).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_words_hyphenated_at_line_ends() {
        assert_eq!(
            join_lines(["a high metab-", "olic rate and an otter-", "Human bond"]),
            "a high metabolic rate and an otter- Human bond"
        );
    }

    #[test]
    fn starts_a_paragraph_at_each_list_item() {
        let texts = [
            "Action items:",
            "- Write the notes.",
            "2. Test the player.",
            "(a) Measure memory.",
            "Budget follows.",
        ];
        let lines: Vec<PdfLine> = texts
            .iter()
            .enumerate()
            .map(|(i, t)| PdfLine {
                text: t.to_string(),
                x: 72.0,
                y: 700.0 - i as f64 * 16.0,
                width: 300.0,
                height: 13.0,
            })
            .collect();
        let got: Vec<String> = pdf_paragraphs(&[lines], &[792.0], true)
            .into_iter()
            .map(|p| p.text)
            .collect();
        assert_eq!(
            got,
            [
                "Action items:",
                "- Write the notes.",
                "2. Test the player.",
                "(a) Measure memory. Budget follows."
            ]
        );
    }
}
