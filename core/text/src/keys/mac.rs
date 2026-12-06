//! Carbon's terms, as the Mac app registers global shortcuts and reads key events.

use super::{ComboKey, ComboModifiers, KeyCombo};

const CMD: u32 = 256;
const SHIFT: u32 = 512;
const OPTION: u32 = 2048;
const CONTROL: u32 = 4096;

const CHARS: &[(u32, &str)] = &[
    (0, "A"),
    (11, "B"),
    (8, "C"),
    (2, "D"),
    (14, "E"),
    (3, "F"),
    (5, "G"),
    (4, "H"),
    (34, "I"),
    (38, "J"),
    (40, "K"),
    (37, "L"),
    (46, "M"),
    (45, "N"),
    (31, "O"),
    (35, "P"),
    (12, "Q"),
    (15, "R"),
    (1, "S"),
    (17, "T"),
    (32, "U"),
    (9, "V"),
    (13, "W"),
    (7, "X"),
    (16, "Y"),
    (6, "Z"),
    (29, "0"),
    (18, "1"),
    (19, "2"),
    (20, "3"),
    (21, "4"),
    (23, "5"),
    (22, "6"),
    (26, "7"),
    (28, "8"),
    (25, "9"),
    (27, "-"),
    (24, "="),
    (33, "["),
    (30, "]"),
    (41, ";"),
    (39, "'"),
    (43, ","),
    (47, "."),
    (44, "/"),
    (42, "\\"),
    (50, "`"),
];

const FUNCTIONS: &[(u32, u8)] = &[
    (122, 1),
    (120, 2),
    (99, 3),
    (118, 4),
    (96, 5),
    (97, 6),
    (98, 7),
    (100, 8),
    (101, 9),
    (109, 10),
    (103, 11),
    (111, 12),
    (105, 13),
    (107, 14),
    (113, 15),
    (106, 16),
    (64, 17),
    (79, 18),
    (80, 19),
    (90, 20),
];

fn named(key: &ComboKey) -> Option<u32> {
    Some(match key {
        ComboKey::Escape => 53,
        ComboKey::Space => 49,
        ComboKey::Return => 36,
        ComboKey::Tab => 48,
        ComboKey::Backspace => 51,
        ComboKey::Delete => 117,
        ComboKey::Left => 123,
        ComboKey::Right => 124,
        ComboKey::Up => 126,
        ComboKey::Down => 125,
        ComboKey::Home => 115,
        ComboKey::End => 119,
        ComboKey::PageUp => 116,
        ComboKey::PageDown => 121,
        _ => return None,
    })
}

const NAMED: [ComboKey; 14] = [
    ComboKey::Escape,
    ComboKey::Space,
    ComboKey::Return,
    ComboKey::Tab,
    ComboKey::Backspace,
    ComboKey::Delete,
    ComboKey::Left,
    ComboKey::Right,
    ComboKey::Up,
    ComboKey::Down,
    ComboKey::Home,
    ComboKey::End,
    ComboKey::PageUp,
    ComboKey::PageDown,
];

/// A key code and modifier bits, as Carbon's RegisterEventHotKey takes them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MacKey {
    pub key: u32,
    pub modifiers: u32,
}

/// The combination for a macOS virtual key code and Carbon modifier bits.
pub fn from_carbon(carbon: MacKey) -> KeyCombo {
    let code = carbon.key;
    let key = if let Some((_, text)) = CHARS.iter().find(|(c, _)| *c == code) {
        ComboKey::character(text)
    } else if let Some((_, number)) = FUNCTIONS.iter().find(|(c, _)| *c == code) {
        ComboKey::Function { number: *number }
    } else if let Some(key) = NAMED.iter().find(|key| named(key) == Some(code)) {
        key.clone()
    } else {
        ComboKey::Other { code }
    };
    let bits = carbon.modifiers;
    KeyCombo {
        key,
        modifiers: ComboModifiers {
            control: bits & CONTROL != 0,
            alt: bits & OPTION != 0,
            shift: bits & SHIFT != 0,
            meta: bits & CMD != 0,
        },
    }
}

/// The macOS key code and Carbon modifier bits for a combination, or nothing for a key a Mac doesn't have.
pub fn to_carbon(combo: &KeyCombo) -> Option<MacKey> {
    let key = match &combo.key {
        ComboKey::Char { text } => CHARS.iter().find(|(_, t)| t == text)?.0,
        ComboKey::Function { number } => FUNCTIONS.iter().find(|(_, n)| n == number)?.0,
        ComboKey::Other { code } => *code,
        other => named(other)?,
    };
    let m = combo.modifiers;
    let modifiers = [
        (m.control, CONTROL),
        (m.alt, OPTION),
        (m.shift, SHIFT),
        (m.meta, CMD),
    ]
    .iter()
    .filter(|(on, _)| *on)
    .fold(0, |bits, (_, bit)| bits | bit);
    Some(MacKey { key, modifiers })
}
