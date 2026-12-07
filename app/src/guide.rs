//! The guide that floats beside System Settings while you switch on a permission: what to switch on, and Berang's
//! icon to drag into the list in case Berang isn't in it. It never takes focus, so System Settings keeps the
//! keyboard. Mirrors `PermissionGuide.swift`; the rules for when it closes and where it sits are in
//! `platform::guide`.
//!
//! model/Permission.tla checks:
//! - Accessibility's guide closes once the once-a-second check finds access on, and Berang comes to the front then,
//!   once. No other guide brings Berang forward, and neither does a switch you turned on with no guide up.
//! - A new ask replaces the guide on screen, so there is never more than one: `show` takes the fading guide off the
//!   screen at once, and a guide whose window is still opening finds, when it opens, that a newer guide replaced it.
//! - A guide closes after System Settings has been gone for a moment, and waits longer until it has found Settings'
//!   window, which asking again while Settings is open finds at once.
//! - Accessibility turning on also clears the player's failure for lacking it (`Command::AccessibilityGranted`).

use std::time::{Duration, Instant};

use berang_session::{Command, Permission};
use berang_text::page::start::Rect;
use gpui::{
    App, AppContext as _, Bounds, BoxShadow, FontWeight, Global, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Render, Styled as _, Task, TextAlign, Window,
    WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions, canvas, div,
    point, px, size,
};
use objc2::rc::Retained;
use objc2_app_kit::NSWindow;

use crate::main_window::{ButtonPress as _, Theme};
use crate::platform::guide::{self as rules, Guide, MARGIN, Step};
use crate::platform::macos::{guide as native, ns_window};

/// The card is this wide, and 14 points of padding surround what it holds.
const CARD_WIDTH: f64 = 196.0;
const FADE_IN: Duration = Duration::from_millis(220);
const FADE_IN_REDUCED: Duration = Duration::from_millis(150);
const FADE_OUT: Duration = Duration::from_millis(120);
const GLIDE: Duration = Duration::from_millis(250);
const FRAME: Duration = Duration::from_millis(16);

/// The window's size, with room around the card for its shadow. The card's height holds its line of text, which
/// Screen Recording's takes three of.
fn window_size(permission: Permission) -> (f64, f64) {
    let card = match permission {
        Permission::Accessibility => 146.0,
        Permission::ScreenRecording => 174.0,
    };
    (CARD_WIDTH + 2.0 * MARGIN, card + 2.0 * MARGIN)
}

#[derive(Clone)]
struct Open {
    handle: WindowHandle<GuideView>,
    native: Retained<NSWindow>,
    size: (f64, f64),
}

struct Panel {
    /// Tells a guide from the one that replaced it, while a window opens.
    serial: u64,
    guide: Guide,
    window: Option<Open>,
    /// Where the window was last sent, so a look at an unmoved Settings leaves a glide running.
    target: Option<(f64, f64)>,
}

enum Motion {
    Glide { from: (f64, f64), to: (f64, f64) },
    Fade { from: f64, to: f64, over: Duration },
}

struct Moving {
    window: Open,
    started: Instant,
    motion: Motion,
}

#[derive(Default)]
struct Guides {
    panel: Option<Panel>,
    /// The guide fading out, which a new ask removes so two never show.
    leaving: Option<Open>,
    serial: u64,
    watching: Option<Task<()>>,
    dismissing: Option<Task<()>>,
    animating: Option<Task<()>>,
    moving: Vec<Moving>,
}

impl Global for Guides {}

pub fn init(cx: &mut App) {
    cx.set_global(Guides::default());
}

/// What the player's and the window's buttons do for a failure that names a permission. Accessibility that is
/// already on only needs the failure cleared.
pub fn open_settings(permission: Permission, cx: &mut App) {
    if permission == Permission::Accessibility && native::accessibility_on() {
        crate::send(Command::AccessibilityGranted, cx);
    } else {
        show(permission, cx);
    }
}

