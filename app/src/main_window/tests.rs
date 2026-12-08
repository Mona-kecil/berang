use gpui::{KeyUpEvent, Keystroke, TestAppContext, VisualTestContext, WindowHandle};

use super::*;
use crate::data::Data;

async fn open(cx: &mut TestAppContext) -> (WindowHandle<MainWindow>, tempfile::TempDir) {
    let root = tempfile::tempdir().unwrap();
    let window = cx
        .update(|cx| {
            let data = Data::at(root.path().into(), root.path().join("Phonon"));
            let (reader, _) = crate::Reader::start(&data);
            crate::initialize(
                data,
                reader,
                #[cfg(target_os = "macos")]
                crate::platform::macos::shortcuts::silent(),
                cx,
            );
            cx.open_window(options(cx), |window, cx| {
                cx.new(|cx| MainWindow::new(window, cx))
            })
        })
        .await
        .unwrap();
    (window, root)
}

fn enter(cx: &mut VisualTestContext) {
    cx.simulate_keystrokes("enter");
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("enter").unwrap(),
    });
}

fn tree(cx: &mut VisualTestContext) -> String {
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.debug_a11y_tree_json().unwrap())
}

#[gpui::test]
async fn home_accepts_multiline_text_and_exposes_its_controls(cx: &mut TestAppContext) {
    let (window, _root) = open(cx).await;
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let home = window.root(&mut cx).unwrap();
    let a11y = tree(&mut cx);
    for label in [
        "Settings",
        "Choose a File",
        "Text to read",
        "Read Aloud",
        "Choose a voice",
    ] {
        assert!(a11y.contains(label), "{label} missing from {a11y}");
    }
    cx.simulate_keystrokes("tab tab tab");
    cx.simulate_input("Café 🦦");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("Second paragraph.");
    assert_eq!(
        home.read_with(&cx, |view, cx| view.draft.read(cx).text().to_owned()),
        "Café 🦦\nSecond paragraph."
    );
    assert!(tree(&mut cx).contains("Second paragraph."));
}

#[cfg(target_os = "linux")]
#[gpui::test]
async fn home_names_the_shortcut_only_while_registered(cx: &mut TestAppContext) {
    let (window, _root) = open(cx).await;
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    assert!(tree(&mut cx).contains("Choose Read in the tray"));
    cx.update(|window, cx| {
        cx.set_global(crate::platform::linux::RegisteredReadShortcut);
        window.refresh();
    });
    assert!(tree(&mut cx).contains("Press Super+R"));
    cx.update(|window, cx| {
        cx.remove_global::<crate::platform::linux::RegisteredReadShortcut>();
        window.refresh();
    });
    assert!(tree(&mut cx).contains("Choose Read in the tray"));
}

#[gpui::test]
async fn voices_search_filters_accent_and_engine(cx: &mut TestAppContext) {
    let (window, _root) = open(cx).await;
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let root = window.root(&mut cx).unwrap();
    cx.simulate_keystrokes("shift-tab");
    enter(&mut cx);
    assert_eq!(root.read_with(&cx, |view, _| view.page), Page::Voices);
    cx.simulate_keystrokes("tab tab");
    cx.simulate_input("kitten american");
    let voices = root.read_with(&cx, |view, cx| view.matching_voices(cx));
    let matching: Vec<_> = voices.into_iter().flat_map(|(_, voices)| voices).collect();
    assert!(!matching.is_empty());
    assert!(matching.iter().all(|voice| voice.engine == Engine::Kitten));
    assert!(tree(&mut cx).contains("Clear search"));
}

