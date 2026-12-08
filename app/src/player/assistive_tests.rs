use berang_session::{Reading, Snapshot, Status, Voice};
use gpui::{AppContext as _, TestAppContext, VisualTestContext};

use super::*;
use crate::data::Data;

fn snapshot(status: Status, reading: Option<Reading>) -> Snapshot {
    Snapshot {
        status,
        failure: None,
        speed: 1.5,
        keep_seconds: 60,
        voice: Voice {
            engine: berang_session::Engine::Phonon,
            name: "Alfie".into(),
        },
        pace: None,
        has_read: true,
        downloading: None,
        downloading_voice: None,
        download: None,
        download_error: None,
        previewing: None,
        staging_title: None,
        staged: None,
        file_error: None,
        reading,
        working: false,
    }
}

fn file_reading() -> Reading {
    Reading {
        page: 1,
        title: "River".into(),
        subtitle: None,
        file: true,
        typed: false,
        block: 3,
        total: 10,
        resumed_at: None,
    }
}

/// A player the pointer is not over: the test window's pointer starts inside it, which expands it.
fn unhover(cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        let player = window.root::<Player>().flatten().unwrap();
        player.update(cx, |player, cx| {
            player.hovered = false;
            player.close = None;
            cx.notify();
        });
    });
}

async fn open(
    cx: &mut TestAppContext,
    snapshot: Snapshot,
) -> (VisualTestContext, tempfile::TempDir) {
    let root = tempfile::tempdir().unwrap();
    let window = cx
        .update(|cx| {
            let data = Data::at(root.path().into(), root.path().join("Phonon"));
            let (reader, _) = crate::Reader::start(&data);
            crate::initialize(
                data,
                reader,
                crate::platform::macos::shortcuts::silent(),
                cx,
            );
            cx.global_mut::<Shell>().snapshot = Some(snapshot);
            cx.open_window(options(cx), |window, cx| {
                cx.new(|cx| Player::new(window, cx))
            })
        })
        .await
        .unwrap();
    (VisualTestContext::from_window(window.into(), cx), root)
}

fn tree(cx: &mut VisualTestContext) -> String {
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.debug_a11y_tree_json().unwrap())
}

/// Swift's player names every control, and offers Previous, Next, Start over and Stop as actions even while its
/// bar is collapsed. A screen reader doesn't hover, so GPUI's player keeps them while one is connected.
#[gpui::test]
async fn the_player_exposes_every_control_to_assistive_technology(cx: &mut TestAppContext) {
    let (mut cx, _root) = open(cx, snapshot(Status::Playing, Some(file_reading()))).await;
    unhover(&mut cx);
    let a11y = tree(&mut cx);
    for label in [
        "Pause",
        &format!("Speed, {}", speed_label(1.5)),
        "Previous paragraph",
        "Next paragraph",
        "Stop",
        "Start over",
    ] {
        assert!(a11y.contains(label), "{label} missing from {a11y}");
    }
}

#[gpui::test]
async fn a_paused_player_offers_play_and_the_speed_panel_controls(cx: &mut TestAppContext) {
    let (mut cx, _root) = open(cx, snapshot(Status::Paused, Some(file_reading()))).await;
    let a11y = tree(&mut cx);
    assert!(a11y.contains("Play"), "{a11y}");
    cx.update(|window, cx| {
        let player = window.root::<Player>().flatten().unwrap();
        player.update(cx, |player, cx| {
            player.speed_open = true;
            cx.notify();
        });
    });
    let a11y = tree(&mut cx);
    for label in [
        "Slower",
        "Faster",
        &format!("Speed {}. Back to 1×", speed_label(1.5)),
        "Speed",
    ] {
        assert!(a11y.contains(label), "{label} missing from {a11y}");
    }
}

/// Showing the controls to assistive technology must not show the tip dismissal or the failure's when there is
/// none: nothing but what the player shows is exposed.
#[gpui::test]
async fn a_tip_and_a_failure_name_their_dismissals(cx: &mut TestAppContext) {
    let (mut cx, _root) = open(cx, snapshot(Status::Playing, Some(file_reading()))).await;
    cx.update(|window, cx| {
        cx.global_mut::<Shell>().tip = Some(Tip::Speed);
        window.refresh();
    });
    assert!(tree(&mut cx).contains("Dismiss tip"));
    cx.update(|window, cx| {
        let shell = cx.global_mut::<Shell>();
        shell.tip = None;
        let mut failed = snapshot(Status::Failed, None);
        failed.failure = Some("Nothing to read here.".to_owned().into());
        shell.snapshot = Some(failed);
        window.refresh();
    });
    let a11y = tree(&mut cx);
    assert!(a11y.contains("Nothing to read here."), "{a11y}");
    assert!(a11y.contains("Dismiss"), "{a11y}");
    assert!(!a11y.contains("Dismiss tip"), "{a11y}");
}

fn hovered(cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| window.root::<Player>().flatten().unwrap().read(cx).hovered)
}

/// Hovering starts from the first pointer movement over the player, with no click first. What ends it is the real
/// pointer, which `NSEvent.mouseLocation` reports, so a synthetic event that doesn't move the cursor expands the
/// player for only 350 ms.
#[gpui::test]
async fn the_first_pointer_movement_over_the_player_expands_it(cx: &mut TestAppContext) {
    let (mut cx, _root) = open(cx, snapshot(Status::Playing, Some(file_reading()))).await;
    unhover(&mut cx);
    assert!(!hovered(&mut cx));
    cx.simulate_mouse_move(
        gpui::point(px(30.0), px(40.0)),
        None,
        gpui::Modifiers::default(),
    );
    assert!(hovered(&mut cx));
    assert!(tree(&mut cx).contains("Stop"));
}
