#[cfg(target_os = "windows")]
mod clipboard;
mod data;
mod files;
#[cfg(target_os = "macos")]
mod guide;
mod highlight;
mod main_window;
#[cfg(not(target_os = "linux"))]
mod native;
mod platform;
mod player;
mod read;
mod shortcuts;
mod tips;
mod tray;
mod voices;

use std::io::Write as _;
use std::path::PathBuf;
use std::time::Instant;

use berang_session::{Command as SessionCommand, Event, Snapshot, Status};
#[cfg(any(target_os = "windows", target_os = "linux"))]
use berang_voice::audio::Gate;
use gpui::{AnyWindowHandle, App, AppContext, Global, QuitMode};
use gpui_platform::application;

use data::Data;
#[cfg(target_os = "linux")]
use platform::linux::layer;
use player::Player;
use read::{Capture, Reader};
use tips::Tip;

static LOG: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();

#[cfg(target_os = "linux")]
fn logging() -> bool {
    LOG.get().is_some_and(Option::is_some)
}

static STARTED: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

/// Prints a line, and appends it to `--log FILE` so a run started with `open` can be checked. Each line starts with
/// the milliseconds since Berang started, so a log shows where the time went.
pub fn log(line: &str) {
    let line = format!(
        "[{:>6} ms] {line}",
        STARTED.get_or_init(Instant::now).elapsed().as_millis()
    );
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
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    ReadScreenArea,
    /// The tray's Update to item.
    #[cfg(target_os = "macos")]
    Update,
    PlayPause,
    Stop,
    ShowWindow,
    Quit,
}

#[derive(Default)]
struct Slot {
    handle: Option<AnyWindowHandle>,
    opening: bool,
}

struct Shell {
    player: Slot,
    main: Slot,
    data: Data,
    reader: Reader,
    snapshot: Option<Snapshot>,
    tip: Option<Tip>,
    pick_tip: bool,
    /// Whether the reading that began is of an app's page.
    began_app: bool,
    tip_timer: Option<gpui::Task<()>>,
    /// The version a daily update check found, until the user looks at it.
    #[cfg(target_os = "macos")]
    update: Option<String>,
    #[cfg(target_os = "macos")]
    shortcuts: platform::macos::shortcuts::Controller,
    #[cfg(target_os = "macos")]
    activity: Option<platform::macos::ReadingActivity>,
}

impl Global for Shell {}

pub fn run(command: Command, cx: &mut App) {
    log(&format!("command {command:?}"));
    match command {
        #[cfg(not(target_os = "windows"))]
        Command::Read => read(Instant::now(), false, cx),
        #[cfg(target_os = "windows")]
        Command::Read(target, requested) => read(requested, false, cx, target),
        #[cfg(target_os = "linux")]
        Command::ReadShortcut => read(Instant::now(), true, cx),
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        Command::ReadScreenArea => {
            learn_tip(Tip::Area, cx);
            send(SessionCommand::OpenArea, cx);
        }
        #[cfg(target_os = "macos")]
        Command::Update => platform::macos::updater::check(cx),
        Command::PlayPause => send(SessionCommand::PlayPause, cx),
        Command::Stop => {
            #[cfg(target_os = "macos")]
            {
                cx.global_mut::<Shell>().activity = None;
            }
            send(SessionCommand::Stop, cx);
        }
        Command::ShowWindow => main_window::show(cx),
        Command::Quit => {
            send(SessionCommand::Stop, cx);
            cx.quit();
        }
    }
}

fn read(
    requested: Instant,
    shortcut: bool,
    cx: &mut App,
    #[cfg(target_os = "windows")] target: Option<read::Target>,
) {
    #[cfg(target_os = "linux")]
    let target = platform::linux::grab::frontmost().map_err(|error| format!("{error:#}"));
    #[cfg(target_os = "macos")]
    {
        let shell = cx.global_mut::<Shell>();
        if shell.activity.is_none() {
            shell.activity = platform::macos::ReadingActivity::begin();
        }
    }
    #[cfg(target_os = "macos")]
    let target = platform::macos::frontmost::current()
        .ok_or_else(|| "Click the app you want to hear, then choose Read again.".to_owned());
    #[cfg(target_os = "windows")]
    let clipboard = clipboard::text(cx).unwrap_or_default();
    cx.global_mut::<Shell>().reader.read(
        Capture {
            target,
            #[cfg(target_os = "windows")]
            clipboard,
            requested,
        },
        shortcut,
    );
}

