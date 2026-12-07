//! The thin Berang app: a tray icon with Read and Quit, and a floating player that never takes the keyboard.
//!
//! Linux and Windows read the app in front. The Mac reads the clipboard.

#[cfg(not(target_os = "linux"))]
mod clipboard;
#[cfg(not(target_os = "linux"))]
mod native;
mod platform;
mod read;
mod tray;
mod views;

use std::io::Write as _;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Instant;

use berang_voice::audio::Gate;
use gpui::{
    AnyWindowHandle, App, AppContext, Bounds, Global, QuitMode, WindowBackgroundAppearance,
    WindowBounds, WindowKind, WindowOptions, point, px, size,
};
use gpui_platform::application;

#[cfg(target_os = "linux")]
use platform::linux::{geometry::Track, layer};
use read::{Finished, Job, ReadLoop, State};
use views::Player;

const PLAYER_W: f32 = 64.0;
const PLAYER_H: f32 = 200.0;

static LOG: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();

#[cfg(target_os = "linux")]
fn logging() -> bool {
    LOG.get().is_some_and(Option::is_some)
}

/// Prints a line, and appends it to `--log FILE` so a run started with `open` can be checked.
pub fn log(line: &str) {
    eprintln!("{line}");
    if let Some(Some(path)) = LOG.get()
        && let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
    {
        let _ = writeln!(file, "{line}");
    }
}

/// What the tray and the player can ask for.
#[derive(Clone, Copy, Debug)]
pub enum Command {
    #[cfg(not(target_os = "windows"))]
    Read,
    #[cfg(target_os = "windows")]
    Read(Option<platform::windows::grab::Target>, Instant),
    #[cfg(target_os = "linux")]
    ReadShortcut,
    Toggle,
    Close,
    Quit,
}

#[derive(Default)]
struct Slot {
    handle: Option<AnyWindowHandle>,
    opening: bool,
}

struct Shell {
    player: Slot,
    read: ReadLoop,
    gate: Option<Gate>,
    jobs: mpsc::Sender<Job>,
}

impl Global for Shell {}

pub fn run(command: Command, cx: &mut App) {
    log(&format!("command {command:?}"));
    match command {
        #[cfg(not(target_os = "windows"))]
        Command::Read => read(Instant::now(), cx),
        #[cfg(target_os = "windows")]
        Command::Read(target, requested) => read(requested, cx, target),
        #[cfg(target_os = "linux")]
        Command::ReadShortcut => {
            // model/ReadShortcut.tla: an active or paused read stops, including one waiting for text.
            if cx.global::<Shell>().read.state() == State::Idle {
                read(Instant::now(), cx);
            } else {
                stop(cx);
            }
        }
        Command::Toggle => toggle(cx),
        Command::Close => stop(cx),
        Command::Quit => {
            stop(cx);
            cx.quit();
        }
    }
}

fn read(
    requested: Instant,
    cx: &mut App,
    #[cfg(target_os = "windows")] target: Option<platform::windows::grab::Target>,
) {
    #[cfg(target_os = "linux")]
    let target = platform::linux::grab::frontmost().map_err(|error| format!("{error:#}"));
    #[cfg(not(target_os = "linux"))]
    let text = clipboard::text(cx).unwrap_or_default();
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    if text.trim().is_empty() {
        log("the clipboard has no text");
        return;
    }
    let shell = cx.global_mut::<Shell>();
    if let Some(old) = shell.gate.take() {
        old.stop();
    }
    let gate = Gate::default();
    shell.gate = Some(gate.clone());
    let session = shell.read.start();
    #[cfg(target_os = "linux")]
    let track = Track::default();
    let _ = shell.jobs.send(Job {
        session,
        #[cfg(not(target_os = "linux"))]
        text,
        gate: gate.clone(),
        requested,
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        target,
        #[cfg(target_os = "linux")]
        track: track.clone(),
    });
    #[cfg(target_os = "linux")]
    layer::start(gate, track, cx);
    #[cfg(not(target_os = "linux"))]
    show_player(cx);
    refresh_player(cx);
}

