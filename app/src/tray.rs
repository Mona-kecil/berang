//! The tray icon and its menu, the same items as the Mac menu bar's: what is being read, Read This Page (Pause or
//! Resume while reading), Stop, Read a Screen Area, Open Berang, and Quit Berang.
//!
//! Read Screen Area is on every platform. Update to, and a dot on the icon, appear while the Mac's updater has an
//! update waiting for you (`set_update`).
//!
//! Mac and Windows use tray-icon's native backends. Linux uses its `ksni` backend, which speaks
//! StatusNotifierItem over D-Bus on its own thread, so GPUI needs no GTK loop.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use berang_session::{Snapshot, Status};
use gpui::{App, Global};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

#[cfg(target_os = "macos")]
use crate::platform::update;
use crate::{Command, log};

#[cfg(target_os = "windows")]
use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent};

/// What the menu needs to know about the player.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct State {
    status: Status,
    reading: Option<Reading>,
    /// The version an update waits with.
    update: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Reading {
    title: String,
    /// Only a file shows how far along it is.
    percent: Option<u32>,
}

impl State {
    fn new(snapshot: Option<&Snapshot>, update: Option<String>) -> Self {
        let Some(snapshot) = snapshot else {
            return Self {
                update,
                ..Self::default()
            };
        };
        Self {
            update,
            status: snapshot.status,
            reading: snapshot.reading.as_ref().map(|reading| Reading {
                title: reading.title.clone(),
                percent: reading.file.then(|| percent(reading.block, reading.total)),
            }),
        }
    }

    fn active(&self) -> bool {
        matches!(self.status, Status::Playing | Status::Paused)
    }
}

