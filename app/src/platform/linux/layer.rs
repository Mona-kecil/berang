//! The Linux surfaces implement the overlay and desktop-managed cases in model/Place.tla.

use std::time::Duration;

use berang_voice::audio::Gate;
use futures_lite::future::race;
use gpui::ParentElement as _;
use gpui::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
use gpui::{
    App, AppContext, BackgroundExecutor, Bounds, Context, DisplayId, Global, IntoElement, Render,
    Styled, Window, WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind,
    WindowOptions, div, point, px, rgba, size,
};
use uuid::Uuid;

use super::geometry::{Mark, Monitor, Placement, Track, placement};
use super::hyprland::{Desktop, Feed, hyprland_dir};

const GEOMETRY_BUDGET: Duration = Duration::from_millis(40);

#[derive(Default)]
pub struct Layers {
    desktop_places_player: bool,
    display: Option<DisplayId>,
    mark: Option<Mark>,
    highlight: Option<WindowHandle<Highlight>>,
    highlight_opening: bool,
    watching: Option<(Gate, Track)>,
}

impl Global for Layers {}

/// Shows the player for a reading and, on Hyprland, keeps it and the highlight on the focused output until
/// `unwatch`. Watching again while one is running only reports whether the voice is playing.
///
/// Nothing here runs on a timer while no word is marked. Hyprland's event socket says when focus or layout
/// changed, the session says when the word changed, and only a marked word is looked at again, every 50 ms
/// while playing and every 250 ms while paused, with no query to Hyprland. A frame is drawn only when the
/// word or its rectangles differ.
pub fn watch(track: Track, playing: bool, cx: &mut App) {
    track.set_playing(playing);
    if cx.global::<Layers>().watching.is_some() {
        return;
    }
    let Some(dir) = hyprland_dir().filter(|_| uses_layers(cx)) else {
        crate::show_player(cx);
        return;
    };
    let gate = Gate::default();
    cx.global_mut::<Layers>().watching = Some((gate.clone(), track.clone()));
    cx.spawn(async move |cx| {
        let executor = cx.background_executor().clone();
        let Some(feed) = executor.spawn(async move { Feed::start(&dir) }).await else {
            crate::log("hyprland events unavailable");
            cx.update(|cx| {
                if !gate.stopped() {
                    crate::show_player(cx);
                }
            });
            return;
        };
        let (changes, woken, refresher) = (feed.changes(), track.woken(), feed.refresher());
        let mut asked = None;
        while !gate.stopped() {
            let desktop = feed.desktop();
            let next = measure(&executor, desktop.clone(), track.clone()).await;
            if feed.desktop().version != desktop.version {
                // Hyprland changed while the app was measured. The change also woke this loop.
                continue;
            }
            let stale = next.stale.map(|serial| (serial, desktop.version));
            cx.update(|cx| {
                if !gate.stopped() {
                    update(next, cx);
                }
            });
            if let Some(key) = stale
                && asked != Some(key)
            {
                // One question per word and per Hyprland state, so a window that never agrees isn't asked about forever.
                asked = Some(key);
                let refresher = refresher.clone();
                executor.spawn(async move { refresher.now() }).await;
                continue;
            }
            let timer = {
                let executor = executor.clone();
                let recheck = track.pace().recheck();
                async move {
                    match recheck {
                        Some(delay) => executor.timer(delay).await,
                        None => std::future::pending().await,
                    }
                }
            };
            race(
                async {
                    let _ = changes.recv().await;
                },
                race(
                    async {
                        let _ = woken.recv().await;
                    },
                    timer,
                ),
            )
            .await;
        }
        // Dropping the feed closes the event connection.
    })
    .detach();
}

async fn measure(executor: &BackgroundExecutor, desktop: Desktop, track: Track) -> Placement {
    let player = desktop.focused().cloned();
    let timer = executor.timer(GEOMETRY_BUDGET);
    executor
        .spawn(race(
            async move { placement(&desktop, &track).await },
            async move {
                timer.await;
                Placement {
                    player,
                    ..Default::default()
                }
            },
        ))
        .await
}

/// Ends the watch and closes the highlight surface, so nothing stays mapped between readings.
pub fn unwatch(cx: &mut App) {
    if let Some((gate, track)) = cx.global_mut::<Layers>().watching.take() {
        gate.stop();
        track.wake();
    }
    close_highlight(cx);
}

pub fn uses_layers(cx: &App) -> bool {
    gpui::guess_compositor() == "Wayland" && !cx.global::<Layers>().desktop_places_player
}

pub fn player_display(cx: &App) -> Option<DisplayId> {
    cx.global::<Layers>().display
}

pub fn desktop_places_player(cx: &mut App) {
    cx.global_mut::<Layers>().desktop_places_player = true;
    close_highlight(cx);
}

fn surface(namespace: &str, anchor: Anchor) -> LayerShellOptions {
    LayerShellOptions {
        namespace: namespace.into(),
        layer: Layer::Overlay,
        anchor,
        keyboard_interactivity: KeyboardInteractivity::None,
        ..Default::default()
    }
}

