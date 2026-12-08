//! Rewrites text into what a voice should say, split into sentence chunks that remember their source span.
//! A port of `bench/clean/clean.py`; both are tested against `bench/clean/cases.json`.

mod chunks;
mod numbers;
mod rules;
mod segments;
mod timing;

pub use timing::word_starts;

/// A span of source text. Offsets are UTF-16 code units, like `NSString` and the Accessibility API.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SourceSpan {
    pub start: u32,
    pub end: u32,
}

/// One piece of text to send to the voice, with the span of source text it was made from.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Chunk {
    pub text: String,
    pub source: SourceSpan,
    /// The source span of each space-separated word of `text`, in order. Words a rule wrote, like the
    /// "nineteen sixty-nine" said for "1969", each span the whole source the rule replaced.
    pub words: Vec<SourceSpan>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UrlStyle {
    /// "link to example dot com"
    Domain,
    Skip,
}

/// Compiles the text-cleanup regular expressions ahead of the first read.
pub fn warm() {
    let _ = rules::rules();
}

/// The chunks to say for `text`.
pub fn prepare(text: &str, urls: UrlStyle) -> Vec<Chunk> {
    chunks::chunks(text, &segments::segments(text, urls))
}
