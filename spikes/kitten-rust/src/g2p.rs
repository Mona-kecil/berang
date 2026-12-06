//! Text to the phonemes Kitten says: `Kitten2.phonemes` and `Kitten2.say`'s cutting, in Rust.

use crate::bart::Bart;
use crate::heteronyms;
use anyhow::{Context, Result};
use misaki_rs::lexicon::PhonemeEntry;
use misaki_rs::{Language, G2P};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Kitten's training text was cut at 350 phonemes.
pub const LONGEST: usize = 350;

pub struct Phonemizer {
    g2p: G2P,
}

/// Where Berang installs Misaki's lexicons and BART on a Mac.
pub fn default_g2p_dir() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    home.join("Library/Application Support/Berang/Kitten/G2P/mlx-audio/beshkenadze_kitten-tts-g2p")
}

fn lexicon(path: &Path) -> Result<HashMap<String, PhonemeEntry>> {
    serde_json::from_slice(&std::fs::read(path).with_context(|| path.display().to_string())?).with_context(|| path.display().to_string())
}

impl Phonemizer {
    /// Misaki's tagger and rules from `misaki-rs`; the lexicons and BART from `dir`, as Berang installs them. With
    /// `embedded_lexicons`, the lexicons `misaki-rs` carries are used instead.
    pub fn load(dir: &Path, embedded_lexicons: bool) -> Result<Self> {
        let bart = Bart::load(dir)?;
        let mut g2p = G2P::with_fallback(Language::EnglishUS, Some(Box::new(bart)));
        if !embedded_lexicons {
            g2p.lexicon.golds = lexicon(&dir.join("us_gold.json"))?;
            g2p.lexicon.silvers = lexicon(&dir.join("us_silver.json"))?;
        }
        Ok(Phonemizer { g2p })
    }

    /// The phonemes Kitten says for one chunk of text. `heteronyms::mark` first marks the words whose sound Misaki's
    /// tagger gets wrong, and sees the hyphens before they go.
    pub fn phonemes(&self, text: &str) -> Result<String> {
        // Misaki writes the hyphen in "per-project" or "twenty-one" as a dash, which Kitten pauses at, so a joined word
        // is said as two words in a row instead.
        let marked = heteronyms::mark_read_present(&unhyphenate(&heteronyms::mark(text)));
        let (mut phonemes, _) = self.g2p.g2p(&marked).map_err(|e| anyhow::anyhow!("{e}"))?;
        // misaki-rs reads a closing "." after a single capital, as in "plan B.", as part of an abbreviation and drops it.
        // Apple's tokenizer, under the Swift Misaki, keeps it.
        if let Some(stop) = text.trim_end().chars().last().filter(|c| ".!?".contains(*c)) {
            if !phonemes.trim_end().ends_with(['.', '!', '?']) {
                phonemes.push(stop);
            }
        }
        Ok(phonemes)
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// `(\w)-(?=\w)` becomes `$1 `.
fn unhyphenate(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    chars
        .iter()
        .enumerate()
        .map(|(i, &c)| if c == '-' && i > 0 && is_word(chars[i - 1]) && chars.get(i + 1).is_some_and(|n| is_word(*n)) { ' ' } else { c })
        .collect()
}

/// Phonemes cut at spaces into pieces Kitten was trained on.
pub fn pieces(phonemes: &str) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut rest: Vec<char> = phonemes.chars().collect();
    while rest.len() > LONGEST {
        let cut = rest[..LONGEST].iter().rposition(|c| *c == ' ').unwrap_or(LONGEST);
        pieces.push(rest[..cut].iter().collect());
        let tail = &rest[cut..];
        let skip = tail.iter().take_while(|c| **c == ' ').count();
        rest = tail[skip..].to_vec();
    }
    if !rest.is_empty() {
        pieces.push(rest.into_iter().collect());
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hyphen_between_word_characters_becomes_a_space() {
        assert_eq!(unhyphenate("per-project and twenty-one - x-"), "per project and twenty one - x-");
    }

    #[test]
    fn long_phonemes_are_cut_at_spaces() {
        let words = vec!["abcdefghi"; 60].join(" ");
        let cut = pieces(&words);
        assert!(cut.len() > 1);
        assert!(cut.iter().all(|p| p.chars().count() <= LONGEST && !p.starts_with(' ') && !p.ends_with(' ')));
        assert_eq!(cut.join(" "), words);
    }
}