fn toggle(cx: &mut App) {
    let shell = cx.global_mut::<Shell>();
    let state = shell.read.toggle();
    if let Some(gate) = &shell.gate {
        match state {
            State::Paused => gate.pause(),
            State::Reading => gate.resume(),
            State::Idle => {}
        }
    }
    refresh_player(cx);
}

fn stop(cx: &mut App) {
    let shell = cx.global_mut::<Shell>();
    if let Some(gate) = shell.gate.take() {
        gate.stop();
    }
    shell.read.stop();
    hide_player(cx);
    #[cfg(target_os = "linux")]
    layer::hide_highlight(cx);
}

fn finished(done: Finished, cx: &mut App) {
    if let Some(error) = &done.error {
        log(&format!("reading failed: {error}"));
    }
    let shell = cx.global_mut::<Shell>();
    if shell.read.finished(done.session) {
        shell.gate = None;
        hide_player(cx);
        #[cfg(target_os = "linux")]
        layer::hide_highlight(cx);
    }
}

fn hide_player(cx: &mut App) {
    if let Some(handle) = cx.global_mut::<Shell>().player.handle.take() {
        let _ = handle.update(cx, |_, window, _| window.remove_window());
    }
}

fn refresh_player(cx: &mut App) {
    if let Some(handle) = cx.global::<Shell>().player.handle {
        let _ = handle.update(cx, |_, window, _| window.refresh());
    }
}

/// Opens the player unless it is open or being opened. GPUI creates windows on the next turn of its loop,
/// so the handle arrives from a task.
fn show_player(cx: &mut App) {
    let (handle, opening) = {
        let player = &cx.global::<Shell>().player;
        (player.handle, player.opening)
    };
    let open = handle.is_some_and(|handle| handle.update(cx, |_, _, _| ()).is_ok());
    if open || opening {
        return;
    }
    cx.global_mut::<Shell>().player.opening = true;
    let options = player_options(cx);
    #[cfg(target_os = "linux")]
    let (using_layers, display) = (layer::uses_layers(cx), options.display_id);
    let opened = cx.open_window(options, move |_window, cx| {
        #[cfg(not(target_os = "linux"))]
        log(&format!(
            "player no_activate={}",
            native::no_activate(_window)
        ));
        #[cfg(target_os = "linux")]
        log(&format!("player overlay={using_layers}"));
        cx.new(|_| Player)
    });
    cx.spawn(async move |cx| {
        let result = opened.await;
        cx.update(|cx| {
            cx.global_mut::<Shell>().player.opening = false;
            match result {
                Ok(handle) => {
                    #[cfg(target_os = "linux")]
                    if using_layers && layer::player_display(cx) != display {
                        let _ = handle.update(cx, |_, window, _| window.remove_window());
                        if reading(cx) {
                            show_player(cx);
                        }
                        return;
                    }
                    cx.global_mut::<Shell>().player.handle = Some(handle.into());
                    log("player opened");
                    if cx.global::<Shell>().read.state() == State::Idle {
                        hide_player(cx);
                    }
                }
                #[cfg(target_os = "linux")]
                Err(error) if error.is::<gpui::layer_shell::LayerShellNotSupportedError>() => {
                    layer::desktop_places_player(cx);
                    if reading(cx) {
                        show_player(cx);
                    }
                }
                Err(error) => log(&format!("player failed: {error:#}")),
            }
        });
    })
    .detach();
}

fn player_options(cx: &App) -> WindowOptions {
    let screen = cx.primary_display().map(|display| display.bounds().size);
    let (screen_w, screen_h) = screen
        .map(|s| (s.width, s.height))
        .unwrap_or((px(1440.0), px(900.0)));
    let bounds = Bounds {
        origin: point(screen_w - px(PLAYER_W), (screen_h - px(PLAYER_H)) / 2.0),
        size: size(px(PLAYER_W), px(PLAYER_H)),
    };
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus: false,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        app_id: Some("berang".into()),
        ..Default::default()
    };
    #[cfg(target_os = "linux")]
    let options = if layer::uses_layers(cx) {
        WindowOptions {
            kind: layer::player_kind(),
            display_id: layer::player_display(cx),
            ..options
        }
    } else {
        WindowOptions {
            kind: WindowKind::Normal,
            ..options
        }
    };
    options
}