/// The read shortcut. While reading it moves to text selected in the page being read, or else pauses or resumes
/// (model/Jump.tla). Otherwise it reads the app in front.
#[cfg(target_os = "macos")]
fn read_or_pause(cx: &mut App) {
    let active = snapshot(cx)
        .filter(|snapshot| matches!(snapshot.status, Status::Playing | Status::Paused))
        .map(|snapshot| snapshot.reading.as_ref().map(|reading| reading.page));
    match active {
        // JumpPage: the copied page is asked, not the app in front.
        Some(page) => send(
            SessionCommand::ReadShortcut(page.and_then(platform::macos::geometry::selection)),
            cx,
        ),
        None => read(Instant::now(), false, cx),
    }
}

/// What a failure's button does when it names a permission: the Mac opens System Settings with its guide beside it.
pub(crate) fn open_settings(permission: berang_session::Permission, cx: &mut App) {
    #[cfg(target_os = "macos")]
    guide::open_settings(permission, cx);
    #[cfg(not(target_os = "macos"))]
    let _ = (permission, cx);
}

fn send(command: SessionCommand, cx: &App) {
    cx.global::<Shell>().reader.session.send(command);
}

fn snapshot(cx: &App) -> Option<&Snapshot> {
    cx.global::<Shell>().snapshot.as_ref()
}

fn player_visible(cx: &App) -> bool {
    snapshot(cx).is_some_and(|snapshot| snapshot.status != Status::Idle)
}

