use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Tip {
    /// Read from a selection, while reading.
    Jump,
    Speed,
    SpeedPanel,
    Move,
    More,
    Playback,
    StartOver,
    File,
    Area,
    Image,
    Voice,
    Keep,
}

impl Tip {
    const ALL: [Self; 12] = [
        Self::Jump,
        Self::Speed,
        Self::Move,
        Self::More,
        Self::SpeedPanel,
        Self::Playback,
        Self::StartOver,
        Self::File,
        Self::Area,
        Self::Image,
        Self::Voice,
        Self::Keep,
    ];

    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Jump => "jump",
            Self::Speed => "speed",
            Self::SpeedPanel => "speed-panel",
            Self::Move => "move",
            Self::More => "more",
            Self::Playback => "playback",
            Self::StartOver => "start-over",
            Self::File => "file",
            Self::Area => "area",
            Self::Image => "image",
            Self::Voice => "voice",
            Self::Keep => "keep",
        }
    }

    /// The tip's words. Where a shortcut works, the tip names its keys, and never breaks them across lines.
    pub fn text(self, keys: &Keys) -> String {
        let words = match self {
            Self::Jump => keys.page.as_ref().map(|page| {
                format!("To read from somewhere else, select it and press {page}")
            }),
            Self::Area => keys
                .area
                .as_ref()
                .map(|area| format!("To read part of the screen, press {area} and drag over it")),
            Self::Speed => keys.faster.as_ref().zip(keys.slower.as_ref()).map(
                |(faster, slower)| {
                    format!(
                        "Scroll over the player to change the speed, or press {faster} to go faster and {slower} to go slower"
                    )
                },
            ),
            _ => None,
        };
        words.unwrap_or_else(|| self.words().to_owned())
    }

    fn words(self) -> &'static str {
        match self {
            Self::Jump => "To read from somewhere else, select it and press the read shortcut",
            Self::Speed => "Scroll over the player to change the speed",
            Self::SpeedPanel => {
                "Click the speed for more choices. Click it again in the panel to go back to 1×."
            }
            Self::Move => "Drag the player to either side of the screen. It stays there.",
            Self::More => "Point at the player to skip or stop",
            Self::Playback => "Click the orange button to pause or keep reading",
            Self::StartOver => "Point at the player to start the file over",
            Self::File => "Drop a file in Berang to open it.",
            Self::Area if cfg!(target_os = "macos") => {
                "Choose Read a Screen Area in the menu bar, then drag over text."
            }
            Self::Area => "Choose Read Screen Area in the tray, then drag over text.",
            Self::Image if cfg!(target_os = "macos") => {
                "Drop a picture of text in Berang to hear it."
            }
            Self::Image => "Open an image, then press Read aloud to hear its text.",
            Self::Voice => "Press Play in Voices to hear a preview.",
            Self::Keep => "Keep a voice ready longer in Settings.",
        }
    }
}

/// The keys of the shortcuts that work, as shown, for the tips that name them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Keys {
    pub page: Option<String>,
    pub area: Option<String>,
    pub faster: Option<String>,
    pub slower: Option<String>,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct History {
    pub tips_shown: BTreeMap<String, u8>,
    pub tips_learned: BTreeSet<String>,
}

impl History {
    /// PlayerTips.tla, Eligible and Begin. A learned tip or a fourth showing is skipped. `app`: whether the reading is
    /// of an app's page, where text can be selected to jump to.
    pub(crate) fn next(&mut self, file: bool, app: bool) -> Option<Tip> {
        let tip = Tip::ALL.into_iter().find(|tip| {
            match tip {
                Tip::Jump if !(app && cfg!(target_os = "macos")) => return false,
                Tip::Move if cfg!(target_os = "linux") => return false,
                Tip::StartOver if !file => return false,
                Tip::Area | Tip::Image
                    if !cfg!(any(
                        target_os = "linux",
                        target_os = "macos",
                        target_os = "windows"
                    )) =>
                {
                    return false;
                }
                _ => {}
            }
            !self.tips_learned.contains(tip.id())
                && self.tips_shown.get(tip.id()).copied().unwrap_or(0) < 3
        })?;
        *self.tips_shown.entry(tip.id().into()).or_default() += 1;
        Some(tip)
    }

    /// PlayerTips.tla, Learn. Use and dismissal retire the same tip.
    pub(crate) fn learn(&mut self, tip: Tip) -> bool {
        self.tips_learned.insert(tip.id().into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retires_after_learning_or_three_showings() {
        let mut history = History::default();
        for _ in 0..3 {
            assert_eq!(history.next(false, false), Some(Tip::Speed));
        }
        let next = history.next(false, false).unwrap();
        assert_ne!(next, Tip::Speed);
        assert!(history.learn(next));
        assert!(!history.learn(next));
        assert_ne!(history.next(false, false), Some(next));
    }

    #[test]
    fn file_tip_waits_for_a_file() {
        let mut history = History::default();
        for tip in Tip::ALL.into_iter().filter(|&tip| tip != Tip::StartOver) {
            history.learn(tip);
        }
        assert_eq!(history.next(false, false), None);
        assert_eq!(history.next(true, false), Some(Tip::StartOver));
    }

    #[test]
    fn the_jump_tip_is_for_an_apps_page_on_the_mac() {
        let mut history = History::default();
        let first = history.next(false, true);
        assert_eq!(first == Some(Tip::Jump), cfg!(target_os = "macos"));
        let mut history = History::default();
        assert_ne!(history.next(true, false), Some(Tip::Jump));
    }

    #[test]
    fn tips_name_the_keys_that_work() {
        let keys = Keys {
            page: Some("⌥ ⎋".into()),
            area: Some("⌥ ⇧ ⎋".into()),
            faster: Some("⌥ ⇧ .".into()),
            slower: Some("⌥ ⇧ ,".into()),
        };
        assert_eq!(
            Tip::Jump.text(&keys),
            "To read from somewhere else, select it and press ⌥ ⎋"
        );
        assert_eq!(
            Tip::Area.text(&keys),
            "To read part of the screen, press ⌥ ⇧ ⎋ and drag over it"
        );
        assert_eq!(
            Tip::Speed.text(&keys),
            "Scroll over the player to change the speed, or press ⌥ ⇧ . to go faster and ⌥ ⇧ , to go slower"
        );
        assert_eq!(
            Tip::Speed.text(&Keys::default()),
            "Scroll over the player to change the speed"
        );
    }
}
