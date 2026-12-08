use gpui::{KeyUpEvent, Keystroke, TestAppContext, VisualTestContext, WindowBounds, WindowHandle};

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
async fn home_shows_the_file_button_and_the_voice_and_nothing_else(cx: &mut TestAppContext) {
    let (window, _root) = open(cx).await;
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let a11y = tree(&mut cx);
    for label in ["Settings", "Choose a File", "Choose a voice"] {
        assert!(a11y.contains(label), "{label} missing from {a11y}");
    }
    for label in ["Text to read", "Read Aloud", "Type or paste text"] {
        assert!(!a11y.contains(label), "{label} found in {a11y}");
    }
}

#[gpui::test]
async fn the_window_is_as_tall_as_the_swift_apps_on_the_mac(cx: &mut TestAppContext) {
    let size = cx.update(|cx| match options(cx).window_bounds {
        Some(WindowBounds::Windowed(bounds)) => bounds.size,
        other => panic!("{other:?}"),
    });
    assert_eq!(size.width, px(380.0));
    assert_eq!(
        size.height,
        px(if cfg!(target_os = "macos") {
            672.0
        } else {
            640.0
        })
    );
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
    assert!(settings.contains("Keep voice ready, 5 min"));
    assert_eq!(
        settings.contains("Version"),
        cfg!(any(target_os = "macos", target_os = "windows"))
    );
    // The Mac's four shortcuts and Open at login come before it, after Back.
    cx.simulate_keystrokes(if cfg!(target_os = "macos") {
        "tab tab tab tab tab tab tab"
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
async fn settings_has_the_swift_apps_rows_in_its_order(cx: &mut TestAppContext) {
    let (window, _root) = open(cx).await;
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.simulate_keystrokes("tab");
    enter(&mut cx);
    let settings = tree(&mut cx);
    let at = |label: &str| {
        settings
            .find(label)
            .unwrap_or_else(|| panic!("{label} missing from {settings}"))
    };
    let order = [
        "Read slower: ",
        "Open at login",
        "Keep voice ready, 5 min",
        "Check for updates daily",
        "Version ",
        "Check now",
    ];
    for pair in order.windows(2) {
        assert!(
            at(pair[0]) < at(pair[1]),
            "{pair:?} out of order in {settings}"
        );
    }
    assert!(settings.contains("Switch"), "{settings}");
}

#[cfg(target_os = "windows")]
#[gpui::test]
async fn settings_offers_the_daily_check_and_check_now_after_keep_ready(cx: &mut TestAppContext) {
    let (window, _root) = open(cx).await;
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.simulate_keystrokes("tab");
    enter(&mut cx);
    let settings = tree(&mut cx);
    let at = |label: &str| {
        settings
            .find(label)
            .unwrap_or_else(|| panic!("{label} missing from {settings}"))
    };
    let order = [
        "Keep voice ready, 5 min",
        "Check for updates daily",
        "Version ",
        "Check now",
    ];
    for pair in order.windows(2) {
        assert!(
            at(pair[0]) < at(pair[1]),
            "{pair:?} out of order in {settings}"
        );
    }
    assert!(!settings.contains("Open at login"), "{settings}");
}

#[cfg(target_os = "windows")]
#[gpui::test]
async fn the_daily_check_choice_stays_in_the_settings_file(cx: &mut TestAppContext) {
    use crate::platform::updater;

    let (_window, root) = open(cx).await;
    cx.update(|cx| {
        assert!(updater::checks_daily(cx));
        updater::set_checks_daily(false, cx);
        assert!(!updater::checks_daily(cx));
    });
    let saved = std::fs::read_to_string(root.path().join("gpui-settings.json")).unwrap();
    assert!(saved.contains(r#""check_updates_daily":false"#), "{saved}");
}

#[cfg(target_os = "macos")]
#[gpui::test]
async fn open_at_login_reads_as_on_and_explains_what_macos_asks_for(cx: &mut TestAppContext) {
    use crate::platform::macos::login::Login;

    let (window, _root) = open(cx).await;
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let root = window.root(&mut cx).unwrap();
    cx.simulate_keystrokes("tab");
    enter(&mut cx);
    assert!(!tree(&mut cx).contains("Allow Berang in Login Items."));
    root.update(&mut cx, |view, cx| {
        view.login = Login::NeedsApproval;
        cx.notify();
    });
    assert!(tree(&mut cx).contains("Allow Berang in Login Items."));
    root.update(&mut cx, |view, cx| {
        view.login = Login::On;
        view.login_error = Some("Berang is not in Applications.".into());
        cx.notify();
    });
    let settings = tree(&mut cx);
    assert!(settings.contains("Berang is not in Applications."));
    assert!(settings.contains(r#""toggled": "True""#), "{settings}");
}

#[cfg(target_os = "macos")]
#[gpui::test]
async fn check_now_becomes_update_to_while_one_waits(cx: &mut TestAppContext) {
    let (window, _root) = open(cx).await;
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    cx.update(|_, cx| {
        crate::tray::set_update(Some("9.9.9".into()), cx);
    });
    cx.simulate_keystrokes("tab");
    enter(&mut cx);
    let settings = tree(&mut cx);
    assert!(settings.contains("Update to 9.9.9"), "{settings}");
    assert!(!settings.contains("Check now"));
}

#[cfg(target_os = "macos")]
#[gpui::test]
async fn home_names_the_read_shortcut_and_says_when_it_fails(cx: &mut TestAppContext) {
    let (window, _root) = open(cx).await;
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    assert!(tree(&mut cx).contains("Press ⌥ ⎋ in any app to hear it."));
}

#[cfg(target_os = "macos")]
#[gpui::test]
async fn a_file_opened_from_finder_shows_home_and_is_staged(cx: &mut TestAppContext) {
    let (window, folder) = open(cx).await;
    // Finder's event arrives outside any window update, as `app` does.
    let app = cx.clone();
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let root = window.root(&mut cx).unwrap();
    cx.simulate_keystrokes("tab");
    enter(&mut cx);
    assert_eq!(root.read_with(&cx, |view, _| view.page), Page::Settings);
    let path = folder.path().join("book.txt");
    std::fs::write(&path, "One paragraph.\n\nAnother.").unwrap();
    app.update(|cx| {
        cx.global_mut::<Shell>().main.handle = Some(window.into());
        open_file(&path, cx);
    });
    assert_eq!(root.read_with(&cx, |view, _| view.page), Page::Home);
}

/// The buttons and text boxes in `tree` that a screen reader couldn't name.
fn unusable_controls(tree: &str) -> Vec<String> {
    let tree: serde_json::Value = serde_json::from_str(tree).unwrap();
    tree["nodes"]
        .as_object()
        .unwrap()
        .values()
        .filter_map(|node| {
            let aria = &node["aria"];
            let role = aria["role"].as_str()?;
            let named = aria["label"]
                .as_str()
                .is_some_and(|label| !label.is_empty());
            let problem = match role {
                "Button" if !named => "has no label",
                "TextInput" | "MultilineTextInput" if !named => "has no label",
                _ => return None,
            };
            Some(format!("{role} {} {problem}", node["element_id"]))
        })
        .collect()
}

#[gpui::test]
async fn every_button_and_text_box_on_every_page_has_a_name(cx: &mut TestAppContext) {
    let (window, _root) = open(cx).await;
    let mut cx = VisualTestContext::from_window(window.into(), cx);
    let root = window.root(&mut cx).unwrap();
    for page in [Page::Home, Page::Voices, Page::Settings] {
        cx.update(|window, cx| root.update(cx, |this, cx| this.go(page, window, cx)));
        let a11y = tree(&mut cx);
        assert!(a11y.contains("Back to Home") || page == Page::Home);
        assert_eq!(unusable_controls(&a11y), Vec::<String>::new(), "{page:?}");
    }
}