fn session_event(event: Event, cx: &mut App) {
    match event {
        Event::Snapshot(snapshot) => {
            let shell = cx.global_mut::<Shell>();
            if shell
                .snapshot
                .as_ref()
                .is_some_and(|previous| previous.status != Status::Idle)
                && snapshot.status == Status::Idle
            {
                shell.tip = None;
                shell.tip_timer = None;
                shell.pick_tip = false;
                #[cfg(target_os = "macos")]
                {
                    shell.activity = None;
                }
            }
            #[cfg(target_os = "macos")]
            if snapshot.status != Status::Idle && shell.activity.is_none() {
                shell.activity = platform::macos::ReadingActivity::begin();
            }
            if let Some(error) = &snapshot.failure {
                log(&format!("reading failed: {}", error.message));
            }
            if shell.snapshot.as_ref().map(|previous| previous.status) != Some(snapshot.status) {
                log(&format!("session {:?}", snapshot.status));
            }
            if let Some(staged) = &snapshot.staged
                && shell
                    .snapshot
                    .as_ref()
                    .and_then(|previous| previous.staged.as_ref())
                    != Some(staged)
            {
                log(&format!("staged {}", staged.path));
            }
            shell.data.update(&snapshot);
            let file = snapshot.reading.as_ref().map(|reading| reading.file);
            #[cfg(target_os = "linux")]
            let snapshot_playing = snapshot.status == Status::Playing;
            shell.snapshot = Some(*snapshot);
            if shell.pick_tip
                && let Some(file) = file
            {
                begin_tip(file, cx);
            }
            if player_visible(cx) {
                #[cfg(target_os = "linux")]
                {
                    let track = cx.global::<Shell>().reader.track.clone();
                    layer::watch(track, snapshot_playing, cx);
                }
                #[cfg(not(target_os = "linux"))]
                show_player(cx);
                refresh_player(cx);
            } else {
                hide_player(cx);
                #[cfg(target_os = "linux")]
                layer::unwatch(cx);
            }
            main_window::refresh(cx);
            tray::refresh(cx);
            #[cfg(target_os = "macos")]
            platform::macos::shortcuts::set_reading(player_visible(cx), cx);
        }
        #[cfg(target_os = "macos")]
        Event::Jumped => {
            log("jumped to the selection");
            learn_tip(Tip::Jump, cx);
        }
        #[cfg(not(target_os = "linux"))]
        Event::Highlight {
            page,
            block,
            sentence,
            word,
        } => highlight::show(
            highlight::Spot {
                page,
                block,
                sentence,
                word,
            },
            cx,
        ),
        #[cfg(not(target_os = "linux"))]
        Event::HideHighlight => highlight::hide(cx),
        Event::Positions(bytes) => cx.global::<Shell>().data.store_positions(&bytes),
        #[cfg(target_os = "macos")]
        Event::Authorize {
            id,
            source: berang_session::Source::Area,
        } => {
            let shell = cx.global_mut::<Shell>();
            let asked = shell.data.preferences.asked_screen_recording;
            let mut now = asked;
            let result = platform::macos::capture::authorize(&mut now);
            if now != asked {
                shell.data.preferences.asked_screen_recording = now;
                shell.data.store_preferences();
            }
            shell
                .reader
                .session
                .send(SessionCommand::Authorized { id, result });
        }
        #[cfg(target_os = "macos")]
        Event::DiscardPage => platform::macos::geometry::clear(),
        #[cfg(target_os = "macos")]
        Event::Scroll { page, block } => {
            log(&format!("reading block {block}"));
            platform::macos::geometry::scroll(page, block);
        }
        #[cfg(target_os = "windows")]
        Event::DiscardPage => platform::windows::geometry::clear(),
        #[cfg(target_os = "windows")]
        Event::Scroll { page, block } => {
            log(&format!("reading block {block}"));
            platform::windows::geometry::scroll(page, block);
        }
        #[cfg(target_os = "linux")]
        Event::Highlight {
            page, block, word, ..
        } => cx.global::<Shell>().reader.track.heard(page, block, word),
        #[cfg(target_os = "linux")]
        Event::HideHighlight => {
            cx.global::<Shell>().reader.track.hide();
            layer::hide_highlight(cx);
        }
        #[cfg(target_os = "linux")]
        Event::DiscardPage => cx.global::<Shell>().reader.track.clear(),
        Event::Began { app } => {
            let shell = cx.global_mut::<Shell>();
            shell.tip = None;
            shell.tip_timer = None;
            shell.pick_tip = true;
            shell.began_app = app;
        }
        event => cx.global_mut::<Shell>().reader.platform_event(event),
    }
}

/// PlayerTips.tla, Begin and Expire. Dropping the old task cancels its timer.
fn begin_tip(file: bool, cx: &mut App) {
    let shell = cx.global_mut::<Shell>();
    shell.pick_tip = false;
    shell.tip = shell.data.preferences.tips.next(file, shell.began_app);
    if shell.tip.is_none() {
        return;
    }
    shell.data.store_preferences();
    let timer = cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(std::time::Duration::from_secs(12))
            .await;
        cx.update(|cx| {
            let shell = cx.global_mut::<Shell>();
            shell.tip = None;
            shell.tip_timer = None;
            refresh_player(cx);
        });
    });
    cx.global_mut::<Shell>().tip_timer = Some(timer);
}

