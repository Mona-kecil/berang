use super::{ComboKey, KeyCombo, ShortcutSystem};

fn ch(text: &str) -> ComboKey {
    ComboKey::character(text)
}

fn f(number: u8) -> ComboKey {
    ComboKey::Function { number }
}

fn entry(modifiers: &str, key: ComboKey, name: &'static str) -> (KeyCombo, &'static str) {
    (KeyCombo::new(key, modifiers), name)
}

/// What each system uses its best-known shortcuts for, to name in a refusal. On a Mac the system reports which are
/// on, and this names them. On Windows and Linux every one listed is refused.
pub fn system_shortcuts(system: ShortcutSystem) -> Vec<(KeyCombo, &'static str)> {
    match system {
        ShortcutSystem::MacOs => vec![
            entry("m", ComboKey::Space, "Spotlight"),
            entry("c", ComboKey::Space, "switching input sources"),
            entry("ms", ch("3"), "screenshots"),
            entry("ms", ch("4"), "screenshots"),
            entry("ms", ch("5"), "screenshots"),
            entry("c", ComboKey::Up, "Mission Control"),
            entry("c", ComboKey::Down, "App Exposé"),
            entry("c", ComboKey::Left, "moving between spaces"),
            entry("c", ComboKey::Right, "moving between spaces"),
        ],
        ShortcutSystem::Windows => {
            let mut list = vec![
                entry("m", ch("D"), "showing the desktop"),
                entry("m", ch("E"), "File Explorer"),
                entry("m", ch("L"), "locking the PC"),
                entry("m", ch("R"), "Run"),
                entry("m", ch("I"), "Settings"),
                entry("m", ch("V"), "clipboard history"),
                entry("m", ch("A"), "quick settings"),
                entry("m", ch("N"), "notifications"),
                entry("m", ch("X"), "the Quick Link menu"),
                entry("m", ch("."), "the emoji panel"),
                entry("m", ComboKey::Tab, "Task View"),
                entry("m", ComboKey::Space, "switching input languages"),
                entry("ms", ch("S"), "screenshots"),
                entry("a", ComboKey::Tab, "switching apps"),
                entry("a", f(4), "closing windows"),
                entry("ca", ComboKey::Delete, "the security screen"),
                entry("cs", ComboKey::Escape, "Task Manager"),
                entry("c", ComboKey::Escape, "the Start menu"),
            ];
            for key in [
                ComboKey::Left,
                ComboKey::Right,
                ComboKey::Up,
                ComboKey::Down,
            ] {
                list.push(entry("m", key, "snapping windows"));
            }
            list
        }
        ShortcutSystem::Linux => {
            let mut list = vec![
                entry("m", ComboKey::Return, "the terminal"),
                entry("m", ComboKey::Space, "the app launcher"),
                entry("ma", ComboKey::Space, "the Omarchy menu"),
                entry("m", ch("W"), "closing windows"),
                entry("m", ch("F"), "full screen"),
                entry("m", ch("K"), "the list of key bindings"),
                entry("m", ComboKey::Escape, "the system menu"),
                entry("m", ComboKey::Tab, "switching workspaces"),
                entry("m", ch("L"), "locking the screen"),
                entry("m", ch("D"), "showing the desktop"),
                entry("a", ComboKey::Tab, "switching windows"),
                entry("a", f(2), "running a command"),
                entry("a", f(4), "closing windows"),
                entry("a", ComboKey::Space, "KRunner"),
                entry("ca", ch("T"), "the terminal"),
                entry("ca", ComboKey::Left, "moving between workspaces"),
                entry("ca", ComboKey::Right, "moving between workspaces"),
                entry("ca", ComboKey::Escape, "force quitting"),
                entry("c", ComboKey::Escape, "the task manager"),
                entry("", ComboKey::PrintScreen, "screenshots"),
            ];
            for digit in 1..=9 {
                list.push(entry("m", ch(&digit.to_string()), "switching workspaces"));
            }
            for key in [
                ComboKey::Left,
                ComboKey::Right,
                ComboKey::Up,
                ComboKey::Down,
            ] {
                list.push(entry("m", key, "moving between windows"));
            }
            list
        }
    }
}

/// Commands every app's menus take, which a global shortcut would take away from them.
pub fn app_commands(system: ShortcutSystem) -> Vec<(KeyCombo, &'static str)> {
    let mac = system == ShortcutSystem::MacOs;
    let primary = if mac { "m" } else { "c" };
    let with_shift = if mac { "ms" } else { "cs" };
    let mut list = vec![
        entry(primary, ch("C"), "Copy"),
        entry(primary, ch("V"), "Paste"),
        entry(primary, ch("X"), "Cut"),
        entry(primary, ch("Z"), "Undo"),
        entry(primary, ch("A"), "Select All"),
        entry(primary, ch("S"), "Save"),
        entry(primary, ch("W"), "Close"),
        entry(primary, ch("F"), "Find"),
        entry(primary, ch("N"), "New"),
        entry(primary, ch("O"), "Open"),
        entry(primary, ch("P"), "Print"),
        entry(primary, ch("T"), "New Tab"),
    ];
    match system {
        ShortcutSystem::MacOs => {
            list.push(entry(with_shift, ch("Z"), "Redo"));
            list.push(entry(primary, ch("Q"), "Quit"));
            list.push(entry(primary, ch("H"), "Hide"));
            list.push(entry(primary, ch("M"), "Minimize"));
            list.push(entry(primary, ch(","), "Settings"));
            list.push(entry(primary, ComboKey::Tab, "switching apps"));
            list.push(entry(primary, ch("`"), "switching windows"));
        }
        ShortcutSystem::Windows => list.push(entry(primary, ch("Y"), "Redo")),
        ShortcutSystem::Linux => {
            list.push(entry(with_shift, ch("Z"), "Redo"));
            list.push(entry(primary, ch("Q"), "Quit"));
        }
    }
    list
}
