//! The sentence and word highlight, drawn in a transparent overlay window that clicks pass through.
//!
//! The session says which sentence and word are heard (`Event::Highlight`). A platform's rectangle source turns
//! that into `Marks`, screen rectangles, by `locate`. The overlay draws them, and the rest of the platform's part
//! is `native`: prepare the window so it is transparent, clicks pass through, and it never takes focus; cover the
//! viewport; hide. Nothing eases, as in `Highlight.draw`.
//!
//! On the Mac, `locate` asks the app where the words are drawn (`platform::macos::geometry`), and asks again every
//! tick while a word is heard, so the highlight follows the page as it scrolls. Windows (W3) and Linux (the
//! layer-shell highlight in `platform/linux`) fill in `locate` and `native`, and share `line_shape` and `Overlay`.
//! Until Linux moves over, `main.rs` sends the session's words to `platform/linux/layer.rs` there and not to this
//! module, so no second overlay opens.

#![cfg_attr(
    not(target_os = "macos"),
    allow(
        dead_code,
        reason = "only the Mac locates words until Windows (W3) and Linux plug in theirs"
    )
)]

pub(crate) mod shape;
mod view;

use berang_text::speakable::SourceSpan;
use std::time::Duration;

use gpui::{
    App, AppContext as _, Bounds, Global, Rgba, Task, WindowBackgroundAppearance, WindowBounds,
    WindowHandle, WindowKind, WindowOptions, point, px, rgb, size,
};

pub(crate) use view::Marks;
use view::Overlay;

#[cfg(target_os = "macos")]
use crate::platform::macos::overlay as native;

/// Nothing to prepare, place or hide yet.
#[cfg(not(target_os = "macos"))]
mod native {
    use berang_text::page::start::Rect;
    use gpui::{App, Rgba, Window};

    pub fn prepare(_: &Window) {}
    pub fn place(_: &Window, _: Rect, _: &App) {}
    pub fn hide(_: &Window, _: &App) {}
    pub fn accent() -> Option<Rgba> {
        None
    }
}

/// How often the Mac asks where the sentence is, so the highlight follows the page while it scrolls.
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
    ticker: Option<Task<()>>,
}

impl Global for Highlight {}

pub fn init(cx: &mut App) {
    cx.set_global(Highlight::default());
}

pub fn show(spot: Spot, cx: &mut App) {
    cx.global_mut::<Highlight>().spot = Some(spot);
    set(locate(&spot), cx);
    if cfg!(target_os = "macos") && cx.global::<Highlight>().ticker.is_none() {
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
    state.ticker = None;
    set(None, cx);
}

/// Asks again where the word being heard is. It moves when the page scrolls, and it hides when another app is in
/// front.
fn tick(cx: &mut App) {
    if let Some(spot) = cx.global::<Highlight>().spot {
        set(locate(&spot), cx);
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

#[cfg(not(target_os = "macos"))]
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