/// The keys of the shortcuts that work, for tips that name them.
pub(crate) fn tip_keys(cx: &App) -> tips::Keys {
    #[cfg(target_os = "macos")]
    {
        let shortcuts = &cx.global::<Shell>().shortcuts;
        let keys = |action| {
            shortcuts
                .is_working(action)
                .then(|| shortcuts.shown(action).replace(' ', "\u{00A0}"))
        };
        tips::Keys {
            page: keys(shortcuts::Action::Page),
            area: keys(shortcuts::Action::Area),
            faster: keys(shortcuts::Action::Faster),
            slower: keys(shortcuts::Action::Slower),
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = cx;
        tips::Keys::default()
    }
}

pub(crate) fn learn_tip(tip: Tip, cx: &mut App) {
    let shell = cx.global_mut::<Shell>();
    if shell.data.preferences.tips.learn(tip) {
        shell.data.store_preferences();
    }
    if shell.tip == Some(tip) {
        shell.tip = None;
        shell.tip_timer = None;
        cx.defer(refresh_player);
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
    let options = player::options(cx);
    #[cfg(target_os = "linux")]
    let (using_layers, display) = (layer::uses_layers(cx), options.display_id);
    let opened = cx.open_window(options, move |window, cx| {
        #[cfg(not(target_os = "linux"))]
        log(&format!(
            "player no_activate={}",
            native::no_activate(window)
        ));
        #[cfg(target_os = "linux")]
        log(&format!("player overlay={using_layers}"));
        cx.new(|cx| Player::new(window, cx))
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
                        if player_visible(cx) {
                            show_player(cx);
                        }
                        return;
                    }
                    cx.global_mut::<Shell>().player.handle = Some(handle.into());
                    log("player opened");
                    if !player_visible(cx) {
                        hide_player(cx);
                    }
                }
                #[cfg(target_os = "linux")]
                Err(error) if error.is::<gpui::layer_shell::LayerShellNotSupportedError>() => {
                    layer::desktop_places_player(cx);
                    if player_visible(cx) {
                        show_player(cx);
                    }
                }
                Err(error) => log(&format!("player failed: {error:#}")),
            }
        });
    })
    .detach();
}

fn initialize(
    data: Data,
    reader: Reader,
    #[cfg(target_os = "macos")] shortcuts: platform::macos::shortcuts::Controller,
    cx: &mut App,
) {
    cx.set_global(Shell {
        player: Slot::default(),
        main: Slot::default(),
        data,
        reader,
        snapshot: None,
        tip: None,
        pick_tip: false,
        began_app: false,
        tip_timer: None,
        #[cfg(target_os = "macos")]
        update: None,
        #[cfg(target_os = "macos")]
        shortcuts,
        #[cfg(target_os = "macos")]
        activity: None,
    });
    #[cfg(target_os = "linux")]
    cx.set_global(layer::Layers::default());
    #[cfg(not(target_os = "linux"))]
    highlight::init(cx);
    #[cfg(target_os = "macos")]
    guide::init(cx);
    main_window::bind_keys(cx);
}

