//! The first launch of this app over the Swift app (docs/cross-platform-plan.md, M3): what the Swift app saved in its
//! defaults is taken once, so a user keeps their voice, speed, positions, shortcuts, and tips. It never overwrites
//! what this app has saved since: the choices only fill a settings file that is not there yet, and the rest is merged
//! (model/CarryOver.tla: KeepGpuiChoices, MergeByDate, MarkLast). The positions are written first and the settings,
//! with the mark that this ran, last, so a launch that crashed in between takes everything again.

use std::collections::BTreeMap;

use berang_text::positions::{DEFAULT_LIMIT, Positions, SavedPosition};

use super::{Data, Preferences, SETTINGS};
use crate::log;
use crate::platform::macos::swift_settings::{self, Saved, Side};

impl Data {
    /// Takes the Swift app's saved settings if this app hasn't yet. A failed read leaves the choice for the next
    /// launch.
    pub(super) fn carry_over(&mut self) {
        if self.preferences.carried_over {
            return;
        }
        match swift_settings::read() {
            Ok(saved) => self.carry_over_from(&saved),
            Err(error) => log(&format!(
                "Couldn't read the Swift app's settings: {error:#}"
            )),
        }
    }

    pub(super) fn carry_over_from(&mut self, saved: &Saved) {
        let fresh = !self.root.join(SETTINGS).exists();
        self.preferences.absorb(saved, fresh);
        if let Some(theirs) = &saved.positions
            && let Some(merged) = merge_positions(self.positions().as_deref(), theirs)
        {
            self.store_positions(&merged);
        }
        self.preferences.carried_over = true;
        self.store_preferences();
        log(&format!(
            "took the Swift app's settings (present: {}, fresh: {fresh})",
            saved.present
        ));
    }
}

impl Preferences {
    /// `fresh`: this app has saved no settings yet, so the Swift app's are the user's choices. Otherwise the choices
    /// stay as they are, and only what can't conflict is added: what was learned, shown, and asked, the shortcuts
    /// not changed here, and the player's place if none is saved.
    pub(super) fn absorb(&mut self, saved: &Saved, fresh: bool) {
        if fresh {
            if let (Some(engine), Some(voice)) = (&saved.engine, &saved.voice)
                && let Some(engine) = engine_name(engine)
            {
                self.engine = engine.into();
                self.voice.clone_from(voice);
            }
            if let Some(speed) = saved.speed {
                self.speed = speed;
            }
            if let Some(seconds) = saved.keep_seconds {
                self.keep_seconds = seconds;
            }
        }
        self.has_read |= saved.has_read;
        self.asked_screen_recording |= saved.asked_screen_recording;
        self.tips
            .tips_learned
            .extend(saved.tips_learned.iter().cloned());
        for (id, count) in &saved.tips_shown {
            let shown = self.tips.tips_shown.entry(id.clone()).or_default();
            *shown = (*shown).max(*count);
        }
        for (action, combo) in &saved.shortcuts {
            self.shortcuts.entry(action.clone()).or_insert(*combo);
        }
        if let Some(spot) = &saved.player_spot
            && self.player_spots.is_empty()
        {
            self.player_spots
                .remember_swift_spot(&spot.display, spot.side == Side::Left, spot.y);
        }
    }
}

/// The Swift app saves the engine in lowercase.
fn engine_name(swift: &str) -> Option<&'static str> {
    crate::voices::ENGINES
        .into_iter()
        .map(crate::voices::engine_name)
        .find(|name| name.eq_ignore_ascii_case(swift))
}

/// The positions of both apps, the later reading of each page winning. `None` if the Swift app's can't be read.
fn merge_positions(mine: Option<&[u8]>, theirs: &[u8]) -> Option<Vec<u8>> {
    let theirs: BTreeMap<String, SavedPosition> = serde_json::from_slice(theirs).ok()?;
    let mut positions = Positions::from_json(mine, DEFAULT_LIMIT);
    for (page, position) in theirs {
        if positions
            .get(&page)
            .is_none_or(|mine| mine.date < position.date)
        {
            positions.remember(&page, position);
        }
    }
    Some(positions.to_json())
}

#[cfg(test)]
mod tests {
    use berang_session::{Engine, Voice};

    use super::*;
    use crate::platform::macos::swift_settings::{parse, tests::EXPORT};
    use crate::shortcuts::Saved as Shortcut;

    fn data(root: &std::path::Path) -> Data {
        Data::at(root.into(), root.join("Phonon"))
    }

    fn swift() -> Saved {
        parse(EXPORT.as_bytes()).unwrap()
    }