#[gpui::test]
async fn settings_picker_opens_and_closes_from_the_keyboard(cx: &mut TestAppContext) {
    let (window, _root) = open(cx).await;
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let root = window.root(&mut cx).unwrap();
    cx.simulate_keystrokes("tab");
    enter(&mut cx);
    assert_eq!(root.read_with(&cx, |view, _| view.page), Page::Settings);
    let settings = tree(&mut cx);
    assert!(settings.contains("Keep voice ready, 1 min"));
    assert!(!settings.contains("Version"));
    // The Mac's four shortcuts come before it, after Back.
    cx.simulate_keystrokes(if cfg!(target_os = "macos") {
        "tab tab tab tab tab tab"
    } else {
        "tab tab"
    });
    enter(&mut cx);
    assert!(root.read_with(&cx, |view, _| view.keep_picker));
    let a11y = tree(&mut cx);
    assert!(a11y.contains("30 sec") && a11y.contains("Always"));
    cx.simulate_keystrokes("tab");
    enter(&mut cx);
    assert!(!root.read_with(&cx, |view, _| view.keep_picker));
}

#[gpui::test]
async fn dropping_a_file_on_settings_returns_to_home(cx: &mut TestAppContext) {
    let (window, folder) = open(cx).await;
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let root = window.root(&mut cx).unwrap();
    cx.simulate_keystrokes("tab");
    enter(&mut cx);
    let path = folder.path().join("book.txt");
    std::fs::write(&path, "One paragraph.\n\nAnother.").unwrap();
    let position = gpui::point(px(180.0), px(240.0));
    cx.simulate_event(gpui::FileDropEvent::Entered {
        position,
        paths: ExternalPaths([path].into_iter().collect()),
    });
    cx.simulate_event(gpui::FileDropEvent::Submit { position });
    assert_eq!(root.read_with(&cx, |view, _| view.page), Page::Home);
}

#[cfg(target_os = "macos")]
#[gpui::test]
async fn settings_lists_the_shortcuts_and_records_a_new_one(cx: &mut TestAppContext) {
    use crate::platform::macos::shortcuts as mac;
    use crate::shortcuts::Action;
    use berang_text::keys::{ComboKey, KeyCombo};

    let (window, _root) = open(cx).await;
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.simulate_keystrokes("tab");
    enter(&mut cx);
    let settings = tree(&mut cx);
    for label in [
        "Read this page: ⌥ ⎋. Change",
        "Read a screen area: ⌥ ⇧ ⎋. Change",
        "Read faster: ⌥ ⇧ .. Change",
        "Read slower: ⌥ ⇧ ,. Change",
    ] {
        assert!(settings.contains(label), "{label} missing from {settings}");
    }
    assert!(!settings.contains("Reset shortcuts"));

    cx.update(|window, cx| {
        mac::start_recording(Action::Page, cx);
        window.refresh();
    });
    assert!(tree(&mut cx).contains("Press the new keys. Esc cancels."));

    let combo = KeyCombo::new(ComboKey::character("J"), "ca");
    cx.update(|window, cx| {
        mac::offer(&combo, cx);
        window.refresh();
    });
    let settings = tree(&mut cx);
    assert!(
        settings.contains("Read this page: ⌃ ⌥ J. Change"),
        "{settings}"
    );
    assert!(settings.contains("Reset shortcuts"));
    assert!(!settings.contains("Press the new keys"));
    cx.update(|_, cx| {
        assert_eq!(
            cx.global::<crate::Shell>().data.preferences.shortcuts.len(),
            1,
            "only the changed shortcut is saved"
        );
    });

    cx.update(|window, cx| {
        mac::reset(cx);
        window.refresh();
    });
    let settings = tree(&mut cx);
    assert!(settings.contains("Read this page: ⌥ ⎋. Change"));
    assert!(!settings.contains("Reset shortcuts"));
}

#[cfg(target_os = "macos")]
#[gpui::test]
async fn home_names_the_read_shortcut_and_says_when_it_fails(cx: &mut TestAppContext) {
    let (window, _root) = open(cx).await;
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    assert!(tree(&mut cx).contains("Press ⌥ ⎋ in any app to hear it."));
}