/// Blocks read out of all blocks, rounded, as the Mac menu shows it.
fn percent(block: u32, total: u32) -> u32 {
    if total == 0 {
        return 0;
    }
    let total = u64::from(total);
    ((u64::from(block) * 100 + total / 2) / total).min(100) as u32
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Item {
    Status,
    Read,
    Stop,
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    Area,
    #[cfg(target_os = "macos")]
    Update,
    Open,
    Quit,
}

impl Item {
    fn id(self) -> &'static str {
        match self {
            Self::Status => "status",
            Self::Read => "read",
            Self::Stop => "stop",
            #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
            Self::Area => "area",
            #[cfg(target_os = "macos")]
            Self::Update => "update",
            Self::Open => "open",
            Self::Quit => "quit",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Entry {
    Item {
        item: Item,
        label: String,
        enabled: bool,
    },
    Separator,
}

fn item(item: Item, label: impl Into<String>, enabled: bool) -> Entry {
    Entry::Item {
        item,
        label: label.into(),
        enabled,
    }
}

/// The Mac menu bar's wording, and the tray's wording elsewhere.
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
const AREA: &str = if cfg!(target_os = "macos") {
    "Read a Screen Area"
} else {
    "Read Screen Area"
};

/// `&` makes the next letter a keyboard mnemonic on Windows and Linux, so a title's own `&` is doubled.
fn escape(title: &str) -> String {
    title.replace('&', "&&")
}

/// The Mac menu bar's order and labels. Items that don't apply are left out, not greyed.
fn entries(state: &State) -> Vec<Entry> {
    let mut entries = Vec::new();
    if state.active()
        && let Some(reading) = &state.reading
    {
        let verb = if state.status == Status::Playing {
            "Reading"
        } else {
            "Paused"
        };
        let progress = reading
            .percent
            .map_or_else(String::new, |percent| format!(" ({percent}%)"));
        entries.push(item(
            Item::Status,
            format!("{verb}: {}{progress}", escape(&reading.title)),
            false,
        ));
    }
    let read = match state.status {
        Status::Playing => "Pause",
        Status::Paused => "Resume",
        _ => "Read This Page",
    };
    entries.push(item(Item::Read, read, true));
    if state.active() {
        entries.push(item(Item::Stop, "Stop", true));
    }
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    entries.push(item(Item::Area, AREA, true));
    entries.push(Entry::Separator);
    #[cfg(target_os = "macos")]
    if let Some(version) = &state.update {
        entries.push(item(Item::Update, update::label(version), true));
    }
    entries.push(item(Item::Open, "Open Berang", true));
    entries.push(item(Item::Quit, "Quit Berang", true));
    entries
}

/// What the menu shows: the entries, the shortcut that reads when one is registered, and whether the icon wears a
/// dot because something waits for you.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Layout {
    entries: Vec<Entry>,
    shortcut: Option<String>,
    dot: bool,
}

impl Layout {
    /// The menu's labels, for the log, so a run started with `open` shows what the menu offers.
    fn describe(&self) -> String {
        let labels: Vec<_> = self
            .entries
            .iter()
            .map(|entry| match entry {
                Entry::Item { label, .. } => label.as_str(),
                Entry::Separator => "-",
            })
            .collect();
        format!("{labels:?} dot={}", self.dot)
    }
}

/// Mac and Windows draw an accelerator beside the label. Linux's StatusNotifierItem menu can't, so the label carries it.
fn build(layout: &Layout) -> anyhow::Result<Menu> {
    let menu = Menu::new();
    for entry in &layout.entries {
        match entry {
            Entry::Separator => menu.append(&PredefinedMenuItem::separator())?,
            Entry::Item {
                item,
                label,
                enabled,
            } => {
                let shortcut = layout.shortcut.as_deref().filter(|_| *item == Item::Read);
                #[cfg(target_os = "linux")]
                let (label, accelerator) = (
                    shortcut.map_or_else(|| label.clone(), |keys| format!("{label} ({keys})")),
                    None,
                );
                #[cfg(not(target_os = "linux"))]
                let (label, accelerator) =
                    (label.clone(), shortcut.and_then(|keys| keys.parse().ok()));
                menu.append(&MenuItem::with_id(item.id(), label, *enabled, accelerator))?;
            }
        }
    }
    Ok(menu)
}

struct Tray {
    icon: TrayIcon,
    layout: Layout,
    /// Whether Read This Page pauses or resumes, for the menu thread, which can't see the session.
    toggles: Arc<AtomicBool>,
}

impl Global for Tray {}

impl Tray {
    fn show(&mut self, layout: Layout) {
        if layout == self.layout {
            return;
        }
        match build(&layout) {
            Ok(menu) => {
                self.icon.set_menu(Some(Box::new(menu)));
                if layout.dot != self.layout.dot {
                    self.show_dot(layout.dot);
                    log(&format!("tray menu {}", layout.describe()));
                }
                self.layout = layout;
            }
            Err(error) => log(&format!("tray menu: {error}")),
        }
    }

    /// The Mac draws the icon as a template, so the menu bar colors it. Windows and Linux keep it black.
    fn show_dot(&self, dot: bool) {
        #[cfg(target_os = "macos")]
        let result = self.icon.set_icon_templated(Some(icon(dot)));
        #[cfg(not(target_os = "macos"))]
        let result = self.icon.set_icon(Some(icon(dot)));
        if let Err(error) = result {
            log(&format!("tray icon: {error}"));
        }
        let name = if dot {
            "Berang, needs attention"
        } else {
            "Berang"
        };
        let _ = self.icon.set_tooltip(Some(name));
    }
}

/// Follows the player: the status line, Pause or Resume, and Stop appear and go with the session.
pub fn refresh(cx: &mut App) {
    if !cx.has_global::<Tray>() {
        return;
    }
    #[cfg(target_os = "macos")]
    let waiting = update_waiting(cx);
    #[cfg(not(target_os = "macos"))]
    let waiting = None;
    let state = State::new(crate::snapshot(cx), waiting);
    let tray = cx.global_mut::<Tray>();
    tray.toggles.store(state.active(), Ordering::Relaxed);
    let layout = Layout {
        entries: entries(&state),
        shortcut: tray.layout.shortcut.clone(),
        dot: state.update.is_some(),
    };
    tray.show(layout);
}

/// The hook for the updater: the version an update waits with, or `None` once you've looked at it or it is gone.
/// The menu offers Update to that version, and the icon wears a dot.
#[cfg(target_os = "macos")]
pub fn set_update(version: Option<String>, cx: &mut App) {
    log(&format!("update waiting: {version:?}"));
    cx.global_mut::<crate::Shell>().update = version;
    refresh(cx);
    crate::main_window::refresh(cx);
}

/// The version an update waits with, which Settings offers in place of Check now.
#[cfg(target_os = "macos")]
pub fn update_waiting(cx: &App) -> Option<String> {
    cx.global::<crate::Shell>().update.clone()
}

/// The hook for shortcut registration: the keys that read, such as `Alt+Escape`, or `None` when none works.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn set_shortcut(keys: Option<String>, cx: &mut App) {
    if !cx.has_global::<Tray>() {
        return;
    }
    let tray = cx.global_mut::<Tray>();
    let layout = Layout {
        shortcut: keys,
        ..tray.layout.clone()
    };
    tray.show(layout);
}

const HEIGHT: u32 = 32;

/// A 32 x 32 filled circle, black on clear, so a Mac template icon follows the menu bar. With a dot, the bitmap is
/// wider, and a small circle sits apart from the first at its top right. Returns the RGBA bytes and the width.
fn bitmap(dot: bool) -> (Vec<u8>, u32) {
    let width = if dot { HEIGHT + 12 } else { HEIGHT };
    let mut rgba = Vec::with_capacity((width * HEIGHT * 4) as usize);
    for y in 0..HEIGHT {
        for x in 0..width {
            let (px, py) = (x as f32, y as f32);
            let (dx, dy) = (px - 15.5, py - 15.5);
            let in_circle = dx * dx + dy * dy <= 13.0 * 13.0;
            let (dx, dy) = (px - 37.5, py - 6.5);
            let in_dot = dot && dx * dx + dy * dy <= 5.5 * 5.5;
            rgba.extend_from_slice(&[0, 0, 0, if in_circle || in_dot { 255 } else { 0 }]);
        }
    }
    (rgba, width)
}

fn icon(dot: bool) -> Icon {
    let (rgba, width) = bitmap(dot);
    Icon::from_rgba(rgba, width, HEIGHT).expect("a filled RGBA bitmap is a valid icon")
}

pub fn install(cx: &mut App) {
    let layout = Layout {
        entries: entries(&State::new(crate::snapshot(cx), None)),
        shortcut: None,
        dot: false,
    };
    let menu = match build(&layout) {
        Ok(menu) => menu,
        Err(error) => {
            log(&format!("tray menu: {error}"));
            Menu::new()
        }
    };
    let toggles = Arc::new(AtomicBool::new(false));
    #[cfg(target_os = "windows")]
    let target = {
        let captured = Arc::new(std::sync::Mutex::new(None));
        let target = captured.clone();
        TrayIconEvent::set_event_handler(Some(move |event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left | MouseButton::Right,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                *target.lock().expect("tray target") = crate::platform::windows::grab::frontmost();
            }
        }));
        captured
    };

    let (tx, rx) = async_channel::unbounded();
    let toggling = toggles.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        let command = match event.id.0.as_str() {
            id if id == Item::Read.id() => {
                #[cfg(target_os = "windows")]
                let target = target.lock().expect("tray target").take();
                if toggling.load(Ordering::Relaxed) {
                    Command::PlayPause
                } else {
                    #[cfg(not(target_os = "windows"))]
                    let command = Command::Read;
                    #[cfg(target_os = "windows")]
                    let command = Command::Read(target, std::time::Instant::now());
                    command
                }
            }
            id if id == Item::Stop.id() => Command::Stop,
            #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
            id if id == Item::Area.id() => Command::ReadScreenArea,
            #[cfg(target_os = "macos")]
            id if id == Item::Update.id() => Command::Update,
            id if id == Item::Open.id() => Command::ShowWindow,
            id if id == Item::Quit.id() => Command::Quit,
            _ => return,
        };
        let _ = tx.try_send(command);
    })));
    cx.spawn(async move |cx| {
        while let Ok(command) = rx.recv().await {
            cx.update(|cx| crate::run(command, cx));
        }
    })
    .detach();

    let builder = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("Berang");
    #[cfg(target_os = "macos")]
    let builder = builder.with_icon_templated(icon(false));
    #[cfg(not(target_os = "macos"))]
    let builder = builder.with_icon(icon(false));

    match builder.build() {
        Ok(icon) => {
            cx.set_global(Tray {
                icon,
                layout,
                toggles,
            });
            log("tray installed");
        }
        Err(error) => log(&format!("tray failed: {error}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(title: &str, percent: Option<u32>) -> Option<Reading> {
        Some(Reading {
            title: title.into(),
            percent,
        })
    }

    fn labels(state: &State) -> Vec<String> {
        entries(state)
            .into_iter()
            .map(|entry| match entry {
                Entry::Item { label, .. } => label,
                Entry::Separator => "-".into(),
            })
            .filter(|label| !label.contains("Screen Area"))
            .collect()
    }

    /// MenuBar.swift lists Read This Page, Stop, then Read a Screen Area.
    #[test]
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    fn stop_comes_before_the_screen_area_while_reading() {
        let state = State {
            status: Status::Playing,
            reading: reading("A page", None),
            update: None,
        };
        let entries = entries(&state);
        assert_eq!(
            entries[1..4],
            [
                item(Item::Read, "Pause", true),
                item(Item::Stop, "Stop", true),
                item(Item::Area, AREA, true)
            ]
        );
    }

    #[test]
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    fn the_screen_area_follows_read() {
        let state = State::default();
        assert_eq!(
            entries(&state)[..2],
            [
                item(Item::Read, "Read This Page", true),
                item(Item::Area, AREA, true)
            ]
        );
    }

    #[test]
    fn idle_menu_has_read_open_and_quit() {
        for status in [
            Status::Idle,
            Status::Downloading,
            Status::Loading,
            Status::Recognizing,
            Status::Failed,
        ] {
            let state = State {
                status,
                reading: None,
                update: None,
            };
            assert_eq!(
                labels(&state),
                ["Read This Page", "-", "Open Berang", "Quit Berang"],
                "{status:?}"
            );
        }
    }

    #[test]
    fn playing_a_file_shows_progress_pause_and_stop() {
        let state = State {
            status: Status::Playing,
            reading: reading("Moby Dick", Some(42)),
            update: None,
        };
        assert_eq!(
            labels(&state),
            [
                "Reading: Moby Dick (42%)",
                "Pause",
                "Stop",
                "-",
                "Open Berang",
                "Quit Berang"
            ]
        );
    }

    #[test]
    fn paused_text_resumes_without_progress() {
        let state = State {
            status: Status::Paused,
            reading: reading("A page", None),
            update: None,
        };
        assert_eq!(
            labels(&state),
            [
                "Paused: A page",
                "Resume",
                "Stop",
                "-",
                "Open Berang",
                "Quit Berang"
            ]
        );
    }

    #[test]
    fn the_status_line_is_disabled_and_the_rest_are_enabled() {
        let state = State {
            status: Status::Playing,
            reading: reading("x", None),
            update: None,
        };
        for entry in entries(&state) {
            if let Entry::Item { item, enabled, .. } = entry {
                assert_eq!(enabled, item != Item::Status, "{item:?}");
            }
        }
    }

    #[test]
    fn a_title_keeps_its_ampersand() {
        let state = State {
            status: Status::Playing,
            reading: reading("Tom & Jerry", None),
            update: None,
        };
        assert_eq!(labels(&state)[0], "Reading: Tom && Jerry");
    }

    #[test]
    fn playing_without_a_reading_has_no_status_line() {
        let state = State {
            status: Status::Playing,
            reading: None,
            update: None,
        };
        assert_eq!(labels(&state)[..2], ["Pause", "Stop"]);
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn a_waiting_update_adds_its_item_before_open() {
        let state = State {
            update: Some("0.2.0".into()),
            ..State::default()
        };
        assert_eq!(
            labels(&state),
            [
                "Read This Page",
                "-",
                "Update to 0.2.0…",
                "Open Berang",
                "Quit Berang"
            ]
        );
        assert_eq!(labels(&State::default()).len(), 4);
    }

    #[test]
    fn the_dot_sits_apart_from_the_circle() {
        let alpha = |dot: bool, x: u32, y: u32| {
            let (rgba, width) = bitmap(dot);
            rgba[((y * width + x) * 4 + 3) as usize]
        };
        let (plain, width) = bitmap(false);
        assert_eq!((plain.len(), width), (32 * 32 * 4, 32));
        assert_eq!(bitmap(true).1, 44);
        assert_eq!(alpha(true, 15, 15), 255);
        assert_eq!(alpha(true, 37, 6), 255);
        assert_eq!(alpha(true, 30, 6), 0);
    }

    #[test]
    fn items_have_distinct_ids() {
        let ids = [Item::Status, Item::Read, Item::Stop, Item::Open, Item::Quit].map(Item::id);
        #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
        assert!(!ids.contains(&Item::Area.id()));
        #[cfg(target_os = "macos")]
        assert!(!ids.contains(&Item::Update.id()));
        #[cfg(target_os = "macos")]
        assert_ne!(Item::Update.id(), Item::Area.id());
        for (index, id) in ids.iter().enumerate() {
            assert!(!ids[..index].contains(id), "{id}");
        }
    }

    #[test]
    fn percent_rounds_and_stays_in_range() {
        assert_eq!(percent(0, 0), 0);
        assert_eq!(percent(0, 3), 0);
        assert_eq!(percent(1, 3), 33);
        assert_eq!(percent(2, 3), 67);
        assert_eq!(percent(3, 3), 100);
        assert_eq!(percent(9, 3), 100);
    }
}
