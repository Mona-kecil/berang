use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Tip {
    Speed,
    SpeedPanel,
    Move,
    More,
    Playback,
    StartOver,
    Text,
    File,
    Area,
    Image,
    Voice,
    Keep,
}

impl Tip {
    const ALL: [Self; 12] = [
        Self::Speed,
        Self::Move,
        Self::More,
        Self::SpeedPanel,
        Self::Playback,
        Self::StartOver,
        Self::Text,
        Self::File,
        Self::Area,
        Self::Image,
        Self::Voice,
        Self::Keep,
    ];

    fn id(self) -> &'static str {
        match self {
            Self::Speed => "speed",
            Self::SpeedPanel => "speed-panel",
            Self::Move => "move",
            Self::More => "more",
            Self::Playback => "playback",
            Self::StartOver => "start-over",
            Self::Text => "type",
            Self::File => "file",
            Self::Area => "area",
            Self::Image => "image",
            Self::Voice => "voice",
            Self::Keep => "keep",
        }
    }

    pub fn text(self) -> &'static str {
        match self {
            Self::Speed => "Scroll over the player to change the speed",
            Self::SpeedPanel => {
                "Click the speed for more choices. Click it again in the panel to go back to 1×."
            }
            Self::Move => "Drag the player to either side of the screen. It stays there.",
            Self::More => "Point at the player to skip or stop",
            Self::Playback => "Click the orange button to pause or keep reading",
            Self::StartOver => "Point at the player to start the file over",
            Self::Text => "Type or paste text, then choose Read Aloud.",
            Self::File => "Drop a file in Berang to open it.",
            Self::Area if cfg!(target_os = "macos") => {
                "Choose Read a Screen Area in the menu bar, then drag over text."
            }
            Self::Area => "Choose Read Screen Area in the tray, then drag over text.",
            Self::Image if cfg!(target_os = "macos") => {
                "Drop a picture of text in Berang to hear it."
            }
            Self::Image => "Open an image, then press Read File to hear its text.",
            Self::Voice => "Press Play in Voices to hear a preview.",
            Self::Keep => "Keep a voice ready longer in Settings.",
        }
    }
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct History {
    pub tips_shown: BTreeMap<String, u8>,
    pub tips_learned: BTreeSet<String>,
}

impl History {
    /// PlayerTips.tla, Eligible and Begin. A learned tip or a fourth showing is skipped.
    pub(crate) fn next(&mut self, file: bool) -> Option<Tip> {
        let tip = Tip::ALL.into_iter().find(|tip| {
            match tip {
                Tip::Move if cfg!(target_os = "linux") => return false,
                Tip::StartOver if !file => return false,
                Tip::Area | Tip::Image if !cfg!(any(target_os = "linux", target_os = "macos")) => {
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
            assert_eq!(history.next(false), Some(Tip::Speed));
        }
        let next = history.next(false).unwrap();
        assert_ne!(next, Tip::Speed);
        assert!(history.learn(next));
        assert!(!history.learn(next));
        assert_ne!(history.next(false), Some(next));
    }

    #[test]
    fn file_tip_waits_for_a_file() {
        let mut history = History::default();
        for tip in Tip::ALL.into_iter().filter(|&tip| tip != Tip::StartOver) {
            history.learn(tip);
        }
        assert_eq!(history.next(false), None);
        assert_eq!(history.next(true), Some(Tip::StartOver));
    }
}
