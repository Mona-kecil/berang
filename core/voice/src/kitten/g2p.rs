use super::bart::LazyBart;
use anyhow::{Context, Result};
use berang_text::heteronyms;
use misaki_rs::lexicon::PhonemeEntry;
use misaki_rs::{G2P, Language};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// Kitten's training text was cut at 350 phonemes.
pub const LONGEST: usize = 350;
const LEADING_CLAUSE_LIMIT: usize = 72;
const MIN_CLAUSE: usize = 24;
const PATCH_CACHE_FILE: &str = ".lexicon-patch-v2.json";
/// The version of the `misaki-rs` pin in Cargo.toml. The cached patch is a difference from that crate's embedded
/// lexicons, so a new version has to rebuild it. A test keeps this equal to the pin.
const MISAKI_RS_VERSION: &str = "0.11.0";

pub struct Phonemizer {
    g2p: G2P,
}

#[derive(Deserialize, Serialize)]
struct LexiconPatch {
    /// A hash of the lexicon files and the `misaki-rs` version the patch was made from.
    source: String,
    emb_gold_count: usize,
    emb_silver_count: usize,
    gold_set: HashMap<String, PhonemeEntry>,
    gold_remove: Vec<String>,
    silver_set: HashMap<String, PhonemeEntry>,
    silver_remove: Vec<String>,
}

fn entry_eq(a: &PhonemeEntry, b: &PhonemeEntry) -> bool {
    match (a, b) {
        (PhonemeEntry::Simple(x), PhonemeEntry::Simple(y)) => x == y,
        (PhonemeEntry::Tagged(x), PhonemeEntry::Tagged(y)) => x == y,
        _ => false,
    }
}

fn diff_lexicon(
    embedded: &HashMap<String, PhonemeEntry>,
    disk: &HashMap<String, PhonemeEntry>,
) -> (HashMap<String, PhonemeEntry>, Vec<String>) {
    let mut set = HashMap::new();
    for (key, value) in disk {
        if !embedded.get(key).is_some_and(|old| entry_eq(old, value)) {
            set.insert(key.clone(), value.clone());
        }
    }
    let remove = embedded
        .keys()
        .filter(|key| !disk.contains_key(*key))
        .cloned()
        .collect();
    (set, remove)
}

fn apply_diff(
    target: &mut HashMap<String, PhonemeEntry>,
    set: HashMap<String, PhonemeEntry>,
    remove: Vec<String>,
) {
    for key in remove {
        target.remove(&key);
    }
    target.extend(set);
}

/// A hash of everything the patch depends on: both lexicon files, byte for byte, and the `misaki-rs` version.
fn patch_source(gold: &[u8], silver: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    hash.update(MISAKI_RS_VERSION.as_bytes());
    for file in [gold, silver] {
        hash.update((file.len() as u64).to_le_bytes());
        hash.update(file);
    }
    hex::encode(hash.finalize())
}

fn parse_lexicon(bytes: &[u8], path: &Path) -> Result<HashMap<String, PhonemeEntry>> {
    serde_json::from_slice(bytes).with_context(|| path.display().to_string())
}

/// Replaces `golds` and `silvers`, which hold `misaki-rs`'s embedded lexicons, with the ones in `dir`. A cached
/// delta (~800 entries) stands in for parsing 6 MB of JSON on every voice load. The cache is used only when its
/// source hash matches the files as they are now.
fn load_lexicons(
    dir: &Path,
    golds: &mut HashMap<String, PhonemeEntry>,
    silvers: &mut HashMap<String, PhonemeEntry>,
) -> Result<()> {
    let gold_path = dir.join("us_gold.json");
    let silver_path = dir.join("us_silver.json");
    let gold_bytes = fs::read(&gold_path).with_context(|| gold_path.display().to_string())?;
    let silver_bytes = fs::read(&silver_path).with_context(|| silver_path.display().to_string())?;
    let source = patch_source(&gold_bytes, &silver_bytes);

    let cache_path = dir.join(PATCH_CACHE_FILE);
    if let Ok(bytes) = fs::read(&cache_path)
        && let Ok(patch) = serde_json::from_slice::<LexiconPatch>(&bytes)
        && patch.source == source
        && patch.emb_gold_count == golds.len()
        && patch.emb_silver_count == silvers.len()
    {
        apply_diff(golds, patch.gold_set, patch.gold_remove);
        apply_diff(silvers, patch.silver_set, patch.silver_remove);
        return Ok(());
    }

    let disk_golds = parse_lexicon(&gold_bytes, &gold_path)?;
    let disk_silvers = parse_lexicon(&silver_bytes, &silver_path)?;
    let (gold_set, gold_remove) = diff_lexicon(golds, &disk_golds);
    let (silver_set, silver_remove) = diff_lexicon(silvers, &disk_silvers);
    let patch = LexiconPatch {
        source,
        emb_gold_count: golds.len(),
        emb_silver_count: silvers.len(),
        gold_set,
        gold_remove,
        silver_set,
        silver_remove,
    };
    if let Ok(bytes) = serde_json::to_vec(&patch) {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let tmp = dir.join(format!(
            ".{PATCH_CACHE_FILE}.{}.{stamp}.tmp",
            std::process::id()
        ));
        if fs::write(&tmp, &bytes).is_ok() && fs::rename(&tmp, &cache_path).is_err() {
            let _ = fs::remove_file(&tmp);
        }
    }
    *golds = disk_golds;
    *silvers = disk_silvers;
    Ok(())
}

impl Phonemizer {
    /// Opens the installed lexicons, with an optional benchmark cache or the previous app's lexicons.
    pub fn from_install(root: &Path, cache: Option<&Path>) -> Result<Self> {
        Self::load(&super::install::phonemizer_path(root, cache))
    }

