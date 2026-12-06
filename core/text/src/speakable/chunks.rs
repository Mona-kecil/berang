use std::ops::Range;
use std::sync::LazyLock;

use fancy_regex::Regex;

use super::segments::Segment;
use super::{Chunk, SourceSpan};

static SENTENCE_END: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?:(?<=[.!?])|(?<=[.!?]["')\]”’])|(?<=[.!?]["')\]”’]{2}))\s+(?=["'(\[“‘]?[A-Z0-9])|\n\n"#)
        .expect("sentence end")
});
static SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s{2,}").expect("spaces"));
static WORD_CHAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\w").expect("word char"));

/// Where a stretch of spoken text came from. Offsets are bytes, in the spoken and the source text.
struct Piece {
    spoken: Range<usize>,
    source: Range<usize>,
    verbatim: bool,
}

/// The spoken offset `x` as a source offset. A rule's span has no inside, so every offset in it maps to its
/// start, or to its end when `is_end`.
fn to_source(spans: &[Piece], x: usize, is_end: bool) -> usize {
    for span in spans {
        if span.spoken.contains(&x) || (is_end && span.spoken.start < x && x <= span.spoken.end) {
            if span.verbatim {
                return span.source.start + x - span.spoken.start;
            }
            return if is_end {
                span.source.end
            } else {
                span.source.start
            };
        }
    }
    spans.last().map_or(0, |s| s.source.end)
}

fn words(spoken: &str, spans: &[Piece]) -> Vec<(Range<usize>, Range<usize>)> {
    let mut found = Vec::new();
    let mut span = 0;
    let mut add = |w: Range<usize>| {
        while span + 1 < spans.len() && !spans[span].spoken.contains(&w.start) {
            span += 1;
        }
        let s = &spans[span];
        let start = if s.verbatim {
            s.source.start + w.start - s.spoken.start
        } else {
            s.source.start
        };
        let end = if s.spoken.end >= w.end {
            if s.verbatim {
                s.source.start + w.end - s.spoken.start
            } else {
                s.source.end
            }
        } else {
            to_source(spans, w.end, true)
        };
        found.push((w, start..end));
    };
    let mut word_start: Option<usize> = None;
    for (i, c) in spoken.char_indices() {
        if c.is_whitespace() {
            if let Some(w) = word_start.take() {
                add(w..i);
            }
        } else if word_start.is_none() {
            word_start = Some(i);
        }
    }
    if let Some(w) = word_start {
        add(w..spoken.len());
    }
    found
}

/// The UTF-16 offset of every byte offset in `src` that starts a character, and of the end.
fn utf16_offsets(src: &str) -> Vec<u32> {
    let mut table = vec![0; src.len() + 1];
    let mut units = 0u32;
    for (i, c) in src.char_indices() {
        table[i] = units;
        units += c.len_utf16() as u32;
    }
    table[src.len()] = units;
    table
}

/// Splits spoken text into sentences. A sentence is never cut at a comma, which the voice would end like a
/// sentence, even though the first one would start a little sooner.
pub fn chunks(source: &str, segs: &[Segment]) -> Vec<Chunk> {
    let mut spoken = String::new();
    let mut spans = Vec::new();
    for s in segs {
        let start = spoken.len();
        spans.push(Piece {
            spoken: start..start + s.spoken.len(),
            source: s.source.clone(),
            verbatim: s.verbatim,
        });
        spoken.push_str(&s.spoken);
    }
    let found = words(&spoken, &spans);
    let units = utf16_offsets(source);
    let span16 = |r: Range<usize>| SourceSpan {
        start: units[r.start],
        end: units[r.end],
    };

    let mut pieces = Vec::new();
    let mut start = 0;
    for m in SENTENCE_END.find_iter(&spoken).filter_map(Result::ok) {
        pieces.push(start..m.start());
        start = m.end();
    }
    pieces.push(start..spoken.len());

    let mut out = Vec::new();
    let mut next_word = 0;
    for piece in pieces {
        let raw = &spoken[piece.clone()];
        let a = piece.start + raw.len() - raw.trim_start().len();
        let text = SPACES.replace_all(raw.trim(), " ");
        if !WORD_CHAR.is_match(&text).unwrap_or(false) {
            continue;
        }
        while next_word < found.len() && found[next_word].0.start < a {
            next_word += 1;
        }
        let first = next_word;
        while next_word < found.len() && found[next_word].0.start < piece.end {
            next_word += 1;
        }
        out.push(Chunk {
            text: text.into_owned(),
            source: span16(to_source(&spans, a, false)..to_source(&spans, piece.end, true)),
            words: found[first..next_word]
                .iter()
                .map(|(_, s)| span16(s.clone()))
                .collect(),
        });
    }
    out
}