    #[test]
    fn a_first_launch_takes_every_choice() {
        let root = tempfile::tempdir().unwrap();
        let mut data = data(root.path());
        data.carry_over_from(&swift());

        let saved = &data.preferences;
        assert_eq!(
            (saved.engine.as_str(), saved.voice.as_str()),
            ("Kitten", "eleanor")
        );
        assert_eq!((saved.speed, saved.keep_seconds), (1.5, 600));
        assert!(saved.has_read && saved.asked_screen_recording && saved.carried_over);
        assert_eq!(saved.tips.tips_learned.len(), 2);
        assert_eq!(saved.tips.tips_shown["area"], 3);
        assert_eq!(
            saved.shortcuts["page"],
            Shortcut {
                key: 49,
                modifiers: 256
            }
        );
        assert_eq!(
            serde_json::to_value(&saved.player_spots).unwrap(),
            serde_json::json!({
                "preferred": "1e2d5ab3-0000-0000-0000-000000000001",
                "spots": { "1e2d5ab3-0000-0000-0000-000000000001": { "side": "left", "top": 0.25 } },
            })
        );
        let positions: serde_json::Value =
            serde_json::from_slice(&data.positions().unwrap()).unwrap();
        assert_eq!(positions["https://a.test/x"]["index"], 3);

        let reopened = super::super::Data::at(root.path().into(), root.path().join("Phonon"));
        assert!(reopened.preferences.carried_over);
        assert_eq!(reopened.preferences.speed, 1.5);
        assert_eq!(
            reopened.voice(),
            Voice {
                engine: Engine::Kitten,
                name: "eleanor".into()
            }
        );
    }

    #[test]
    fn a_swift_app_that_never_chose_a_voice_leaves_the_start_to_what_is_installed() {
        let mut saved = swift();
        (saved.engine, saved.voice) = (None, None);

        let fresh = tempfile::tempdir().unwrap();
        let mut new = data(fresh.path());
        new.carry_over_from(&saved);
        assert_eq!(
            new.voice(),
            Voice {
                engine: Engine::Phonon,
                name: "Delia".into()
            }
        );

        let with_kitten = tempfile::tempdir().unwrap();
        super::super::tests::install_kitten(with_kitten.path());
        let mut kept = data(with_kitten.path());
        kept.carry_over_from(&saved);
        assert_eq!(
            kept.voice(),
            Voice {
                engine: Engine::Kitten,
                name: "eleanor".into()
            }
        );
    }

    #[test]
    fn the_swift_apps_voice_and_speed_never_replace_ones_saved_here() {
        let root = tempfile::tempdir().unwrap();
        let mut first = data(root.path());
        first.preferences.speed = 2.0;
        first.preferences.keep_seconds = 30;
        first.preferences.shortcuts.insert(
            "page".into(),
            Shortcut {
                key: 1,
                modifiers: 2,
            },
        );
        first.store_preferences();

        let mut data = data(root.path());
        data.carry_over_from(&swift());
        let saved = &data.preferences;
        assert_eq!((saved.speed, saved.keep_seconds), (2.0, 30));
        assert!(saved.engine.is_empty());
        assert_eq!(
            saved.shortcuts["page"],
            Shortcut {
                key: 1,
                modifiers: 2
            }
        );
        assert_eq!(
            saved.shortcuts["faster"],
            Shortcut {
                key: 47,
                modifiers: 2096
            }
        );
        assert!(saved.tips.tips_learned.contains("more"));
        assert!(saved.carried_over);
    }

    #[test]
    fn the_later_reading_of_each_page_wins() {
        let mine = br#"{"https://a.test/x":{"index":9,"text":"New","date":5.0},
            "https://a.test/y":{"index":1,"text":"Mine","date":2.0}}"#;
        let theirs = br#"{"https://a.test/x":{"index":3,"text":"Old","date":1.5},
            "https://a.test/z":{"index":4,"text":"Theirs","date":1.0},
            "file:///tmp/a%20b.pdf":{"index":7,"text":"File","date":9.0,"total":20}}"#;
        let merged = merge_positions(Some(mine), theirs).unwrap();
        let merged: BTreeMap<String, SavedPosition> = serde_json::from_slice(&merged).unwrap();
        assert_eq!(merged["https://a.test/x"].index, 9);
        assert_eq!(merged["https://a.test/y"].text, "Mine");
        assert_eq!(merged["https://a.test/z"].text, "Theirs");
        assert_eq!(merged["file:///tmp/a%20b.pdf"].index, 7);
        assert!(merge_positions(None, b"nonsense").is_none());
    }

    #[test]
    fn carrying_over_twice_changes_nothing() {
        let root = tempfile::tempdir().unwrap();
        let mut data = data(root.path());
        data.carry_over_from(&swift());
        data.preferences.speed = 2.5;
        data.store_preferences();
        let positions = data.positions();

        let mut again = super::super::Data::at(root.path().into(), root.path().join("Phonon"));
        again.carry_over();
        assert_eq!(again.preferences.speed, 2.5);
        assert_eq!(again.positions(), positions);
    }

    #[test]
    fn no_swift_app_leaves_the_standards() {
        let root = tempfile::tempdir().unwrap();
        let mut data = data(root.path());
        data.carry_over_from(
            &parse(crate::platform::macos::swift_settings::tests::EMPTY.as_bytes()).unwrap(),
        );
        assert_eq!(data.preferences.speed, 1.0);
        assert_eq!(data.preferences.keep_seconds, 300);
        assert!(data.positions().is_none());
        assert!(data.preferences.carried_over);
    }
}
