use super::{ComboKey, KeyCombo, ShortcutSystem};

/// As the system's menus show it, such as "⌥ ⇧ ⎋" on a Mac and "Alt + Shift + Esc" elsewhere.
pub fn display(system: ShortcutSystem, combo: &KeyCombo) -> String {
    let m = combo.modifiers;
    let name = key_name(system, &combo.key);
    if system == ShortcutSystem::MacOs {
        let mut parts = Vec::new();
        for (on, glyph) in [
            (m.control, "⌃"),
            (m.alt, "⌥"),
            (m.shift, "⇧"),
            (m.meta, "⌘"),
        ] {
            if on {
                parts.push(glyph.to_string());
            }
        }
        parts.push(name);
        return parts.join(" ");
    }
    let meta = if system == ShortcutSystem::Windows {
        "Win"
    } else {
        "Super"
    };
    let mut parts = Vec::new();
    for (on, word) in [
        (m.control, "Ctrl"),
        (m.alt, "Alt"),
        (m.shift, "Shift"),
        (m.meta, meta),
    ] {
        if on {
            parts.push(word.to_string());
        }
    }
    parts.push(name);
    parts.join(" + ")
}

/// The key's name: a symbol for special keys on a Mac, otherwise its character on a US layout.
pub fn key_name(system: ShortcutSystem, key: &ComboKey) -> String {
    let mac = system == ShortcutSystem::MacOs;
    let pick = |symbol: &str, word: &str| if mac { symbol } else { word }.to_string();
    match key {
        ComboKey::Char { text } => text.clone(),
        ComboKey::Function { number } => format!("F{number}"),
        ComboKey::Escape => pick("⎋", "Esc"),
        ComboKey::Space => "Space".into(),
        ComboKey::Return => pick("↩", "Enter"),
        ComboKey::Tab => pick("⇥", "Tab"),
        ComboKey::Backspace => pick("⌫", "Backspace"),
        ComboKey::Delete => pick("⌦", "Delete"),
        ComboKey::Left => pick("←", "Left"),
        ComboKey::Right => pick("→", "Right"),
        ComboKey::Up => pick("↑", "Up"),
        ComboKey::Down => pick("↓", "Down"),
        ComboKey::Home => pick("↖", "Home"),
        ComboKey::End => pick("↘", "End"),
        ComboKey::PageUp => pick("⇞", "Page Up"),
        ComboKey::PageDown => pick("⇟", "Page Down"),
        ComboKey::PrintScreen => "Print Screen".into(),
        ComboKey::Other { code } => format!("Key {code}"),
    }
}
