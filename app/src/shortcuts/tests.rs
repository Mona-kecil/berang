//! Replays model/Shortcuts.tla's safeguards against the controller: `SafeOrder`, `Watch` and `Release`, and the
//! invariants that hold with all three.

use std::cell::RefCell;
use std::rc::Rc;

use super::*;

fn key(text: &str, modifiers: &str) -> KeyCombo {
    KeyCombo::new(ComboKey::character(text), modifiers)
}

fn shown(combo: &KeyCombo) -> String {
    display(ShortcutSystem::MacOs, combo)
}

/// The system: what is held, what refuses, and what happened in what order.
#[derive(Default)]
struct World {
    /// Combinations Berang holds, with the action each reaches.
    held: Vec<(Action, KeyCombo)>,
    /// Combinations the system refuses for a reason other than another app holding them.
    refused: Vec<KeyCombo>,
    /// What macOS lists as its own.
    system: Vec<KeyCombo>,
    watching: bool,
    /// "hold X" and "drop X", in order.
    log: Vec<String>,
}

#[derive(Clone, Default)]
struct Fake(Rc<RefCell<World>>);

struct Hold(Rc<RefCell<World>>, Action, KeyCombo);

impl Drop for Hold {
    fn drop(&mut self) {
        let mut world = self.0.borrow_mut();
        let at = world
            .held
            .iter()
            .position(|(action, combo)| *action == self.1 && *combo == self.2)
            .expect("a hold that is dropped is held");
        world.held.remove(at);
        world.log.push(format!("drop {}", shown(&self.2)));
    }
}

impl Keyboard for Fake {
    type Hold = Hold;

    fn hold(&mut self, action: Action, combo: &KeyCombo) -> Option<Hold> {
        let mut world = self.0.borrow_mut();
        // Carbon refuses a combination the same app holds already.
        if world.refused.contains(combo) || world.held.iter().any(|(_, held)| held == combo) {
            return None;
        }
        world.held.push((action, combo.clone()));
        world.log.push(format!("hold {}", shown(combo)));
        Some(Hold(self.0.clone(), action, combo.clone()))
    }

    fn found(&self) -> Vec<KeyCombo> {
        self.0.borrow().system.clone()
    }

    fn watch(&mut self, on: bool) {
        self.0.borrow_mut().watching = on;
    }
}

fn launch() -> (Shortcuts<Fake>, Fake) {
    launch_with(&BTreeMap::new())
}

fn launch_with(saved: &BTreeMap<Action, KeyCombo>) -> (Shortcuts<Fake>, Fake) {
    let fake = Fake::default();
    (
        Shortcuts::new(ShortcutSystem::MacOs, fake.clone(), saved),
        fake,
    )
}

fn holds(fake: &Fake, action: Action) -> Vec<KeyCombo> {
    fake.0
        .borrow()
        .held
        .iter()
        .filter(|(held, _)| *held == action)
        .map(|(_, combo)| combo.clone())
        .collect()
}

/// A press of `combo`, as it reaches Berang: the action of the hold that has it.
fn press(fake: &Fake, combo: &KeyCombo) -> Option<Action> {
    fake.0
        .borrow()
        .held
        .iter()
        .find(|(_, held)| held == combo)
        .map(|(action, _)| *action)
}

#[test]
fn launch_holds_read_and_area_and_leaves_the_speed_keys_to_the_front_app() {
    let (shortcuts, fake) = launch();
    assert_eq!(holds(&fake, Action::Page), [Action::Page.standard()]);
    assert_eq!(holds(&fake, Action::Area), [Action::Area.standard()]);
    assert!(holds(&fake, Action::Faster).is_empty());
    assert!(holds(&fake, Action::Slower).is_empty());
    assert!(!shortcuts.needs_attention());
    assert_eq!(shortcuts.shown(Action::Page), "⌥ ⎋");
}

// SpeedKeysOnlyWhileReading
#[test]
fn the_speed_shortcuts_are_held_only_while_the_player_shows() {
    let (mut shortcuts, fake) = launch();
    shortcuts.set_reading(true);
    assert_eq!(holds(&fake, Action::Faster), [Action::Faster.standard()]);
    assert_eq!(holds(&fake, Action::Slower), [Action::Slower.standard()]);
    shortcuts.set_reading(false);
    assert!(holds(&fake, Action::Faster).is_empty());
    assert!(holds(&fake, Action::Slower).is_empty());
    assert!(!shortcuts.needs_attention());
}