/// Opens the permission's pane and shows its guide beside System Settings.
pub fn show(permission: Permission, cx: &mut App) {
    if permission == Permission::Accessibility && native::accessibility_on() {
        return;
    }
    native::open_pane(permission);
    release(cx);
    let frame = native::settings_frame();
    let now = Instant::now();
    let guides = cx.global_mut::<Guides>();
    if let Some(panel) = guides
        .panel
        .as_mut()
        .filter(|panel| panel.guide.permission == permission)
    {
        let waiting = !panel.guide.beside;
        panel.guide.ask(frame.is_some(), now);
        if let Some(frame) = frame {
            follow(frame, waiting, cx);
        }
    } else {
        if let Some(old) = guides.panel.take() {
            remove(old.window, cx);
        }
        let guides = cx.global_mut::<Guides>();
        guides.serial += 1;
        let serial = guides.serial;
        guides.panel = Some(Panel {
            serial,
            guide: Guide::new(permission, frame.is_some(), now),
            window: None,
            target: None,
        });
        let spot = spot(permission, frame);
        if let Some(panel) = cx.global_mut::<Guides>().panel.as_mut() {
            panel.target = spot;
        }
        open(serial, permission, spot.unwrap_or_default(), cx);
    }
    watch(cx);
}

pub fn close(cx: &mut App) {
    let guides = cx.global_mut::<Guides>();
    guides.watching = None;
    release(cx);
    let Some(panel) = cx.global_mut::<Guides>().panel.take() else {
        return;
    };
    // A window that is still opening finds, when it opens, that no guide wants it.
    let Some(window) = panel.window else {
        return;
    };
    fade(&window, 1.0, 0.0, FADE_OUT, cx);
    let dismissing = cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(FADE_OUT + Duration::from_millis(20))
            .await;
        cx.update(release);
    });
    let guides = cx.global_mut::<Guides>();
    guides.leaving = Some(window);
    guides.dismissing = Some(dismissing);
}

/// Takes the fading guide off the screen at once and lets it go.
fn release(cx: &mut App) {
    let guides = cx.global_mut::<Guides>();
    guides.dismissing = None;
    let leaving = guides.leaving.take();
    remove(leaving, cx);
}

fn remove(window: Option<Open>, cx: &mut App) {
    let Some(window) = window else {
        return;
    };
    let id = window.handle.window_id();
    cx.global_mut::<Guides>()
        .moving
        .retain(|moving| moving.window.handle.window_id() != id);
    // GPUI frees a removed window on a later turn of its loop. Until then it must not show.
    window.native.orderOut(None);
    let _ = window
        .handle
        .update(cx, |_, window, _| window.remove_window());
}

fn watch(cx: &mut App) {
    let task = cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(rules::LOOK_EVERY).await;
            cx.update(look);
        }
    });
    cx.global_mut::<Guides>().watching = Some(task);
}

fn look(cx: &mut App) {
    let frame = native::settings_frame();
    let now = Instant::now();
    let Some(panel) = cx.global_mut::<Guides>().panel.as_mut() else {
        return;
    };
    let waiting = !panel.guide.beside;
    let step = panel
        .guide
        .look(frame.is_some(), native::accessibility_on, now);
    if let Some(frame) = frame {
        follow(frame, waiting, cx);
    }
    match step {
        Step::Stay => {}
        Step::Close => close(cx),
        Step::Granted => {
            close(cx);
            granted(cx);
        }
    }
}

/// Accessibility is on while its guide showed: the player's failure for lacking it clears, and Berang comes back
/// to the front so you land in its window.
fn granted(cx: &mut App) {
    crate::send(Command::AccessibilityGranted, cx);
    crate::main_window::show(cx);
    native::open_self();
}

