//! Keyboard shortcuts: a key and its modifiers, and the rules for refusing one (model/Shortcuts.tla, Check).

mod display;
mod lists;
mod mac;

pub use display::{display, key_name};
pub use lists::{app_commands, system_shortcuts};
pub use mac::{MacKey, from_carbon, to_carbon};

#[cfg(test)]
mod tests;

/// The system whose shortcuts and wording apply.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShortcutSystem {
    MacOs,
    Windows,
    Linux,
}

/// A key, named as a US keyboard has it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ComboKey {
    /// A letter, digit or punctuation mark, in capitals such as "A".
    Char {
        text: String,
    },
    /// F1 to F20.
    Function {
        number: u8,
    },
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
    /// A key with no name here, by its macOS key code.
    Other {
        code: u32,
    },
}

/// `alt` is Option on a Mac, and `meta` is Command, the Windows key or Super.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ComboModifiers {
    pub control: bool,
    pub alt: bool,
    pub shift: bool,
    pub meta: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct KeyCombo {
    pub key: ComboKey,
    pub modifiers: ComboModifiers,
}

/// Another of Berang's shortcuts, by name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedCombo {
    pub name: String,
    pub combo: KeyCombo,
}

/// Berang's own shortcuts as first set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standard {
    Page,
    Area,
    Faster,
    Slower,
}

impl ComboKey {
    pub fn character(text: &str) -> Self {
        Self::Char {
            text: text.to_uppercase(),
        }
    }
}

impl ComboModifiers {
    /// From letters: c control, a alt, s shift, m meta.
    pub fn of(letters: &str) -> Self {
        Self {
            control: letters.contains('c'),
            alt: letters.contains('a'),
            shift: letters.contains('s'),
            meta: letters.contains('m'),
        }
    }

    fn strong(self) -> bool {
        self.control || self.alt || self.meta
    }
}

impl KeyCombo {
    pub fn new(key: ComboKey, modifiers: &str) -> Self {
        Self {
            key,
            modifiers: ComboModifiers::of(modifiers),
        }
    }

    fn is_function_key(&self) -> bool {
        matches!(self.key, ComboKey::Function { .. })
    }
}

impl Standard {
    /// ⌥ ⇧ . and ⌥ ⇧ , are YouTube's ⇧ > and ⇧ <. Berang holds them only while reading, as ⌥ ⇧ . otherwise types "˘".
    pub fn combo(self) -> KeyCombo {
        match self {
            Self::Page => KeyCombo::new(ComboKey::Escape, "a"),
            Self::Area => KeyCombo::new(ComboKey::Escape, "as"),
            Self::Faster => KeyCombo::new(ComboKey::character("."), "as"),
            Self::Slower => KeyCombo::new(ComboKey::character(","), "as"),
        }
    }
}

/// Why a combination can't be a shortcut, as Settings shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    NeedsModifier,
    OtherShortcut(String),
    System(Option<String>),
    EveryApp(String),
    AnotherApp,
}

impl Refusal {
    pub fn message(&self, system: ShortcutSystem, combo: &KeyCombo) -> String {
        let shown = display(system, combo);
        let owner = match system {
            ShortcutSystem::MacOs => "macOS",
            ShortcutSystem::Windows => "Windows",
            ShortcutSystem::Linux => "Your desktop",
        };
        match self {
            Self::NeedsModifier => match system {
                ShortcutSystem::MacOs => "Add ⌘, ⌥ or ⌃ to the key.",
                ShortcutSystem::Windows => "Add Ctrl, Alt or Win to the key.",
                ShortcutSystem::Linux => "Add Ctrl, Alt or Super to the key.",
            }
            .to_string(),
            Self::OtherShortcut(name) => format!("{name} already uses {shown}."),
            Self::System(Some(feature)) => format!("{owner} uses {shown} for {feature}."),
            Self::System(None) => format!("{owner} uses {shown}."),
            Self::EveryApp(command) => format!("Every app uses {shown} for {command}."),
            Self::AnotherApp => format!("Another app uses {shown}."),
        }
    }
}

/// The checks made before asking the system for a combination. `found` is the combinations the system reports as
/// taken, which only macOS can list. Windows and Linux have no such list, so their known shortcuts are always refused.
pub fn refusal(
    system: ShortcutSystem,
    combo: &KeyCombo,
    others: &[NamedCombo],
    found: &[KeyCombo],
) -> Option<Refusal> {
    if !combo.modifiers.strong() && !combo.is_function_key() {
        return Some(Refusal::NeedsModifier);
    }
    if let Some(other) = others.iter().find(|other| other.combo == *combo) {
        return Some(Refusal::OtherShortcut(other.name.clone()));
    }
    let known = system_shortcuts(system)
        .into_iter()
        .find(|(listed, _)| listed == combo);
    let enforced = system != ShortcutSystem::MacOs && known.is_some();
    if found.contains(combo) || enforced {
        return Some(Refusal::System(
            known.map(|(_, feature)| feature.to_string()),
        ));
    }
    app_commands(system)
        .into_iter()
        .find(|(listed, _)| listed == combo)
        .map(|(_, command)| Refusal::EveryApp(command.to_string()))
}