#[cfg(target_os = "linux")]
fn reading(cx: &App) -> bool {
    cx.global::<Shell>().read.state() != State::Idle
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mut log_file = None;
    #[cfg(target_os = "linux")]
    let (mut send_read, mut shortcut) = (false, platform::linux::shortcut::DEFAULT_TRIGGER.into());
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    let mut save_page = None;
    while let Some(flag) = args.next() {
        match flag.as_str() {
            #[cfg(target_os = "linux")]
            "--read" => send_read = true,
            #[cfg(target_os = "linux")]
            "--read-shortcut" => {
                shortcut = args
                    .next()
                    .filter(|trigger| !trigger.starts_with('-'))
                    .unwrap_or_else(|| {
                        eprintln!("--read-shortcut needs a trigger, such as LOGO+r.");
                        std::process::exit(2);
                    });
            }
            "--log" => log_file = args.next().map(PathBuf::from),
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            "--save-page" => save_page = args.next().map(PathBuf::from),
            #[cfg(target_os = "windows")]
            "--dump-tree" => {
                save_page = Some(args.next().map(PathBuf::from).unwrap_or_else(|| {
                    eprintln!("--dump-tree needs a file path");
                    std::process::exit(2);
                }));
            }
            other => eprintln!("ignoring unknown argument {other}"),
        }
    }
    let _ = LOG.set(log_file);
    #[cfg(target_os = "linux")]
    if send_read {
        if let Err(error) = platform::linux::instance::send_read() {
            log(&format!("{error:#}"));
            std::process::exit(1);
        }
        return;
    }
    #[cfg(target_os = "windows")]
    if let Some(path) = save_page {
        let result = (|| -> anyhow::Result<()> {
            let target = platform::windows::grab::frontmost()
                .ok_or_else(|| anyhow::anyhow!("No other app is in front"))?;
            platform::windows::grab::Grabber::connect()?.read(
                &target,
                &Gate::default(),
                Some(&path),
            )?;
            Ok(())
        })();
        if let Err(error) = result {
            log(&format!("save page failed: {error:#}"));
            std::process::exit(1);
        }
        return;
    }
    #[cfg(target_os = "linux")]
    if let Some(path) = save_page {
        let result = (|| -> anyhow::Result<()> {
            let target = platform::linux::grab::frontmost()?;
            platform::linux::grab::Grabber::connect()?.read(
                &target,
                &Gate::default(),
                Some(&path),
            )?;
            Ok(())
        })();
        if let Err(error) = result {
            log(&format!("save page failed: {error:#}"));
            std::process::exit(1);
        }
        return;
    }
    #[cfg(target_os = "linux")]
    let instance = platform::linux::instance::Instance::claim().unwrap_or_else(|error| {
        log(&format!("{error:#}"));
        std::process::exit(1);
    });
    log(&format!("start pid={}", std::process::id()));

    application()
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx| {
            let (jobs, done) = read::spawn();
            cx.set_global(Shell {
                player: Slot::default(),
                read: ReadLoop::default(),
                gate: None,
                jobs,
            });
            #[cfg(target_os = "linux")]
            cx.set_global(layer::Layers::default());
            // A tray app: no Dock icon, never the frontmost app.
            cx.set_activation_policy(gpui::ActivationPolicy::Accessory);
            tray::install(cx);
            #[cfg(target_os = "linux")]
            platform::linux::shortcut::install(cx, instance, shortcut);
            cx.spawn(async move |cx| {
                while let Ok(done) = done.recv().await {
                    cx.update(|cx| finished(done, cx));
                }
            })
            .detach();
        });
}