/// Where the window goes: beside System Settings' window, or at rest at the right of the main screen until it
/// shows.
fn spot(permission: Permission, settings: Option<Rect>) -> Option<(f64, f64)> {
    let (width, height) = window_size(permission);
    let screens = native::screens();
    match settings {
        Some(settings) => {
            let room = rules::room_for(settings, &screens).unwrap_or(settings);
            let (x, y) = rules::beside(settings, room, width, height);
            Some((x, y))
        }
        None => screens
            .first()
            .map(|(_, room)| rules::resting(*room, width, height)),
    }
}

/// Sits beside `settings`. The first time, from where it waited, it glides there.
fn follow(settings: Rect, glide: bool, cx: &mut App) {
    let Some(panel) = cx.global::<Guides>().panel.as_ref() else {
        return;
    };
    let permission = panel.guide.permission;
    let Some(to) = spot(permission, Some(settings)) else {
        return;
    };
    if panel.target == Some(to) {
        return;
    }
    let window = panel.window.clone();
    cx.global_mut::<Guides>()
        .panel
        .as_mut()
        .expect("a guide")
        .target = Some(to);
    let Some(window) = window else {
        return;
    };
    if glide && !reduce_motion(cx) {
        let from = native::origin(&window.native);
        start(&window, Motion::Glide { from, to }, cx);
    } else {
        stop(&window, cx);
        native::set_origin(&window.native, window.size, to.0, to.1);
    }
}

fn reduce_motion(cx: &App) -> bool {
    cx.reduce_motion() || native::reduce_motion()
}

fn fade(window: &Open, from: f64, to: f64, over: Duration, cx: &mut App) {
    if reduce_motion(cx) && to > from {
        start(
            window,
            Motion::Fade {
                from,
                to,
                over: FADE_IN_REDUCED,
            },
            cx,
        );
    } else {
        start(window, Motion::Fade { from, to, over }, cx);
    }
}

/// Starts `motion` on the window, in place of one of its kind that is running.
fn start(window: &Open, motion: Motion, cx: &mut App) {
    let id = window.handle.window_id();
    let guides = cx.global_mut::<Guides>();
    guides.moving.retain(|moving| {
        moving.window.handle.window_id() != id
            || std::mem::discriminant(&moving.motion) != std::mem::discriminant(&motion)
    });
    guides.moving.push(Moving {
        window: window.clone(),
        started: Instant::now(),
        motion,
    });
    if guides.animating.is_none() {
        let animating = cx.spawn(async move |cx| {
            loop {
                cx.background_executor().timer(FRAME).await;
                if cx.update(step_motions) {
                    break;
                }
            }
        });
        cx.global_mut::<Guides>().animating = Some(animating);
    }
}

fn stop(window: &Open, cx: &mut App) {
    let id = window.handle.window_id();
    cx.global_mut::<Guides>().moving.retain(|moving| {
        moving.window.handle.window_id() != id || !matches!(moving.motion, Motion::Glide { .. })
    });
}

/// Moves each running motion along, and says whether none is left.
fn step_motions(cx: &mut App) -> bool {
    let guides = cx.global_mut::<Guides>();
    let now = Instant::now();
    guides.moving.retain(|moving| {
        let over = match moving.motion {
            Motion::Glide { .. } => GLIDE,
            Motion::Fade { over, .. } => over,
        };
        let t = now.duration_since(moving.started).as_secs_f64() / over.as_secs_f64();
        let eased = rules::glide(t);
        match moving.motion {
            Motion::Glide { from, to } => {
                native::set_origin(
                    &moving.window.native,
                    moving.window.size,
                    from.0 + (to.0 - from.0) * eased,
                    from.1 + (to.1 - from.1) * eased,
                );
            }
            Motion::Fade { from, to, .. } => {
                native::set_alpha(&moving.window.native, from + (to - from) * eased);
            }
        }
        t < 1.0
    });
    let done = guides.moving.is_empty();
    if done {
        guides.animating = None;
    }
    done
}

