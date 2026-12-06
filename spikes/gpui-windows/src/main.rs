//! Spike P2: can GPUI make Berang's two windows on Mac, Windows 11, and Hyprland?
//!
//! The player never takes keyboard focus. The highlight draws over another app and passes
//! clicks through. A tray icon shows and hides both. There is no global shortcut;
//! `--show-after <seconds>` stands in for it.

mod native;
mod tray;
mod views;

use std::io::Write as _;
use std::path::PathBuf;
use std::time::Duration;

use gpui::{
    AnyWindowHandle, App, AppContext, Bounds, Entity, Global, Pixels, QuitMode, Render, Window,
    WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, point, px, size,
};
use gpui_platform::application;

use views::{Highlight, Player};

const PLAYER_W: f32 = 64.0;
const PLAYER_H: f32 = 200.0;

/// A screen rectangle in points, origin at the top left of the primary display.
#[derive(Clone, Copy, Debug)]
pub struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

struct Args {
    show_after: Option<f32>,
    highlight: Option<Rect>,
    log: Option<PathBuf>,
}

impl Args {
    fn parse() -> Self {
        let mut args = Args { show_after: None, highlight: None, log: None };
        let mut it = std::env::args().skip(1);
        while let Some(flag) = it.next() {
            match flag.as_str() {
                "--show-after" => args.show_after = it.next().and_then(|v| v.parse().ok()),
                "--highlight" => args.highlight = it.next().and_then(|v| parse_rect(&v)),
                "--log" => args.log = it.next().map(PathBuf::from),
                other => eprintln!("ignoring unknown argument {other}"),
            }
        }
        args
    }
}

fn parse_rect(text: &str) -> Option<Rect> {
    let v: Vec<f32> = text.split(',').filter_map(|p| p.trim().parse().ok()).collect();
    let [x, y, w, h] = v[..] else { return None };
    Some(Rect { x, y, w, h })
}

static LOG: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();

/// Prints a line, and appends it to `--log` so a run started with `open` can be checked.
pub fn log(line: &str) {
    eprintln!("{line}");
    if let Some(Some(path)) = LOG.get()
        && let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path)
    {
        let _ = writeln!(file, "{line}");
    }
}

/// What the tray and the buttons can ask for.
#[derive(Clone, Copy, Debug)]
pub enum Command {
    ShowPlayer,
    HidePlayer,
    ShowHighlight,
    HideHighlight,
    Quit,
}

/// One window the tray can show and hide. `opening` covers the gap while GPUI creates it.
#[derive(Default)]
struct Slot {
    handle: Option<AnyWindowHandle>,
    opening: bool,
}

#[derive(Default)]
struct Shell {
    player: Slot,
    highlight: Slot,
    highlight_rect: Option<Rect>,
}

impl Global for Shell {}

pub fn run(command: Command, cx: &mut App) {
    log(&format!("command {command:?}"));
    match command {
        Command::ShowPlayer => show_player(cx),
        Command::HidePlayer => hide(cx, |shell| &mut shell.player),
        Command::ShowHighlight => show_highlight(cx),
        Command::HideHighlight => hide(cx, |shell| &mut shell.highlight),
        Command::Quit => cx.quit(),
    }
}

fn hide(cx: &mut App, slot: fn(&mut Shell) -> &mut Slot) {
    if let Some(handle) = slot(cx.global_mut::<Shell>()).handle.take() {
        let _ = handle.update(cx, |_, window, _| window.remove_window());
    }
}

/// Opens a window into `slot` unless it is already open or being opened. GPUI creates windows
/// on the next turn of its loop, so the handle arrives from a task.
fn open_in<V: Render + 'static>(
    cx: &mut App,
    slot: fn(&mut Shell) -> &mut Slot,
    name: &'static str,
    options: WindowOptions,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) {
    let current = slot(cx.global_mut::<Shell>()).handle;
    let open = current.is_some_and(|handle| handle.update(cx, |_, _, _| ()).is_ok());
    if open || slot(cx.global_mut::<Shell>()).opening {
        return;
    }
    slot(cx.global_mut::<Shell>()).opening = true;
    let opened = cx.open_window(options, build);
    cx.spawn(async move |cx| {
        let result = opened.await;
        cx.update(|cx| {
            let slot = slot(cx.global_mut::<Shell>());
            slot.opening = false;
            match result {
                Ok(handle) => {
                    slot.handle = Some(handle.into());
                    log(&format!("{name} opened"));
                }
                Err(error) => log(&format!("{name} failed: {error:#}")),
            }
        });
    })
    .detach();
}

