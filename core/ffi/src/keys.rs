//! Shortcut rules for Swift: the combinations, their wording, and the checks Settings makes before taking one.

use berang_text::keys::{
    self, ComboKey, ComboModifiers, KeyCombo, MacKey, NamedCombo, Refusal, ShortcutSystem, Standard,
};

#[uniffi::remote(Enum)]
pub enum ShortcutSystem {
    MacOs,
    Windows,
    Linux,
}

#[uniffi::remote(Enum)]
pub enum ComboKey {
    Char { text: String },
    Function { number: u8 },
    Escape,
    Space,
    Return,
    Tab,
    Backspace,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    PrintScreen,
    Other { code: u32 },
}

#[uniffi::remote(Record)]
pub struct ComboModifiers {
    pub control: bool,
    pub alt: bool,
    pub shift: bool,
    pub meta: bool,
}

#[uniffi::remote(Record)]
pub struct KeyCombo {
    pub key: ComboKey,
    pub modifiers: ComboModifiers,
}

#[uniffi::remote(Record)]
pub struct NamedCombo {
    pub name: String,
    pub combo: KeyCombo,
}

#[uniffi::remote(Record)]
pub struct MacKey {
    pub key: u32,
    pub modifiers: u32,
}

#[uniffi::remote(Enum)]
pub enum Standard {
    Page,
    Area,
    Faster,
    Slower,
}

/// Berang's own shortcut as first set.
#[uniffi::export]
pub fn standard_combo(which: Standard) -> KeyCombo {
    which.combo()
}

/// As the system's menus show it, such as "⌥ ⇧ ⎋".
#[uniffi::export]
pub fn combo_display(system: ShortcutSystem, combo: KeyCombo) -> String {
    keys::display(system, &combo)
}

/// The key's name: a symbol for special keys on a Mac, otherwise its character on a US layout.
#[uniffi::export]
pub fn combo_key_name(system: ShortcutSystem, key: ComboKey) -> String {
    keys::key_name(system, &key)
}

/// The combination for a macOS virtual key code and Carbon modifier bits.
#[uniffi::export]
pub fn combo_from_carbon(carbon: MacKey) -> KeyCombo {
    keys::from_carbon(carbon)
}

/// The macOS key code and Carbon modifier bits, or nothing for a key a Mac doesn't have.
#[uniffi::export]
pub fn combo_to_carbon(combo: KeyCombo) -> Option<MacKey> {
    keys::to_carbon(&combo)
}

/// Why `combo` can't be a shortcut, worded for Settings, or nothing if it can. `found` is what the system reports
/// as taken, which only macOS can list.
#[uniffi::export]
pub fn shortcut_refusal(
    system: ShortcutSystem,
    combo: KeyCombo,
    others: Vec<NamedCombo>,
    found: Vec<KeyCombo>,
) -> Option<String> {
    keys::refusal(system, &combo, &others, &found).map(|refusal| refusal.message(system, &combo))
}

/// What Settings says when the system turns down a combination another app holds.
#[uniffi::export]
pub fn another_app_message(system: ShortcutSystem, combo: KeyCombo) -> String {
    Refusal::AnotherApp.message(system, &combo)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn combo(text: &str, modifiers: &str) -> KeyCombo {
        KeyCombo {
            key: ComboKey::Char { text: text.into() },
            modifiers: ComboModifiers::of(modifiers),
        }
    }

    #[test]
    fn copy_is_refused_with_todays_message() {
        let copy = combo("C", "m");
        let message = shortcut_refusal(ShortcutSystem::MacOs, copy, vec![], vec![]);
        assert_eq!(message.unwrap(), "Every app uses ⌘ C for Copy.");
    }

    #[test]
    fn the_same_shortcut_twice_is_refused_with_todays_message() {
        let page = standard_combo(Standard::Page);
        let others = vec![NamedCombo {
            name: "Read this page".into(),
            combo: page.clone(),
        }];
        let message = shortcut_refusal(ShortcutSystem::MacOs, page, others, vec![]);
        assert_eq!(message.unwrap(), "Read this page already uses ⌥ ⎋.");
    }

    #[test]
    fn a_key_with_no_modifier_is_refused_with_todays_message() {
        let message = shortcut_refusal(ShortcutSystem::MacOs, combo("R", ""), vec![], vec![]);
        assert_eq!(message.unwrap(), "Add ⌘, ⌥ or ⌃ to the key.");
    }

    #[test]
    fn another_app_message_names_the_combination() {
        let page = standard_combo(Standard::Page);
        assert_eq!(
            another_app_message(ShortcutSystem::MacOs, page),
            "Another app uses ⌥ ⎋."
        );
    }

    #[test]
    fn carbon_codes_cross_the_boundary() {
        let carbon = combo_to_carbon(standard_combo(Standard::Area)).unwrap();
        assert_eq!(combo_from_carbon(carbon), standard_combo(Standard::Area));
    }
}