/// GPUI creates windows on the next turn of its loop, so the handle arrives from a task.
fn open(serial: u64, permission: Permission, at: (f64, f64), cx: &mut App) {
    let (width, height) = window_size(permission);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            point(px(at.0 as f32), px(at.1 as f32)),
            size(px(width as f32), px(height as f32)),
        ))),
        titlebar: None,
        focus: false,
        show: false,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        app_id: Some("berang".into()),
        ..Default::default()
    };
    let opened = cx.open_window(options, move |window, cx| {
        let kept = native::prepare(window);
        crate::log(&format!("guide no_activate={kept}"));
        cx.new(|_| GuideView { permission })
    });
    cx.spawn(async move |cx| {
        let result = opened.await;
        cx.update(|cx| arrived(serial, permission, result, cx));
    })
    .detach();
}

fn arrived(
    serial: u64,
    permission: Permission,
    result: anyhow::Result<WindowHandle<GuideView>>,
    cx: &mut App,
) {
    let handle = match result {
        Ok(handle) => handle,
        Err(error) => {
            crate::log(&format!("guide failed: {error:#}"));
            return;
        }
    };
    let native = handle
        .update(cx, |_, window, _| ns_window(window))
        .ok()
        .flatten();
    let wanted = cx
        .global::<Guides>()
        .panel
        .as_ref()
        .is_some_and(|panel| panel.serial == serial);
    let Some(native) = native.filter(|_| wanted) else {
        let _ = handle.update(cx, |_, window, _| window.remove_window());
        return;
    };
    let window = Open {
        handle,
        native,
        size: window_size(permission),
    };
    let panel = cx
        .global_mut::<Guides>()
        .panel
        .as_mut()
        .expect("a guide that is wanted");
    panel.window = Some(window.clone());
    let spot = panel.target.unwrap_or_default();
    native::place(&window.native, window.size, spot.0, spot.1);
    fade(&window, 0.0, 1.0, FADE_IN, cx);
}

struct GuideView {
    permission: Permission,
}

impl Render for GuideView {
    fn render(&mut self, window: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        let t = Theme::for_window(window);
        let (_, height) = window_size(self.permission);
        div().size_full().p(px(MARGIN as f32)).child(
            div()
                .w(px(CARD_WIDTH as f32))
                .h(px((height - 2.0 * MARGIN) as f32))
                .p(px(14.0))
                .flex()
                .flex_col()
                .gap(px(10.0))
                .rounded(px(16.0))
                .bg(t.card)
                .shadow(vec![BoxShadow {
                    color: t.floating_shadow.into(),
                    offset: point(px(0.0), px(3.0)),
                    blur_radius: px(6.0),
                    inset: false,
                    spread_radius: px(0.0),
                }])
                .child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(4.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(14.0))
                                .font_weight(FontWeight::EXTRA_BOLD)
                                .text_color(t.ink)
                                .child(rules::line(self.permission)),
                        )
                        .child(
                            t.button("close-guide", "Close", true)
                                .size(px(26.0))
                                .flex_none()
                                .rounded(px(8.0))
                                .text_size(px(16.0))
                                .font_weight(FontWeight::EXTRA_BOLD)
                                .text_color(t.soft)
                                .hover(move |style| style.text_color(t.ink))
                                .child("×")
                                .on_press(|_, _, cx| close(cx)),
                        ),
                )
                .child(
                    div().flex().justify_center().child(
                        // Berang's icon is a native view over this space: the drag out of a window has to start
                        // in AppKit.
                        canvas(
                            |bounds: Bounds<Pixels>, window, _| native::drag_icon(window, bounds),
                            |_, (), _, _| {},
                        )
                        .size(px(56.0)),
                    ),
                )
                .child(
                    div()
                        .text_align(TextAlign::Center)
                        .text_size(px(11.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(t.soft)
                        .child("Not in the list? Drag me in."),
                ),
        )
    }
}
