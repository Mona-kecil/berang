use super::*;
use ShortcutSystem::{Linux, MacOs, Windows};

fn key(text: &str, modifiers: &str) -> KeyCombo {
    KeyCombo::new(ComboKey::character(text), modifiers)
}

fn message(
    system: ShortcutSystem,
    combo: &KeyCombo,
    others: &[NamedCombo],
    found: &[KeyCombo],
) -> Option<String> {
    refusal(system, combo, others, found).map(|r| r.message(system, combo))
}

fn named(name: &str, combo: KeyCombo) -> NamedCombo {
    NamedCombo {
        name: name.into(),
        combo,
    }
}

#[test]
fn refuses_what_macos_keeps_and_names_known_features() {
    let spotlight = KeyCombo::new(ComboKey::Space, "m");
    let unnamed = key("K", "ca");
    let found = [spotlight.clone(), unnamed.clone()];
    assert_eq!(
        message(MacOs, &spotlight, &[], &found).unwrap(),
        "macOS uses ⌘ Space for Spotlight."
    );
    assert_eq!(
        message(MacOs, &unnamed, &[], &found).unwrap(),
        "macOS uses ⌃ ⌥ K."
    );
    assert_eq!(message(MacOs, &spotlight, &[], &[]), None);
}

#[test]
fn refuses_the_other_shortcut_and_every_apps_commands() {
    let area = Standard::Area.combo();
    let others = [named("Read a screen area", area.clone())];
    assert_eq!(
        message(MacOs, &area, &others, &[]).unwrap(),
        "Read a screen area already uses ⌥ ⇧ ⎋."
    );
    assert_eq!(
        message(MacOs, &key("C", "m"), &[], &[]).unwrap(),
        "Every app uses ⌘ C for Copy."
    );
}

#[test]
fn needs_a_modifier_except_on_function_keys() {
    let r = key("R", "s");
    assert_eq!(refusal(MacOs, &r, &[], &[]), Some(Refusal::NeedsModifier));
    assert_eq!(
        message(MacOs, &key("R", ""), &[], &[]).unwrap(),
        "Add ⌘, ⌥ or ⌃ to the key."
    );
    let f13 = KeyCombo::new(ComboKey::Function { number: 13 }, "");
    assert_eq!(refusal(MacOs, &f13, &[], &[]), None);
    assert_eq!(refusal(MacOs, &Standard::Page.combo(), &[], &[]), None);
}

#[test]
fn the_standard_shortcuts_are_all_allowed_together() {
    let all = [
        Standard::Page,
        Standard::Area,
        Standard::Faster,
        Standard::Slower,
    ];
    for system in [MacOs, Windows, Linux] {
        for which in all {
            let others: Vec<_> = all
                .iter()
                .filter(|other| **other != which)
                .map(|other| named(&format!("{other:?}"), other.combo()))
                .collect();
            assert_eq!(
                refusal(system, &which.combo(), &others, &[]),
                None,
                "{system:?} {which:?}"
            );
        }
    }
    assert_eq!(display(MacOs, &Standard::Faster.combo()), "⌥ ⇧ .");
}

#[test]
fn shows_combinations_as_menus_do() {
    assert_eq!(display(MacOs, &Standard::Area.combo()), "⌥ ⇧ ⎋");
    assert_eq!(display(MacOs, &key("R", "cm")), "⌃ ⌘ R");
    assert_eq!(
        display(Windows, &KeyCombo::new(ComboKey::Escape, "as")),
        "Alt + Shift + Esc"
    );
    assert_eq!(display(Linux, &key("R", "cm")), "Ctrl + Super + R");
}

#[test]
fn mac_key_codes_round_trip() {
    let page = to_carbon(&Standard::Page.combo()).unwrap();
    assert_eq!(
        page,
        MacKey {
            key: 53,
            modifiers: 2048
        }
    );
    assert_eq!(
        to_carbon(&Standard::Area.combo()).unwrap().modifiers,
        2048 | 512
    );
    for code in (0..=126).filter(|c| ![10, 52, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63].contains(c))
    {
        let combo = from_carbon(MacKey {
            key: code,
            modifiers: 256 | 4096,
        });
        assert_eq!(
            to_carbon(&combo),
            Some(MacKey {
                key: code,
                modifiers: 256 | 4096
            }),
            "code {code}"
        );
    }
    assert_eq!(to_carbon(&KeyCombo::new(ComboKey::PrintScreen, "")), None);
    assert_eq!(
        key_name(
            MacOs,
            &from_carbon(MacKey {
                key: 10,
                modifiers: 0
            })
            .key
        ),
        "Key 10"
    );
}

#[test]
fn windows_keeps_its_shortcuts_and_names_them() {
    assert_eq!(
        message(Windows, &KeyCombo::new(ComboKey::Tab, "a"), &[], &[]).unwrap(),
        "Windows uses Alt + Tab for switching apps."
    );
    assert_eq!(
        message(Windows, &key("L", "m"), &[], &[]).unwrap(),
        "Windows uses Win + L for locking the PC."
    );
    assert_eq!(
        message(Windows, &KeyCombo::new(ComboKey::Delete, "ca"), &[], &[]).unwrap(),
        "Windows uses Ctrl + Alt + Delete for the security screen."
    );
    assert_eq!(
        message(Windows, &key("C", "c"), &[], &[]).unwrap(),
        "Every app uses Ctrl + C for Copy."
    );
    assert_eq!(
        message(Windows, &key("Y", "c"), &[], &[]).unwrap(),
        "Every app uses Ctrl + Y for Redo."
    );
    assert_eq!(
        message(Windows, &key("R", ""), &[], &[]).unwrap(),
        "Add Ctrl, Alt or Win to the key."
    );
    assert_eq!(refusal(Windows, &key("R", "ca"), &[], &[]), None);
}

#[test]
fn linux_keeps_omarchy_gnome_and_kde_shortcuts() {
    assert_eq!(
        message(Linux, &KeyCombo::new(ComboKey::Return, "m"), &[], &[]).unwrap(),
        "Your desktop uses Super + Enter for the terminal."
    );
    assert_eq!(
        message(Linux, &key("3", "m"), &[], &[]).unwrap(),
        "Your desktop uses Super + 3 for switching workspaces."
    );
    assert_eq!(
        message(
            Linux,
            &KeyCombo::new(ComboKey::Function { number: 2 }, "a"),
            &[],
            &[]
        )
        .unwrap(),
        "Your desktop uses Alt + F2 for running a command."
    );
    assert_eq!(
        message(Linux, &KeyCombo::new(ComboKey::Space, "a"), &[], &[]).unwrap(),
        "Your desktop uses Alt + Space for KRunner."
    );
    assert_eq!(
        message(Linux, &key("Z", "cs"), &[], &[]).unwrap(),
        "Every app uses Ctrl + Shift + Z for Redo."
    );
    assert_eq!(
        message(Linux, &key("R", ""), &[], &[]).unwrap(),
        "Add Ctrl, Alt or Super to the key."
    );
    assert_eq!(refusal(Linux, &key("R", "ca"), &[], &[]), None);
}

#[test]
fn no_system_list_names_one_combination_twice() {
    for system in [MacOs, Windows, Linux] {
        let list = system_shortcuts(system);
        for (i, (combo, _)) in list.iter().enumerate() {
            assert!(
                !list[..i].iter().any(|(other, _)| other == combo),
                "{system:?} {combo:?}"
            );
            assert!(
                !app_commands(system).iter().any(|(other, _)| other == combo),
                "{system:?} {combo:?}"
            );
        }
    }
}
