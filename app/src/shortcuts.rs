//! The global shortcuts, saved and registered, and changing them, as model/Shortcuts.tla checks. Mirrors
//! `Shortcuts.swift`. The system's side, holding a key combination, is a [`Keyboard`]: Carbon hot keys on the Mac.
//!
//! - A change registers the new combination before it lets go of the old one (`SafeOrder`), so a shortcut that works
//!   keeps working whether the change succeeds or fails.
//! - Only a registered combination is saved, so the next launch registers the same ones.
//! - The speed shortcuts are held only while the player shows. One recorded while it doesn't is registered, to learn
//!   whether it can be, and let go at once (`Release`).
//! - While recording, pressing a combination Berang holds records it instead of reading or changing the speed.
//! - macOS lets several apps register one combination and sends its presses to the latest, so registering would take
//!   a combination from another app without failing. While recording, Berang watches the keyboard instead (`Watch`):
//!   a press seen there that never reaches Berang went to macOS or another app, and is refused.

#![cfg_attr(
    not(target_os = "macos"),
    allow(
        dead_code,
        reason = "only the Mac app holds shortcuts; other systems run its tests"
    )
)]

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::{Duration, Instant};

use berang_text::keys::{
    ComboKey, KeyCombo, MacKey, NamedCombo, Refusal, ShortcutSystem, Standard, display,
    from_carbon, refusal, to_carbon,
};
use serde::{Deserialize, Serialize};

/// How long after a key press Berang waits for the press to arrive as a hot key before it takes it for another
/// app's.
pub const DELIVERY: Duration = Duration::from_millis(250);
/// A press that reached Berang this long before the keyboard watcher saw it still counts as the same press.
const SLACK: Duration = Duration::from_millis(50);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Action {
    Page,
    Area,
    Faster,
    Slower,
}

impl Action {
    pub const ALL: [Self; 4] = [Self::Page, Self::Area, Self::Faster, Self::Slower];

    pub fn title(self) -> &'static str {
        match self {
            Self::Page => "Read this page",
            Self::Area => "Read a screen area",
            Self::Faster => "Read faster",
            Self::Slower => "Read slower",
        }
    }

    /// The name settings are saved under.
    pub fn id(self) -> &'static str {
        match self {
            Self::Page => "page",
            Self::Area => "area",
            Self::Faster => "faster",
            Self::Slower => "slower",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|action| action.id() == id)
    }

    pub fn standard(self) -> KeyCombo {
        match self {
            Self::Page => Standard::Page,
            Self::Area => Standard::Area,
            Self::Faster => Standard::Faster,
            Self::Slower => Standard::Slower,
        }
        .combo()
    }

    /// Whether Berang holds the shortcut only while the player shows, so the rest of the time its keys reach the app
    /// in front.
    pub fn while_reading(self) -> bool {
        matches!(self, Self::Faster | Self::Slower)
    }
}

/// What the system's keyboard tells Berang.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// A combination Berang holds was pressed.
    Pressed(Action),
    /// The keyboard watcher saw a key press, whoever receives it.
    Seen(KeyCombo, Instant),
}

/// Holding key combinations for the system.
pub trait Keyboard {
    /// A combination held. Dropping it lets go of the combination.
    type Hold;

    /// Holds `combo` for `action`, even over another app, or none when the system refuses.
    fn hold(&mut self, action: Action, combo: &KeyCombo) -> Option<Self::Hold>;

    /// The combinations the system keeps for itself and has turned on.
    fn found(&self) -> Vec<KeyCombo>;

    /// Starts or stops reporting every key press as [`Message::Seen`].
    fn watch(&mut self, on: bool);
}

pub struct Shortcuts<K: Keyboard> {
    system: ShortcutSystem,
    keys: K,
    combos: HashMap<Action, KeyCombo>,
    holds: HashMap<Action, K::Hold>,
    working: BTreeSet<Action>,
    /// Why the last combination offered for a shortcut was refused, or why it doesn't work.
    notes: HashMap<Action, String>,
    recording: Option<Action>,
    /// The last combination that reached Berang while recording.
    received: Option<(KeyCombo, Instant)>,
    /// Whether the player shows, which holds the speed shortcuts.
    reading: bool,
}