pub fn player_kind() -> WindowKind {
    WindowKind::LayerShell(surface("berang-player", Anchor::RIGHT))
}

fn display(monitor: &Monitor, cx: &App) -> Option<DisplayId> {
    // GPUI derives the Wayland display UUID from wl_output.name, the connector name in hyprctl.
    let connector = Uuid::new_v5(&Uuid::NAMESPACE_DNS, monitor.name.as_bytes());
    cx.displays()
        .iter()
        .find(|display| display.uuid().ok() == Some(connector))
        .map(|display| display.id())
}

fn update(next: Placement, cx: &mut App) {
    if !uses_layers(cx) {
        return;
    }
    if let Some(monitor) = &next.player {
        let current = display(monitor, cx);
        let layers = cx.global_mut::<Layers>();
        if layers.display != current {
            layers.display = current;
            crate::hide_player(cx);
            hide_highlight(cx);
        }
    }
    crate::show_player(cx);
    let Some(monitor) = next.player else {
        set_mark(None, cx);
        return;
    };
    set_mark(next.highlight, cx);
    show_highlight(&monitor, cx);
}

fn set_mark(mark: Option<Mark>, cx: &mut App) {
    let layers = cx.global_mut::<Layers>();
    let changed = match (&layers.mark, &mark) {
        (Some(old), Some(next)) => old.serial != next.serial || old.rects != next.rects,
        (None, None) => false,
        _ => true,
    };
    layers.mark = mark;
    if changed && let Some(handle) = layers.highlight {
        let _ = handle.update(cx, |_, window, _| window.refresh());
    }
}

fn close_highlight(cx: &mut App) {
    hide_highlight(cx);
    if let Some(handle) = cx.global_mut::<Layers>().highlight.take() {
        let _ = handle.update(cx, |_, window, _| window.remove_window());
    }
}

pub fn hide_highlight(cx: &mut App) {
    // Clearing the buffer avoids a compositor exit animation of the last visible word.
    set_mark(None, cx);
}

fn show_highlight(monitor: &Monitor, cx: &mut App) {
    let Some(display) = display(monitor, cx) else {
        return;
    };
    let output = monitor.rect();
    if let Some(handle) = cx.global::<Layers>().highlight
        && handle
            .update(cx, |view, _, _| view.output == output)
            .unwrap_or(false)
    {
        return;
    }
    if cx.global::<Layers>().highlight_opening {
        return;
    }
    if let Some(handle) = cx.global_mut::<Layers>().highlight.take() {
        let _ = handle.update(cx, |_, window, _| window.remove_window());
    }
    cx.global_mut::<Layers>().highlight_opening = true;
    // Keep one transparent surface per active output. Word changes repaint its contents,
    // with no surface moves, compositor transitions, or interpolation.
    let options = WindowOptions {
        kind: WindowKind::LayerShell(LayerShellOptions {
            exclusive_zone: Some(px(-1.0)),
            ..surface("berang-highlight", Anchor::TOP | Anchor::LEFT)
        }),
        display_id: Some(display),
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            point(px(0.0), px(0.0)),
            size(px(output.width as f32), px(output.height as f32)),
        ))),
        window_background: WindowBackgroundAppearance::Transparent,
        titlebar: None,
        focus: false,
        is_resizable: false,
        ..Default::default()
    };
    let opening = cx.open_window(options, move |window, cx| {
        window.set_input_region(Some(&[]));
        cx.new(|_| Highlight {
            output,
            last_word: None,
        })
    });
    cx.spawn(async move |cx| {
        let opened = opening.await;
        cx.update(|cx| {
            cx.global_mut::<Layers>().highlight_opening = false;
            match opened {
                Ok(handle)
                    if uses_layers(cx)
                        && crate::player_visible(cx)
                        && player_display(cx) == Some(display) =>
                {
                    cx.global_mut::<Layers>().highlight = Some(handle);
                }
                Ok(handle) => {
                    let _ = handle.update(cx, |_, window, _| window.remove_window());
                }
                Err(error) => crate::log(&format!("highlight failed: {error:#}")),
            }
        });
    })
    .detach();
}

struct Highlight {
    output: berang_text::page::start::Rect,
    last_word: Option<u64>,
}

impl Render for Highlight {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut view = div().size_full();
        if let Some(mark) = &cx.global::<Layers>().mark
            && mark.monitor.rect() == self.output
        {
            if self.last_word != Some(mark.serial) {
                self.last_word = Some(mark.serial);
                if crate::logging() {
                    let lag_ms = mark.measured.duration_since(mark.heard).as_secs_f64() * 1000.0
                        + mark.measured.elapsed().as_secs_f64() * 1000.0;
                    crate::log(&format!(
                        "highlight word={} lag_ms={lag_ms:.1} {:?}",
                        mark.serial, mark.rects
                    ));
                }
            }
            for rect in &mark.rects {
                view = view.child(
                    div()
                        .absolute()
                        .left(px(rect.x as f32))
                        .top(px(rect.y as f32))
                        .w(px(rect.width as f32))
                        .h(px(rect.height as f32))
                        .rounded(px(4.0))
                        .bg(rgba(0x568aff59)),
                );
            }
        }
        view
    }
}