// Shortcuts.tla, SafeOrder = FALSE: a change lets go of the old combination first, and a failed registration leaves
// no shortcut.
#[test]
fn a_change_that_fails_leaves_the_old_shortcut_working() {
    let (mut shortcuts, fake) = launch();
    let taken = key("J", "ca");
    fake.0.borrow_mut().refused.push(taken.clone());
    shortcuts.start_recording(Action::Page);
    assert!(!shortcuts.offer(&taken));
    assert_eq!(
        shortcuts.note(Action::Page),
        Some("Another app uses ⌃ ⌥ J.")
    );
    assert!(shortcuts.is_working(Action::Page));
    assert_eq!(holds(&fake, Action::Page), [Action::standard(Action::Page)]);
    assert_eq!(press(&fake, &Action::Page.standard()), Some(Action::Page));
    assert!(!shortcuts.needs_attention());
    assert!(shortcuts.custom().is_empty());
}

#[test]
fn a_change_registers_the_new_combination_before_letting_go_of_the_old() {
    let (mut shortcuts, fake) = launch();
    let new = key("J", "ca");
    shortcuts.start_recording(Action::Page);
    assert!(shortcuts.offer(&new));
    assert_eq!(fake.0.borrow().log[2..], ["hold ⌃ ⌥ J", "drop ⌥ ⎋"]);
    assert_eq!(holds(&fake, Action::Page), std::slice::from_ref(&new));
    assert_eq!(shortcuts.combo(Action::Page), &new);
    assert_eq!(shortcuts.custom(), BTreeMap::from([(Action::Page, new)]));
    assert_eq!(shortcuts.recording(), None);
}

// HeldIsSaved: the next launch registers what was saved.
#[test]
fn what_is_held_is_what_a_launch_registers() {
    let (mut shortcuts, _) = launch();
    shortcuts.start_recording(Action::Area);
    assert!(shortcuts.offer(&key("K", "ca")));
    let (next, fake) = launch_with(&shortcuts.custom());
    assert_eq!(holds(&fake, Action::Area), [key("K", "ca")]);
    assert_eq!(next.combo(Action::Area), shortcuts.combo(Action::Area));
}

// Shortcuts.tla, Release = FALSE: a speed shortcut recorded while not reading stays registered.
#[test]
fn a_speed_shortcut_recorded_while_not_reading_is_let_go_of_at_once() {
    let (mut shortcuts, fake) = launch();
    let faster = key("F", "ca");
    shortcuts.start_recording(Action::Faster);
    assert!(shortcuts.offer(&faster));
    assert!(holds(&fake, Action::Faster).is_empty());
    assert!(fake.0.borrow().log.contains(&"hold ⌃ ⌥ F".to_owned()));
    assert!(shortcuts.is_working(Action::Faster));
    assert_eq!(shortcuts.combo(Action::Faster), &faster);

    shortcuts.set_reading(true);
    assert_eq!(holds(&fake, Action::Faster), std::slice::from_ref(&faster));
    shortcuts.start_recording(Action::Faster);
    assert!(shortcuts.offer(&key("G", "ca")));
    assert_eq!(holds(&fake, Action::Faster), [key("G", "ca")]);
    shortcuts.set_reading(false);
    assert!(holds(&fake, Action::Faster).is_empty());
}

// Shortcuts.tla, Watch = FALSE: Berang accepts a combination that another app was receiving.
#[test]
fn a_press_that_never_reaches_berang_while_recording_is_refused() {
    let (mut shortcuts, fake) = launch();
    shortcuts.start_recording(Action::Page);
    assert!(fake.0.borrow().watching);
    let other_app = key("J", "ca");
    shortcuts.unreceived(&other_app, Instant::now());
    assert_eq!(
        shortcuts.note(Action::Page),
        Some("macOS or another app uses ⌃ ⌥ J.")
    );
    assert_eq!(shortcuts.recording(), Some(Action::Page));
    shortcuts.cancel_recording();
    assert!(!fake.0.borrow().watching);
    assert_eq!(shortcuts.recording(), None);
}

#[test]
fn a_press_that_did_reach_berang_is_not_refused_for_it() {
    let (mut shortcuts, _) = launch();
    shortcuts.start_recording(Action::Page);
    let seen = Instant::now();
    let typed = key("J", "ca");
    shortcuts.offer(&typed);
    // Recording ended with the offer; start again to ask about the same press.
    shortcuts.start_recording(Action::Page);
    shortcuts.unreceived(&typed, seen);
    assert_eq!(shortcuts.note(Action::Page), None);
}

