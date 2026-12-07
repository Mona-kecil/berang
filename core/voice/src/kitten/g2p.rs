use super::bart::Bart;
use anyhow::{Context, Result};
use berang_text::heteronyms;
use misaki_rs::lexicon::PhonemeEntry;
use misaki_rs::{G2P, Language};
use std::collections::HashMap;
use std::path::Path;

/// Kitten's training text was cut at 350 phonemes.
pub const LONGEST: usize = 350;
const LEADING_CLAUSE_LIMIT: usize = 72;
const MIN_CLAUSE: usize = 24;

pub struct Phonemizer {
    g2p: G2P,
}

fn lexicon(path: &Path) -> Result<HashMap<String, PhonemeEntry>> {
    serde_json::from_slice(&std::fs::read(path).with_context(|| path.display().to_string())?)
        .with_context(|| path.display().to_string())
}

impl Phonemizer {
    /// Opens the installed lexicons, with an optional benchmark cache or the previous app's lexicons.
    pub fn from_install(root: &Path, cache: Option<&Path>) -> Result<Self> {
        Self::load(&super::install::phonemizer_path(root, cache))
    }

    pub(super) fn load(dir: &Path) -> Result<Self> {
        let bart = Bart::load(dir)?;
        let mut g2p = G2P::with_fallback(Language::EnglishUS, Some(Box::new(bart)));
        g2p.lexicon.golds = lexicon(&dir.join("us_gold.json"))?;
        g2p.lexicon.silvers = lexicon(&dir.join("us_silver.json"))?;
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
        if let Some(stop) = text
            .trim_end()
            .chars()
            .last()
            .filter(|c| ".!?".contains(*c))
        {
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
        .map(|(i, &c)| {
            if c == '-'
                && i > 0
                && is_word(chars[i - 1])
                && chars.get(i + 1).is_some_and(|n| is_word(*n))
            {
                ' '
            } else {
                c
            }
        })
        .collect()
}

/// Phonemes cut at spaces into pieces Kitten was trained on.
pub fn pieces(phonemes: &str) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut rest = phonemes.trim();
    // The model returns a whole piece at once. An early clause gives playback a head start at a natural break.
    if let Some((offset, stop)) = rest
        .char_indices()
        .take(LEADING_CLAUSE_LIMIT)
        .skip(MIN_CLAUSE)
        .find(|(_, c)| matches!(c, ',' | ';' | ':'))
    {
        let end = offset + stop.len_utf8();
        let tail = rest[end..].trim_start();
        if tail.chars().nth(MIN_CLAUSE - 1).is_some() {
            pieces.push(rest[..end].to_owned());
            rest = tail;
        }
    }
    while let Some((limit, _)) = rest.char_indices().nth(LONGEST) {
        let cut = rest[..limit].rfind(' ').unwrap_or(limit);
        pieces.push(rest[..cut].trim_end().to_owned());
        rest = rest[cut..].trim_start();
    }
    pieces.extend((!rest.is_empty()).then(|| rest.to_owned()));
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hyphen_between_word_characters_becomes_a_space() {
        assert_eq!(
            unhyphenate("per-project and twenty-one - x-"),
            "per project and twenty one - x-"
        );
    }

    #[test]
    fn long_phonemes_are_cut_at_spaces() {
        let words = vec!["abcdefghi"; 60].join(" ");
        let cut = pieces(&words);
        assert!(cut.len() > 1);
        assert!(
            cut.iter()
                .all(|p| p.chars().count() <= LONGEST && !p.starts_with(' ') && !p.ends_with(' '))
        );
        assert_eq!(cut.join(" "), words);
    }

    #[test]
    fn a_leading_clause_keeps_its_phonemes_and_punctuation() {
        let lead = "mˈOst pˈipᵊl ɹˈid fˈæstəɹ ðən ðA kæn lˈɪsᵊn,";
        let tail = "bˌʌt lˈɪsənɪŋ hæz wˈʌn ədvˈæntɪʤ ɹˈidɪŋ nˈɛvəɹ wˈɪl.";
        assert_eq!(pieces(&format!("{lead} {tail}")), [lead, tail]);
        assert_eq!(pieces("wˈʌn, tˈu, θɹˈi."), ["wˈʌn, tˈu, θɹˈi."]);
    }
}