    pub(super) fn load(dir: &Path) -> Result<Self> {
        let bart = LazyBart::new(dir)?;
        let mut g2p = G2P::with_fallback(Language::EnglishUS, Some(Box::new(bart)));
        load_lexicons(dir, &mut g2p.lexicon.golds, &mut g2p.lexicon.silvers)?;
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
            && !phonemes.trim_end().ends_with(['.', '!', '?'])
        {
            phonemes.push(stop);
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

    #[test]
    fn lexicon_diff_round_trips_every_entry_exactly() {
        let mut embedded = HashMap::new();
        embedded.insert("same".into(), PhonemeEntry::Simple("sAm".into()));
        embedded.insert("changed".into(), PhonemeEntry::Simple("old".into()));
        embedded.insert("removed".into(), PhonemeEntry::Simple("rm".into()));

        let mut disk = HashMap::new();
        disk.insert("same".into(), PhonemeEntry::Simple("sAm".into()));
        disk.insert("changed".into(), PhonemeEntry::Simple("new".into()));
        disk.insert(
            "added".into(),
            PhonemeEntry::Tagged(HashMap::from([("DEFAULT".into(), Some("æd".into()))])),
        );

        let (set, remove) = diff_lexicon(&embedded, &disk);
        let mut patched = embedded;
        apply_diff(&mut patched, set, remove);
        assert_eq!(patched.len(), disk.len());
        for (k, v) in &disk {
            assert!(entry_eq(&patched[k], v), "mismatch for {k}");
        }
    }

    fn simple(phonemes: &str) -> PhonemeEntry {
        PhonemeEntry::Simple(phonemes.into())
    }

    fn embedded() -> HashMap<String, PhonemeEntry> {
        HashMap::from([
            ("a".to_owned(), simple("e")),
            ("b".to_owned(), simple("bi")),
        ])
    }

    fn write_lexicons(dir: &Path, gold: &str, silver: &str) {
        fs::write(dir.join("us_gold.json"), gold).unwrap();
        fs::write(dir.join("us_silver.json"), silver).unwrap();
    }

    fn load(dir: &Path) -> (HashMap<String, PhonemeEntry>, HashMap<String, PhonemeEntry>) {
        let (mut golds, mut silvers) = (embedded(), embedded());
        load_lexicons(dir, &mut golds, &mut silvers).unwrap();
        (golds, silvers)
    }

    #[test]
    fn an_edit_that_keeps_the_file_size_rebuilds_the_patch() {
        let dir = tempfile::tempdir().unwrap();
        write_lexicons(
            dir.path(),
            r#"{"a":"x1","b":"bi"}"#,
            r#"{"a":"e","b":"bi"}"#,
        );
        let (golds, _) = load(dir.path());
        assert!(entry_eq(&golds["a"], &simple("x1")));
        assert!(dir.path().join(PATCH_CACHE_FILE).is_file());

        let size = fs::metadata(dir.path().join("us_gold.json")).unwrap().len();
        write_lexicons(
            dir.path(),
            r#"{"a":"y2","b":"bi"}"#,
            r#"{"a":"e","b":"bi"}"#,
        );
        assert_eq!(
            fs::metadata(dir.path().join("us_gold.json")).unwrap().len(),
            size
        );
        let (golds, _) = load(dir.path());
        assert!(entry_eq(&golds["a"], &simple("y2")));
    }

    #[test]
    fn unchanged_files_use_the_cached_patch() {
        let dir = tempfile::tempdir().unwrap();
        write_lexicons(
            dir.path(),
            r#"{"a":"x1","b":"bi"}"#,
            r#"{"a":"e","b":"bi"}"#,
        );
        load(dir.path());
        let cache = dir.path().join(PATCH_CACHE_FILE);
        let mut patch: LexiconPatch = serde_json::from_slice(&fs::read(&cache).unwrap()).unwrap();
        patch.gold_set.insert("a".into(), simple("from the cache"));
        fs::write(&cache, serde_json::to_vec(&patch).unwrap()).unwrap();
        let (golds, _) = load(dir.path());
        assert!(entry_eq(&golds["a"], &simple("from the cache")));
    }

    #[test]
    fn a_patch_made_for_another_misaki_version_is_rebuilt() {
        let dir = tempfile::tempdir().unwrap();
        let (gold, silver) = (r#"{"a":"x1","b":"bi"}"#, r#"{"a":"e","b":"bi"}"#);
        write_lexicons(dir.path(), gold, silver);
        load(dir.path());
        let cache = dir.path().join(PATCH_CACHE_FILE);
        let mut patch: LexiconPatch = serde_json::from_slice(&fs::read(&cache).unwrap()).unwrap();
        patch.source = {
            use sha2::{Digest, Sha256};
            let mut hash = Sha256::new();
            hash.update(b"0.0.0");
            for file in [gold.as_bytes(), silver.as_bytes()] {
                hash.update((file.len() as u64).to_le_bytes());
                hash.update(file);
            }
            hex::encode(hash.finalize())
        };
        patch.gold_set.insert("a".into(), simple("stale"));
        fs::write(&cache, serde_json::to_vec(&patch).unwrap()).unwrap();
        let (golds, _) = load(dir.path());
        assert!(entry_eq(&golds["a"], &simple("x1")));
    }

    #[test]
    fn the_misaki_version_matches_the_cargo_pin() {
        let manifest = include_str!("../../Cargo.toml");
        assert!(
            manifest.contains(&format!(
                "misaki-rs = {{ version = \"={MISAKI_RS_VERSION}\""
            )),
            "MISAKI_RS_VERSION and the misaki-rs pin in Cargo.toml disagree"
        );
    }
}