#[test]
fn a_press_that_reached_berang_as_another_combination_does_not_clear_the_refusal() {
    let (mut shortcuts, _) = launch();
    shortcuts.start_recording(Action::Page);
    let seen = Instant::now();
    shortcuts.offer(&key("J", "ca"));
    shortcuts.start_recording(Action::Page);
    shortcuts.unreceived(&key("K", "ca"), seen);
    assert!(shortcuts.note(Action::Page).is_some());
}

#[test]
fn the_watch_refusal_prefers_the_known_reason() {
    let (mut shortcuts, fake) = launch();
    let spotlight = KeyCombo::new(ComboKey::Space, "m");
    fake.0.borrow_mut().system.push(spotlight.clone());
    shortcuts.start_recording(Action::Area);
    shortcuts.unreceived(&spotlight, Instant::now());
    assert_eq!(
        shortcuts.note(Action::Area),
        Some("macOS uses ⌘ Space for Spotlight.")
    );
}

// NoActingWhileRecording
#[test]
fn a_held_shortcut_pressed_while_recording_is_recorded_not_acted_on() {
    let (mut shortcuts, _) = launch();
    assert_eq!(shortcuts.pressed(Action::Page), Some(Action::Page));
    shortcuts.start_recording(Action::Area);
    assert_eq!(shortcuts.pressed(Action::Page), None);
    assert_eq!(
        shortcuts.note(Action::Area),
        Some("Read this page already uses ⌥ ⎋.")
    );
    assert_eq!(shortcuts.recording(), Some(Action::Area));
    // Pressing the shortcut being recorded keeps it as it is.
    assert_eq!(shortcuts.pressed(Action::Area), None);
    assert_eq!(shortcuts.recording(), None);
    assert_eq!(shortcuts.note(Action::Area), None);
}

// Distinct
#[test]
fn no_two_shortcuts_share_a_combination_and_none_takes_one_macos_keeps() {
    let (mut shortcuts, fake) = launch();
    fake.0
        .borrow_mut()
        .system
        .push(KeyCombo::new(ComboKey::Space, "m"));
    shortcuts.start_recording(Action::Faster);
    assert!(!shortcuts.offer(&Action::Page.standard()));
    assert_eq!(
        shortcuts.note(Action::Faster),
        Some("Read this page already uses ⌥ ⎋.")
    );
    assert!(!shortcuts.offer(&KeyCombo::new(ComboKey::Space, "m")));
    assert_eq!(
        shortcuts.note(Action::Faster),
        Some("macOS uses ⌘ Space for Spotlight.")
    );
    assert!(!shortcuts.offer(&key("C", "m")));
    assert_eq!(
        shortcuts.note(Action::Faster),
        Some("Every app uses ⌘ C for Copy.")
    );
    assert!(!shortcuts.offer(&key("J", "s")));
    assert_eq!(
        shortcuts.note(Action::Faster),
        Some("Add ⌘, ⌥ or ⌃ to the key.")
    );
    assert!(shortcuts.custom().is_empty());
}

#[test]
fn recording_the_working_combination_again_changes_nothing() {
    let (mut shortcuts, fake) = launch();
    shortcuts.start_recording(Action::Page);
    assert!(!shortcuts.offer(&Action::Page.standard()));
    assert_eq!(shortcuts.recording(), None);
    assert_eq!(fake.0.borrow().log.len(), 2, "nothing registered again");
}

// NeverLost: a combination another app took while Berang was closed shows as not working, with its reason.
#[test]
fn a_combination_another_app_holds_at_launch_shows_as_not_working() {
    let fake = Fake::default();
    fake.0.borrow_mut().refused.push(Action::Page.standard());
    let mut shortcuts = Shortcuts::new(ShortcutSystem::MacOs, fake.clone(), &BTreeMap::new());
    assert!(!shortcuts.is_working(Action::Page));
    assert!(shortcuts.needs_attention());
    assert_eq!(
        shortcuts.note(Action::Page),
        Some("Another app took ⌥ ⎋. Pick another.")
    );
    assert!(holds(&fake, Action::Page).is_empty());

    // Recording keeps the reason on screen, and a working combination clears it.
    shortcuts.start_recording(Action::Page);
    assert!(shortcuts.note(Action::Page).is_some());
    assert!(shortcuts.offer(&key("J", "ca")));
    assert!(shortcuts.is_working(Action::Page));
    assert_eq!(shortcuts.note(Action::Page), None);
    assert!(!shortcuts.needs_attention());
}