impl<K: Keyboard> Shortcuts<K> {
    /// The saved combinations, registered at launch, even over another app.
    pub fn new(system: ShortcutSystem, keys: K, saved: &BTreeMap<Action, KeyCombo>) -> Self {
        let mut shortcuts = Self {
            system,
            keys,
            combos: Action::ALL
                .into_iter()
                .map(|action| {
                    let combo = saved.get(&action).cloned();
                    (action, combo.unwrap_or_else(|| action.standard()))
                })
                .collect(),
            holds: HashMap::new(),
            working: Action::ALL.into_iter().collect(),
            notes: HashMap::new(),
            recording: None,
            received: None,
            reading: false,
        };
        for action in Action::ALL.into_iter().filter(|a| !a.while_reading()) {
            shortcuts.register(action);
        }
        shortcuts
    }

    pub fn combo(&self, action: Action) -> &KeyCombo {
        &self.combos[&action]
    }

    /// As the system's menus show it, such as "⌥ ⎋".
    pub fn shown(&self, action: Action) -> String {
        display(self.system, self.combo(action))
    }

    pub fn is_working(&self, action: Action) -> bool {
        self.working.contains(&action)
    }

    pub fn note(&self, action: Action) -> Option<&str> {
        self.notes.get(&action).map(String::as_str)
    }

    pub fn recording(&self) -> Option<Action> {
        self.recording
    }

    /// Whether a shortcut doesn't work.
    pub fn needs_attention(&self) -> bool {
        self.working.len() < Action::ALL.len()
    }

    pub fn is_customized(&self) -> bool {
        Action::ALL
            .into_iter()
            .any(|action| self.combos[&action] != action.standard())
    }

    /// The combinations that differ from the standard ones, for saving.
    pub fn custom(&self) -> BTreeMap<Action, KeyCombo> {
        Action::ALL
            .into_iter()
            .filter(|action| self.combos[action] != action.standard())
            .map(|action| (action, self.combos[&action].clone()))
            .collect()
    }

    /// Registers the saved combination, even over another app, as at launch or when reading starts.
    fn register(&mut self, action: Action) {
        let combo = self.combos[&action].clone();
        if let Some(hold) = self.keys.hold(action, &combo) {
            self.holds.insert(action, hold);
            self.working.insert(action);
        } else {
            self.holds.remove(&action);
            self.working.remove(&action);
            self.notes.insert(
                action,
                format!(
                    "Another app took {}. Pick another.",
                    display(self.system, &combo)
                ),
            );
        }
    }

    /// The player shows, or stops showing: the speed shortcuts are held while it does. Whether that changed anything.
    pub fn set_reading(&mut self, reading: bool) -> bool {
        if self.reading == reading {
            return false;
        }
        self.reading = reading;
        for action in Action::ALL.into_iter().filter(|a| a.while_reading()) {
            if reading {
                self.register(action);
            } else {
                self.holds.remove(&action);
            }
        }
        true
    }

    /// Restores each shortcut to its standard combination, keeping any working shortcut if a standard one can't
    /// register (SafeOrder and Release).
    pub fn reset_to_defaults(&mut self) {
        self.cancel_recording();
        for action in Action::ALL {
            let combo = action.standard();
            if self.combos[&action] == combo {
                continue;
            }
            let Some(hold) = self.keys.hold(action, &combo) else {
                self.notes.insert(action, another_app(self.system, &combo));
                continue;
            };
            self.keep(action, hold);
            self.combos.insert(action, combo);
            self.working.insert(action);
            self.notes.remove(&action);
        }
    }

    /// The old hold, now replaced, lets go of its combination. A speed shortcut lets go of the new one too while the
    /// player doesn't show.
    fn keep(&mut self, action: Action, hold: K::Hold) {
        if action.while_reading() && !self.reading {
            self.holds.remove(&action);
        } else {
            self.holds.insert(action, hold);
        }
    }

    pub fn start_recording(&mut self, action: Action) {
        self.recording = Some(action);
        if self.is_working(action) {
            self.notes.remove(&action);
        }
        self.keys.watch(true);
    }

    pub fn cancel_recording(&mut self) {
        if let Some(action) = self.recording
            && self.is_working(action)
        {
            self.notes.remove(&action);
        }
        self.finish_recording();
    }

    fn finish_recording(&mut self) {
        self.recording = None;
        self.keys.watch(false);
    }

