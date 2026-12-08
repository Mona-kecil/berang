//! Berang's shortcuts on the Mac: starting them, what a press does, and keeping the tray, Settings and the saved
//! settings in step with them. The rules are in `crate::shortcuts`, from model/Shortcuts.tla.

use std::collections::BTreeMap;
use std::time::Instant;

use berang_session::Command as SessionCommand;
use berang_text::keys::{KeyCombo, ShortcutSystem};
use gpui::App;

use super::hotkey::{self, Carbon};
use crate::shortcuts::{self, Action, Message, Saved, Shortcuts};
use crate::tips::Tip;
use crate::{Command, Shell, learn_tip, log, main_window, send, tray};

pub type Controller = Shortcuts<Carbon>;

/// The shortcuts as saved, registered now, and the presses they will send.
pub fn start(saved: &BTreeMap<String, Saved>) -> (Controller, async_channel::Receiver<Message>) {
    let (sender, messages) = async_channel::unbounded();
    let controller = Shortcuts::new(
        ShortcutSystem::MacOs,
        Carbon::new(sender),
        &shortcuts::load(saved),
    );
    (controller, messages)
}

/// Shortcuts that register nothing with the system, for tests.
#[cfg(test)]
pub fn silent() -> Controller {
    let (sender, _) = async_channel::unbounded();
    Shortcuts::new(
        ShortcutSystem::MacOs,
        Carbon::silent(sender),
        &BTreeMap::new(),
    )
}

pub fn observe(messages: async_channel::Receiver<Message>, cx: &mut App) {
    cx.spawn(async move |cx| {
        while let Ok(message) = messages.recv().await {
            cx.update(|cx| handle(message, cx));
        }
    })
    .detach();
    changed(cx);
}

fn handle(message: Message, cx: &mut App) {
    match message {
        Message::Pressed(action) => {
            let act = cx.global_mut::<Shell>().shortcuts.pressed(action);
            // While recording, a press of one of Berang's own keys is offered as the new combination, which is
            // refused as already in use, and the shortcut does not run.
            log(&match act {
                Some(_) => format!("shortcut {action:?}"),
                None => {
                    format!("shortcut {action:?} pressed while recording, so recorded, not run")
                }
            });
            changed(cx);
            if let Some(action) = act {
                perform(action, cx);
            }
        }
        Message::Seen(combo, at) => seen(combo, at, cx),
    }
}

/// A key press the watcher saw while recording. Only presses made while Berang is in front count: elsewhere you
/// aren't recording.
fn seen(combo: KeyCombo, at: Instant, cx: &mut App) {
    if cx.global::<Shell>().shortcuts.recording().is_none() || !hotkey::active() {
        return;
    }
    cx.spawn(async move |cx| {
        cx.background_executor().timer(shortcuts::DELIVERY).await;
        cx.update(|cx| {
            cx.global_mut::<Shell>().shortcuts.unreceived(&combo, at);
            main_window::refresh(cx);
        });
    })
    .detach();
}

fn perform(action: Action, cx: &mut App) {
    match action {
        Action::Page => crate::read_or_pause(cx),
        Action::Area => crate::run(Command::ReadScreenArea, cx),
        Action::Faster => nudge(0.1, cx),
        Action::Slower => nudge(-0.1, cx),
    }
}

fn nudge(delta: f32, cx: &mut App) {
    send(SessionCommand::Nudge(delta), cx);
    learn_tip(Tip::Speed, cx);
}

/// Saves what changed, and shows it in the tray and the window.
pub fn changed(cx: &mut App) {
    let shell = cx.global_mut::<Shell>();
    let custom = shortcuts::save(&shell.shortcuts.custom());
    if custom != shell.data.preferences.shortcuts {
        shell.data.preferences.shortcuts = custom;
        shell.data.store_preferences();
    }
    let page = &shell.shortcuts;
    let keys = page
        .is_working(Action::Page)
        .then(|| shortcuts::accelerator(page.combo(Action::Page)))
        .flatten();
    tray::set_shortcut(keys, cx);
    main_window::refresh(cx);
}

/// The player shows, or stops showing, which holds the speed shortcuts.
pub fn set_reading(reading: bool, cx: &mut App) {
    if cx.global_mut::<Shell>().shortcuts.set_reading(reading) {
        changed(cx);
    }
}

pub fn start_recording(action: Action, cx: &mut App) {
    cx.global_mut::<Shell>().shortcuts.start_recording(action);
    changed(cx);
}

pub fn cancel_recording(cx: &mut App) {
    if cx.global::<Shell>().shortcuts.recording().is_some() {
        cx.global_mut::<Shell>().shortcuts.cancel_recording();
        changed(cx);
    }
}

/// A combination typed in Settings while recording.
pub fn offer(combo: &KeyCombo, cx: &mut App) {
    cx.global_mut::<Shell>().shortcuts.offer(combo);
    changed(cx);
}

pub fn reset(cx: &mut App) {
    cx.global_mut::<Shell>().shortcuts.reset_to_defaults();
    changed(cx);
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::*;
    use crate::data::Data;

    fn start(root: &std::path::Path, cx: &mut App) {
        let data = Data::at(root.into(), root.join("Phonon"));
        let (reader, _) = crate::Reader::start(&data);
        crate::initialize(data, reader, silent(), cx);
    }

    fn learned_area(cx: &App) -> bool {
        cx.global::<Shell>()
            .data
            .preferences
            .tips
            .tips_learned
            .contains(Tip::Area.id())
    }

    /// Shortcuts.tla, YouPressAShortcut while recording: the press is the recording, not a command.
    #[gpui::test]
    fn a_press_of_a_held_shortcut_while_recording_does_not_run_it(cx: &mut TestAppContext) {
        let root = tempfile::tempdir().unwrap();
        cx.update(|cx| {
            start(root.path(), cx);
            start_recording(Action::Faster, cx);
            handle(Message::Pressed(Action::Area), cx);
            assert!(!learned_area(cx), "read a screen area ran while recording");
            assert_eq!(
                cx.global::<Shell>().shortcuts.note(Action::Faster),
                Some("Read a screen area already uses ⌥ ⇧ ⎋.")
            );
            cancel_recording(cx);
            handle(Message::Pressed(Action::Area), cx);
            assert!(
                learned_area(cx),
                "read a screen area did not run when not recording"
            );
        });
    }
}