#[test]
fn reset_keeps_a_working_shortcut_when_the_standard_one_can_not_register() {
    let custom = BTreeMap::from([
        (Action::Page, key("J", "ca")),
        (Action::Area, key("K", "ca")),
    ]);
    let (mut shortcuts, fake) = launch_with(&custom);
    assert!(shortcuts.is_customized());
    fake.0.borrow_mut().refused.push(Action::Area.standard());
    shortcuts.reset_to_defaults();
    assert_eq!(shortcuts.combo(Action::Page), &Action::Page.standard());
    assert_eq!(holds(&fake, Action::Page), [Action::Page.standard()]);
    assert_eq!(shortcuts.combo(Action::Area), &key("K", "ca"));
    assert_eq!(holds(&fake, Action::Area), [key("K", "ca")]);
    assert!(shortcuts.is_working(Action::Area));
    assert_eq!(
        shortcuts.note(Action::Area),
        Some("Another app uses ⌥ ⇧ ⎋.")
    );
}

#[test]
fn reset_restores_every_standard_combination() {
    let custom = BTreeMap::from([(Action::Faster, key("F", "ca"))]);
    let (mut shortcuts, _) = launch_with(&custom);
    shortcuts.start_recording(Action::Page);
    shortcuts.reset_to_defaults();
    assert!(!shortcuts.is_customized());
    assert_eq!(shortcuts.recording(), None);
    assert_eq!(shortcuts.combo(Action::Faster), &Action::Faster.standard());
}

#[test]
fn offering_with_no_recording_does_nothing() {
    let (mut shortcuts, fake) = launch();
    assert!(!shortcuts.offer(&key("J", "ca")));
    assert_eq!(fake.0.borrow().log.len(), 2);
}

#[test]
fn actions_are_saved_by_their_ids() {
    for action in Action::ALL {
        assert_eq!(Action::from_id(action.id()), Some(action));
    }
    assert_eq!(Action::from_id("nothing"), None);
}

#[test]
fn the_tray_spells_the_keys_for_its_menu() {
    assert_eq!(accelerator(&Action::Page.standard()).unwrap(), "Alt+Escape");
    assert_eq!(
        accelerator(&Action::Area.standard()).unwrap(),
        "Alt+Shift+Escape"
    );
    assert_eq!(
        accelerator(&Action::Faster.standard()).unwrap(),
        "Alt+Shift+."
    );
    assert_eq!(accelerator(&key("R", "ma")).unwrap(), "Alt+Cmd+KeyR");
    assert_eq!(
        accelerator(&KeyCombo::new(ComboKey::Function { number: 5 }, "c")).unwrap(),
        "Ctrl+F5"
    );
    assert_eq!(accelerator(&KeyCombo::new(ComboKey::Left, "m")), None);
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
#[test]
fn the_tray_accepts_the_keys_it_is_given() {
    use tray_icon::menu::accelerator::Accelerator;

    for action in Action::ALL {
        let keys = accelerator(&action.standard()).unwrap();
        assert!(keys.parse::<Accelerator>().is_ok(), "{keys}");
    }
    assert!("Alt+Cmd+KeyR".parse::<Accelerator>().is_ok());
}

#[test]
fn settings_are_saved_in_carbons_terms_as_the_swift_app_saves_them() {
    let custom = BTreeMap::from([
        (Action::Page, key("J", "ca")),
        (Action::Slower, key("K", "ms")),
    ]);
    let saved = save(&custom);
    // J is key code 38; ⌃ is 4096 and ⌥ is 2048 in Carbon's modifier bits.
    assert_eq!(
        saved["page"],
        Saved {
            key: 38,
            modifiers: 4096 + 2048
        }
    );
    assert_eq!(saved.len(), 2);
    assert_eq!(load(&saved), custom);
    assert_eq!(
        serde_json::to_string(&saved["page"]).unwrap(),
        r#"{"key":38,"modifiers":6144}"#
    );
}

#[test]
fn a_saved_name_berang_does_not_know_is_left_out() {
    let saved = BTreeMap::from([(
        "teleport".to_owned(),
        Saved {
            key: 0,
            modifiers: 2048,
        },
    )]);
    assert!(load(&saved).is_empty());
}
