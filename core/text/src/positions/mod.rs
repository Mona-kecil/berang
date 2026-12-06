//! The paragraph each page was last read at, kept so a return to the page can continue from it.
//!
//! The stored form is the JSON the Mac app has always kept: an object by page address, each holding `index`, `text`,
//! and `date`, in seconds since 1 January 2001. Other keys, such as an older `total`, are ignored.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// How many pages keep a position.
pub const DEFAULT_LIMIT: usize = 200;

/// Characters of a block's text kept to find the block again.
const TEXT_LENGTH: usize = 80;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedPosition {
    pub index: u32,
    /// The start of the block's text, to find the block again if the page changed above it.
    pub text: String,
    pub date: f64,
}

impl SavedPosition {
    pub fn new(index: u32, block_text: &str, date: f64) -> Self {
        Self {
            index,
            text: block_text.chars().take(TEXT_LENGTH).collect(),
            date,
        }
    }

    /// The saved block in `blocks`: the same index if its text still matches, else the matching block nearest to it.
    pub fn index_in<S: AsRef<str>>(&self, blocks: &[S]) -> Option<usize> {
        let index = self.index as usize;
        if blocks
            .get(index)
            .is_some_and(|b| b.as_ref().starts_with(&self.text))
        {
            return Some(index);
        }
        blocks
            .iter()
            .enumerate()
            .filter(|(_, b)| b.as_ref().starts_with(&self.text))
            .map(|(i, _)| i)
            .min_by_key(|i| i.abs_diff(index))
    }
}

/// Reading positions by page address, newest `limit` pages only.
#[derive(Clone, Debug)]
pub struct Positions {
    limit: usize,
    all: BTreeMap<String, SavedPosition>,
}

impl Positions {
    /// The positions in `json`, as `to_json` writes them. Empty when `json` is missing or unreadable.
    pub fn from_json(json: Option<&[u8]>, limit: usize) -> Self {
        let all = json
            .and_then(|j| serde_json::from_slice(j).ok())
            .unwrap_or_default();
        Self { limit, all }
    }

    pub fn to_json(&self) -> Vec<u8> {
        serde_json::to_vec(&self.all).unwrap_or_else(|_| b"{}".to_vec())
    }

    pub fn get(&self, page: &str) -> Option<&SavedPosition> {
        self.all.get(page)
    }

    /// The saved block of `page` in `blocks`, if it has one.
    pub fn resume<S: AsRef<str>>(&self, page: &str, blocks: &[S]) -> Option<usize> {
        self.get(page)?.index_in(blocks)
    }

    pub fn remember(&mut self, page: &str, position: SavedPosition) {
        self.all.insert(page.to_string(), position);
        if self.all.len() > self.limit {
            let mut by_age: Vec<(&String, f64)> =
                self.all.iter().map(|(k, v)| (k, v.date)).collect();
            by_age.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(b.0)));
            let old: Vec<String> = by_age
                .into_iter()
                .skip(self.limit)
                .map(|(k, _)| k.clone())
                .collect();
            for key in old {
                self.all.remove(&key);
            }
        }
    }

    pub fn forget(&mut self, page: &str) {
        self.all.remove(page);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at<'a>(blocks: &[&'a str], i: usize) -> SavedPosition {
        SavedPosition::new(i as u32, blocks[i], 0.0)
    }

    #[test]
    fn finds_the_same_block() {
        let page = ["Title", "First paragraph.", "Second paragraph."];
        assert_eq!(at(&page, 2).index_in(&page), Some(2));
    }

    #[test]
    fn finds_the_block_after_text_was_added_above() {
        let before = ["Title", "Second paragraph."];
        let after = ["Title", "A new notice.", "Second paragraph."];
        assert_eq!(at(&before, 1).index_in(&after), Some(2));
    }

    #[test]
    fn picks_the_repeat_nearest_the_saved_index() {
        let page = ["edit", "One.", "edit", "Two.", "Three.", "edit"];
        let saved = SavedPosition::new(4, "edit", 0.0);
        assert_eq!(saved.index_in(&page), Some(5));
    }

    #[test]
    fn gives_up_when_the_block_is_gone() {
        assert_eq!(
            SavedPosition::new(0, "Removed.", 0.0).index_in(&["Title", "Other."]),
            None
        );
    }

    #[test]
    fn keeps_the_newest_pages_only() {
        let mut positions = Positions::from_json(None, 2);
        for (i, page) in ["a", "b", "c"].iter().enumerate() {
            positions.remember(page, SavedPosition::new(i as u32, "Text.", i as f64));
        }
        assert!(positions.get("a").is_none());
        let reloaded = Positions::from_json(Some(&positions.to_json()), 2);
        assert_eq!(reloaded.get("b").map(|p| p.index), Some(1));
        assert_eq!(reloaded.get("c").map(|p| p.index), Some(2));
    }

    #[test]
    fn reads_positions_saved_with_a_total() {
        let saved = br#"{"page":{"index":5,"text":"Hello","date":0,"total":100}}"#;
        let positions = Positions::from_json(Some(saved), DEFAULT_LIMIT);
        let got = positions.get("page").expect("a position");
        assert_eq!((got.index, got.text.as_str()), (5, "Hello"));
    }

    /// What the Mac app stored before this core did, with the date as Swift's JSONEncoder wrote it.
    #[test]
    fn reads_what_the_swift_app_stored() {
        let saved = br#"{"file:///Users/a/otters.epub":{"date":786288000.5,"index":12,"text":"Otters find prey"}}"#;
        let positions = Positions::from_json(Some(saved), DEFAULT_LIMIT);
        let blocks: Vec<String> = (0..20)
            .map(|i| {
                if i == 12 {
                    "Otters find prey with whiskers.".into()
                } else {
                    format!("Block {i}")
                }
            })
            .collect();
        assert_eq!(
            positions.resume("file:///Users/a/otters.epub", &blocks),
            Some(12)
        );
    }

    #[test]
    fn unreadable_storage_is_empty() {
        assert!(
            Positions::from_json(Some(b"not json"), 5)
                .get("a")
                .is_none()
        );
    }
}