    /// A press the keyboard watcher saw at `seen`. If it hasn't reached Berang by [`DELIVERY`] later, something else
    /// took it.
    pub fn unreceived(&mut self, combo: &KeyCombo, seen: Instant) {
        let Some(action) = self.recording else {
            return;
        };
        let since = seen.checked_sub(SLACK).unwrap_or(seen);
        if self
            .received
            .as_ref()
            .is_some_and(|(received, at)| received == combo && *at >= since)
        {
            return;
        }
        let note = self.refusal_of(combo, action).unwrap_or_else(|| {
            format!("macOS or another app uses {}.", display(self.system, combo))
        });
        self.notes.insert(action, note);
    }

    /// A hot key Berang holds was pressed: the action to take, or none while recording, when it is recorded instead.
    pub fn pressed(&mut self, action: Action) -> Option<Action> {
        if self.recording.is_some() {
            let combo = self.combos[&action].clone();
            self.offer(&combo);
            None
        } else {
            Some(action)
        }
    }

    fn refusal_of(&self, combo: &KeyCombo, action: Action) -> Option<String> {
        let others: Vec<NamedCombo> = Action::ALL
            .into_iter()
            .filter(|other| *other != action)
            .map(|other| NamedCombo {
                name: other.title().to_owned(),
                combo: self.combos[&other].clone(),
            })
            .collect();
        refusal(self.system, combo, &others, &self.keys.found())
            .map(|refusal| refusal.message(self.system, combo))
    }

    /// A combination typed, or one of Berang's pressed, while recording. Whether it was taken: the settings changed.
    pub fn offer(&mut self, combo: &KeyCombo) -> bool {
        let Some(action) = self.recording else {
            return false;
        };
        self.received = Some((combo.clone(), Instant::now()));
        if *combo == self.combos[&action] && self.is_working(action) {
            self.finish_recording();
            self.notes.remove(&action);
            return false;
        }
        if let Some(refused) = self.refusal_of(combo, action) {
            self.notes.insert(action, refused);
            return false;
        }
        // The new combination is registered before the old one is let go of.
        let Some(hold) = self.keys.hold(action, combo) else {
            self.notes.insert(action, another_app(self.system, combo));
            return false;
        };
        self.keep(action, hold);
        self.combos.insert(action, combo.clone());
        self.working.insert(action);
        self.notes.remove(&action);
        self.finish_recording();
        true
    }
}

fn another_app(system: ShortcutSystem, combo: &KeyCombo) -> String {
    Refusal::AnotherApp.message(system, combo)
}

/// A combination as saved in settings, in Carbon's terms, as the Swift app saves it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Saved {
    pub key: u32,
    pub modifiers: u32,
}

/// The settings to save for the combinations that differ from the standard ones, by action.
pub fn save(custom: &BTreeMap<Action, KeyCombo>) -> BTreeMap<String, Saved> {
    custom
        .iter()
        .filter_map(|(action, combo)| {
            let MacKey { key, modifiers } = to_carbon(combo)?;
            Some((action.id().to_owned(), Saved { key, modifiers }))
        })
        .collect()
}

/// The combinations in saved settings. A name Berang doesn't know is left out.
pub fn load(saved: &BTreeMap<String, Saved>) -> BTreeMap<Action, KeyCombo> {
    saved
        .iter()
        .filter_map(|(id, saved)| {
            let combo = from_carbon(MacKey {
                key: saved.key,
                modifiers: saved.modifiers,
            });
            Some((Action::from_id(id)?, combo))
        })
        .collect()
}

/// The keys as the tray menu's accelerators spell them, such as `Alt+Escape`, or none for a key that has no spelling.
pub fn accelerator(combo: &KeyCombo) -> Option<String> {
    let key = match &combo.key {
        ComboKey::Char { text } if text.len() == 1 => {
            let character = text.chars().next()?;
            match character {
                'A'..='Z' => format!("Key{character}"),
                _ => text.clone(),
            }
        }
        ComboKey::Function { number } => format!("F{number}"),
        ComboKey::Escape => "Escape".into(),
        ComboKey::Space => "Space".into(),
        ComboKey::Return => "Enter".into(),
        ComboKey::Tab => "Tab".into(),
        _ => return None,
    };
    let m = combo.modifiers;
    let mut parts = Vec::new();
    for (on, name) in [
        (m.control, "Ctrl"),
        (m.alt, "Alt"),
        (m.shift, "Shift"),
        (m.meta, "Cmd"),
    ] {
        if on {
            parts.push(name.to_owned());
        }
    }
    parts.push(key);
    Some(parts.join("+"))
}

#[cfg(test)]
mod tests;