fn main() {
    STARTED.get_or_init(Instant::now);
    let mut args = std::env::args().skip(1);
    #[cfg(target_os = "linux")]
    let plain_launch = std::env::args().len() == 1;
    let mut log_file = None;
    let mut open_window = false;
    #[cfg(all(target_os = "macos", debug_assertions))]
    let (mut read_after, mut area_after, mut update_after, mut stage) = (None, None, None, None);
    #[cfg(target_os = "linux")]
    let (mut send_read, mut shortcut) = (false, platform::linux::shortcut::DEFAULT_TRIGGER.into());
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    let mut save_page = None;
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--open" => open_window = true,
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
            // Reads the app in front after a delay, so a test can bring a window forward first.
            #[cfg(all(target_os = "macos", debug_assertions))]
            "--read-after" => {
                read_after = args
                    .next()
                    .and_then(|seconds| seconds.parse::<f64>().ok())
                    .map(std::time::Duration::from_secs_f64);
            }
            // Starts the screen area picker after a delay, or opens a file in the window as if it were dropped.
            #[cfg(all(target_os = "macos", debug_assertions))]
            "--area-after" => {
                area_after = args
                    .next()
                    .and_then(|seconds| seconds.parse::<f64>().ok())
                    .map(std::time::Duration::from_secs_f64);
            }
            // Chooses the tray's Update to item after a delay.
            #[cfg(all(target_os = "macos", debug_assertions))]
            "--update-after" => {
                update_after = args
                    .next()
                    .and_then(|seconds| seconds.parse::<f64>().ok())
                    .map(std::time::Duration::from_secs_f64);
            }
            #[cfg(all(target_os = "macos", debug_assertions))]
            "--stage" => stage = args.next().map(PathBuf::from),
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
            platform::windows::grab::Grabber::connect()?.save(&target, &Gate::default(), &path)?;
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
    let instance = match platform::linux::instance::Instance::claim() {
        Ok(Some(instance)) => instance,
        Ok(None) if plain_launch || open_window => {
            if let Err(error) = platform::linux::instance::send_open() {
                log(&format!("{error:#}"));
                std::process::exit(1);
            }
            return;
        }
        Ok(None) => {
            log("Berang is already running.");
            std::process::exit(1);
        }
        Err(error) => {
            log(&format!("{error:#}"));
            std::process::exit(1);
        }
    };
    log(&format!("start pid={}", std::process::id()));

    let application = application().with_quit_mode(QuitMode::Explicit);
    // Finder's Open With and a double-click send the file here, before or after the app is ready.
    #[cfg(target_os = "macos")]
    let (opened, files_opened) = async_channel::unbounded::<PathBuf>();
    #[cfg(target_os = "macos")]
    application.on_open_urls(move |urls| {
        // Like the Swift app, only the first file of a batch is opened.
        if let Some(path) = urls.iter().find_map(|url| files::path_of_url(url)) {
            let _ = opened.try_send(path);
        }
    });
    application.run(move |cx| {
        let data = Data::load();
        let (reader, events) = Reader::start(&data);
        #[cfg(target_os = "macos")]
        let (shortcuts, presses) = platform::macos::shortcuts::start(&data.preferences.shortcuts);
        initialize(
            data,
            reader,
            #[cfg(target_os = "macos")]
            shortcuts,
            cx,
        );
        Reader::observe(events, cx);
        cx.set_activation_policy(gpui::ActivationPolicy::Accessory);
        #[cfg(target_os = "macos")]
        platform::macos::frontmost::watch();
        tray::install(cx);
        #[cfg(target_os = "macos")]
        platform::macos::shortcuts::observe(presses, cx);
        #[cfg(target_os = "macos")]
        platform::macos::updater::start(cx);
        #[cfg(target_os = "macos")]
        cx.spawn(async move |cx| {
            while let Ok(path) = files_opened.recv().await {
                cx.update(|cx| {
                    log(&format!("open file {}", path.display()));
                    main_window::open_file(&path, cx);
                });
            }
        })
        .detach();
        #[cfg(target_os = "linux")]
        platform::linux::shortcut::install(cx, instance, shortcut);
        // Preload.tla: warm the voice, text-cleanup regexes, audio device, and trust state in the background.
        send(SessionCommand::Preload, cx);
        let _ = std::thread::Builder::new()
            .name("berang-warm".into())
            .spawn(|| {
                berang_text::speakable::warm();
                berang_voice::audio::warm_device();
                #[cfg(target_os = "macos")]
                let _ = platform::macos::grab::trusted();
            });
        if open_window {
            run(Command::ShowWindow, cx);
        }
        #[cfg(all(target_os = "macos", debug_assertions))]
        if let Some(path) = stage.as_deref().and_then(|path| path.to_str()) {
            send(
                SessionCommand::Stage {
                    path: path.to_owned(),
                    title: files::title(std::path::Path::new(path)),
                },
                cx,
            );
        }
        #[cfg(all(target_os = "macos", debug_assertions))]
        if let Some(delay) = area_after {
            cx.spawn(async move |cx| {
                cx.background_executor().timer(delay).await;
                cx.update(|cx| run(Command::ReadScreenArea, cx));
            })
            .detach();
        }
        #[cfg(all(target_os = "macos", debug_assertions))]
        if let Some(delay) = update_after {
            cx.spawn(async move |cx| {
                cx.background_executor().timer(delay).await;
                cx.update(|cx| run(Command::Update, cx));
            })
            .detach();
        }
        #[cfg(all(target_os = "macos", debug_assertions))]
        if let Some(delay) = read_after {
            cx.spawn(async move |cx| {
                cx.background_executor().timer(delay).await;
                cx.update(|cx| run(Command::Read, cx));
            })
            .detach();
        }
    });
}
