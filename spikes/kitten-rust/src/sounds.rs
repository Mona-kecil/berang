//! `berang-say sounds` in Rust: says each case's text, up to its phonemes, and checks the word sounds as the case says.

use crate::g2p::Phonemizer;
use anyhow::{bail, Context, Result};
use std::collections::HashMap;
use std::path::Path;

/// Berang's text cleanup (`Speakable.prepare`) is not part of this spike. Its chunks for each text come from the Swift
/// build, which `scripts/compare_phonemes.py` asks and saves as prepared.json. A text that is not listed goes through as
/// one chunk.
pub type Prepared = HashMap<String, Vec<String>>;

pub fn read_prepared(path: &Path) -> Result<Prepared> {
    serde_json::from_slice(&std::fs::read(path).with_context(|| path.display().to_string())?).context("prepared chunks")
}

/// The phonemes Berang says for `text`: each cleaned chunk's, joined with a space.
pub fn said(phonemizer: &Phonemizer, prepared: &Prepared, text: &str) -> Result<String> {
    let chunks = prepared.get(text).cloned().unwrap_or_else(|| vec![text.to_string()]);
    let phonemes = chunks.iter().map(|c| phonemizer.phonemes(c)).collect::<Result<Vec<_>>>()?;
    Ok(phonemes.join(" "))
}

/// The words of a phoneme string without the punctuation around them. A dash inside a word stays, as Kitten pauses
/// there.
fn phoneme_words(s: &str) -> Vec<&str> {
    s.split_whitespace().map(|w| w.trim_matches(|c| ",.!?;:—…\"“”()".contains(c))).filter(|w| !w.is_empty()).collect()
}

/// Prints each case the way `berang-say sounds` does, then how many are right; returns that count and the total.
pub fn run(phonemizer: &Phonemizer, prepared: &Prepared, tsv: &Path) -> Result<(usize, usize)> {
    let text = std::fs::read_to_string(tsv).with_context(|| tsv.display().to_string())?;
    let rows: Vec<&str> = text.split('\n').filter(|r| !r.is_empty()).skip(1).collect();
    let mut right = 0;
    for row in &rows {
        let field: Vec<&str> = row.split('\t').collect();
        if field.len() != 4 {
            bail!("{}: want word, sound, text, source: {row}", tsv.display());
        }
        let (word, sound, text) = (field[0], field[1], field[2]);
        let said = said(phonemizer, prepared, text)?;
        let (want, got) = (phoneme_words(sound), phoneme_words(&said));
        let ok = if want.is_empty() { !got.is_empty() } else { got.windows(want.len()).any(|w| w == want.as_slice()) };
        if ok {
            right += 1;
            println!("ok    {word}");
        } else {
            println!("WRONG {word}: want {sound}\n      {text}\n      {said}");
        }
    }
    println!("{right} of {} right", rows.len());
    Ok((right, rows.len()))
}
