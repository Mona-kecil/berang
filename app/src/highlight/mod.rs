//! The sentence and word highlight, drawn in a transparent overlay window that clicks pass through.
//!
//! The session says which sentence and word are heard (`Event::Highlight`). A platform's rectangle source turns
//! that into `Marks`, screen rectangles, by `locate`. The overlay draws them, and the rest of the platform's part
//! is `native`: prepare the window so it is transparent, clicks pass through, and it never takes focus; cover the
//! viewport; hide. Nothing eases, as in `Highlight.draw`.
//!
//! On the Mac, `locate` asks the app where the words are drawn (`platform::macos::geometry`), and asks again every
//! tick while a word is heard, so the highlight follows the page as it scrolls. On Windows, asking UI Automation
//! can take longer than a word lasts, so a worker thread asks (`platform::windows::geometry`), ticks itself, and
//! sends each answer back to be drawn, as model/Highlight.tla requires. Linux (the layer-shell highlight in
//! `platform/linux`) fills in `locate` and `native` later, and shares `line_shape` and `Overlay`.
//! Until Linux moves over, `main.rs` sends the session's words to `platform/linux/layer.rs` there and not to this
//! module, so no second overlay opens.

#![cfg_attr(
    target_os = "linux",
    allow(
        dead_code,
        reason = "only the Mac and Windows locate words until Linux plugs in its own"
    )
)]

pub(crate) mod shape;
mod view;

use berang_text::speakable::SourceSpan;
#[cfg(target_os = "macos")]
use std::time::Duration;

#[cfg(target_os = "macos")]
use gpui::Task;
use gpui::{
    App, AppContext as _, Bounds, Global, Rgba, WindowBackgroundAppearance, WindowBounds,
    WindowHandle, WindowKind, WindowOptions, point, px, rgb, size,
};

pub(crate) use view::Marks;
use view::Overlay;

#[cfg(target_os = "macos")]
use crate::platform::macos::overlay as native;
#[cfg(target_os = "windows")]
use crate::platform::windows::{geometry, overlay as native};

/// Nothing to prepare, place or hide yet.
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod native {
    use berang_text::page::start::Rect;
    use gpui::{App, Rgba, Window};

    pub fn prepare(_: &Window) {}
    pub fn place(_: &Window, _: Rect, _: &App) {}
    pub fn hide(_: &Window, _: &App) {}
    pub fn unit(_: &Window) -> f64 {
        1.0
    }
    pub fn accent() -> Option<Rgba> {
        None
    }
}

/// How often the Mac asks where the sentence is, so the highlight follows the page while it scrolls.
#[cfg(target_os = "macos")]
const TICK: Duration = Duration::from_millis(100);

/// The sentence and word being heard, as ranges of one block's text, in the page the session asked for as `page`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    pub page: u64,
    pub block: u32,
    pub sentence: SourceSpan,
    pub word: Option<SourceSpan>,
}

#[derive(Default)]
struct Highlight {
    window: Option<WindowHandle<Overlay>>,
    opening: bool,
    marks: Option<Marks>,
    /// The word being heard, until the highlight is hidden.
    spot: Option<Spot>,
    #[cfg(target_os = "macos")]
    ticker: Option<Task<()>>,
}

impl Global for Highlight {}

pub fn init(cx: &mut App) {
    cx.set_global(Highlight::default());
    #[cfg(target_os = "windows")]
    {
        let answers = geometry::start();
        cx.spawn(async move |cx| {
            while let Ok(found) = answers.recv().await {
                cx.update(|cx| arrived(found, cx));
            }
        })
        .detach();
    }
}

pub fn show(spot: Spot, cx: &mut App) {
    cx.global_mut::<Highlight>().spot = Some(spot);
    #[cfg(target_os = "windows")]
    geometry::follow(Some(spot));
    #[cfg(not(target_os = "windows"))]
    set(locate(&spot), cx);
    #[cfg(target_os = "macos")]
    if cx.global::<Highlight>().ticker.is_none() {
        let ticker = cx.spawn(async move |cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                cx.update(tick);
            }
        });
        cx.global_mut::<Highlight>().ticker = Some(ticker);
    }
}

pub fn hide(cx: &mut App) {
    let state = cx.global_mut::<Highlight>();
    state.spot = None;
    #[cfg(target_os = "macos")]
    {
        state.ticker = None;
    }
    #[cfg(target_os = "windows")]
    geometry::follow(None);
    set(None, cx);
}

/// Asks again where the word being heard is. It moves when the page scrolls, and it hides when another app is in
/// front.
#[cfg(target_os = "macos")]
fn tick(cx: &mut App) {
    if let Some(spot) = cx.global::<Highlight>().spot {
        set(locate(&spot), cx);
    }
}

/// The worker's answer for a word. Only the word heard now is drawn: the answer may have waited behind another
/// word, or the highlight may have been hidden since (model/Highlight.tla, DropStale).
#[cfg(target_os = "windows")]
fn arrived(found: geometry::Found, cx: &mut App) {
    if cx.global::<Highlight>().spot == Some(found.spot) {
        set(found.marks, cx);
    }
}

/// The color the app uses for what it marks: the system accent where there is one.
fn accent() -> Rgba {
    native::accent().unwrap_or(rgb(0x568AFF))
}

/// Where the sentence and word are on screen, or none when they aren't known or can't be seen.
#[cfg(target_os = "macos")]
fn locate(spot: &Spot) -> Option<Marks> {
    crate::platform::macos::geometry::locate(spot)
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn locate(_: &Spot) -> Option<Marks> {
    None
}

fn set(marks: Option<Marks>, cx: &mut App) {
    let state = cx.global_mut::<Highlight>();
    state.marks = marks;
    match state.window {
        Some(window) => apply(window, cx),
        None if state.marks.is_some() => open(cx),
        None => {}
    }
}

fn apply(window: WindowHandle<Overlay>, cx: &mut App) {
    let marks = cx.global::<Highlight>().marks.clone();
    let _ = window.update(cx, |overlay, window, cx| overlay.set(marks, window, cx));
}

/// GPUI creates windows on the next turn of its loop, so the handle arrives from a task.
fn open(cx: &mut App) {
    let state = cx.global_mut::<Highlight>();
    if std::mem::replace(&mut state.opening, true) {
        return;
    }
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            point(px(0.0), px(0.0)),
            size(px(1.0), px(1.0)),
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
    let opened = cx.open_window(options, |window, cx| {
        native::prepare(window);
        cx.new(|_| Overlay::default())
    });
    cx.spawn(async move |cx| {
        let result = opened.await;
        cx.update(|cx| {
            let state = cx.global_mut::<Highlight>();
            state.opening = false;
            match result {
                Ok(handle) => {
                    state.window = Some(handle);
                    apply(handle, cx);
                }
                Err(error) => crate::log(&format!("highlight failed: {error:#}")),
            }
        });
    })
    .detach();
}