fn display_size(cx: &App) -> (Pixels, Pixels) {
    cx.primary_display()
        .map(|display| display.bounds().size)
        .map(|s| (s.width, s.height))
        .unwrap_or((px(1440.0), px(900.0)))
}

fn show_player(cx: &mut App) {
    let (screen_w, screen_h) = display_size(cx);
    let bounds = Bounds {
        origin: point(screen_w - px(PLAYER_W), (screen_h - px(PLAYER_H)) / 2.0),
        size: size(px(PLAYER_W), px(PLAYER_H)),
    };
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus: false,
        show: true,
        kind: player_kind(),
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        app_id: Some("berang-spike".into()),
        ..Default::default()
    };
    open_in(cx, |shell| &mut shell.player, "player", options, |window, cx| {
        log(&format!("player no_activate={}", native::no_activate(window)));
        cx.new(|_| Player::default())
    });
}

fn show_highlight(cx: &mut App) {
    let rect = cx
        .global::<Shell>()
        .highlight_rect
        .unwrap_or(Rect { x: 100.0, y: 100.0, w: 320.0, h: 120.0 });
    let bounds = Bounds {
        origin: point(px(rect.x), px(rect.y)),
        size: size(px(rect.w), px(rect.h)),
    };
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus: false,
        show: true,
        kind: highlight_kind(rect),
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        app_id: Some("berang-spike-highlight".into()),
        ..Default::default()
    };
    open_in(cx, |shell| &mut shell.highlight, "highlight", options, |window, cx| {
        log(&format!("highlight click_through={}", native::click_through(window)));
        cx.new(|_| Highlight)
    });
}

#[cfg(not(target_os = "linux"))]
fn player_kind() -> WindowKind {
    WindowKind::PopUp
}

#[cfg(not(target_os = "linux"))]
fn highlight_kind(_rect: Rect) -> WindowKind {
    WindowKind::PopUp
}

/// Hyprland: a layer-shell surface on the overlay layer, on the right edge, with no keyboard focus.
/// With only RIGHT anchored the compositor centers it vertically.
#[cfg(target_os = "linux")]
fn player_kind() -> WindowKind {
    use gpui::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
    WindowKind::LayerShell(LayerShellOptions {
        namespace: "berang-player".into(),
        layer: Layer::Overlay,
        anchor: Anchor::RIGHT,
        keyboard_interactivity: KeyboardInteractivity::None,
        ..Default::default()
    })
}

/// A layer surface has no absolute position, so it is anchored top left with margins.
#[cfg(target_os = "linux")]
fn highlight_kind(rect: Rect) -> WindowKind {
    use gpui::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
    WindowKind::LayerShell(LayerShellOptions {
        namespace: "berang-highlight".into(),
        layer: Layer::Overlay,
        anchor: Anchor::TOP | Anchor::LEFT,
        margin: Some((px(rect.y), px(0.0), px(0.0), px(rect.x))),
        keyboard_interactivity: KeyboardInteractivity::None,
        ..Default::default()
    })
}

fn main() {
    let args = Args::parse();
    let _ = LOG.set(args.log.clone());
    log(&format!("start pid={}", std::process::id()));

    application().with_quit_mode(QuitMode::Explicit).run(move |cx| {
        cx.set_global(Shell { highlight_rect: args.highlight, ..Default::default() });
        // A menu bar utility: no Dock icon, never the frontmost app.
        cx.set_activation_policy(gpui::ActivationPolicy::Accessory);

        tray::install(cx);

        if args.highlight.is_some() {
            run(Command::ShowHighlight, cx);
        }
        match args.show_after {
            None => run(Command::ShowPlayer, cx),
            Some(seconds) => cx
                .spawn(async move |cx| {
                    cx.background_executor().timer(Duration::from_secs_f32(seconds)).await;
                    cx.update(|cx| run(Command::ShowPlayer, cx));
                })
                .detach(),
        }
    });
}
