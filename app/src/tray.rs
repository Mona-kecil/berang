//! The tray icon and its menu, the same items as the Mac menu bar's: what is being read, Read This Page (Pause or
//! Resume while reading), Stop, Open Berang, and Quit Berang.
//!
//! Read Screen Area is on Linux and the Mac, and Update to is left out until the app has an updater.
//!
//! Mac and Windows use tray-icon's native backends. Linux uses its `ksni` backend, which speaks
//! StatusNotifierItem over D-Bus on its own thread, so GPUI needs no GTK loop.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use berang_session::{Snapshot, Status};
use gpui::{App, Global};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use crate::{Command, log};

#[cfg(target_os = "windows")]
use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent};

/// What the menu needs to know about the player.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct State {
    status: Status,
    reading: Option<Reading>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Reading {
    title: String,
    /// Only a file shows how far along it is.
    percent: Option<u32>,
}

impl State {
    fn new(snapshot: Option<&Snapshot>) -> Self {
        let Some(snapshot) = snapshot else {
            return Self::default();
        };
        Self {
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
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    Area,
    Open,
    Quit,
}

impl Item {
    fn id(self) -> &'static str {
        match self {
            Self::Status => "status",
            Self::Read => "read",
            Self::Stop => "stop",
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            Self::Area => "area",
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
#[cfg(any(target_os = "linux", target_os = "macos"))]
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
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    entries.push(item(Item::Area, AREA, true));
    if state.active() {
        entries.push(item(Item::Stop, "Stop", true));
    }
    entries.push(Entry::Separator);
    entries.push(item(Item::Open, "Open Berang", true));
    entries.push(item(Item::Quit, "Quit Berang", true));
    entries
}

/// What the menu shows: the entries, and the shortcut that reads, when one is registered.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Layout {
    entries: Vec<Entry>,
    shortcut: Option<String>,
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
                self.layout = layout;
            }
            Err(error) => log(&format!("tray menu: {error}")),
        }
    }
}

/// Follows the player: the status line, Pause or Resume, and Stop appear and go with the session.
pub fn refresh(cx: &mut App) {
    if !cx.has_global::<Tray>() {
        return;
    }
    let state = State::new(crate::snapshot(cx));
    let tray = cx.global_mut::<Tray>();
    tray.toggles.store(state.active(), Ordering::Relaxed);
    let layout = Layout {
        entries: entries(&state),
        shortcut: tray.layout.shortcut.clone(),
    };
    tray.show(layout);
}

/// The hook for shortcut registration: the keys that read, such as `Alt+Escape`, or `None` when none works.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn set_shortcut(keys: Option<String>, cx: &mut App) {
    if !cx.has_global::<Tray>() {
        return;
    }
    let tray = cx.global_mut::<Tray>();
    let layout = Layout {
        entries: tray.layout.entries.clone(),
        shortcut: keys,
    };
    tray.show(layout);
}

/// A 32 x 32 filled circle, black on clear, so a Mac template icon follows the menu bar.
fn icon() -> Icon {
    const N: u32 = 32;
    let mut rgba = Vec::with_capacity((N * N * 4) as usize);
    for y in 0..N {
        for x in 0..N {
            let (dx, dy) = (x as f32 - 15.5, y as f32 - 15.5);
            let inside = dx * dx + dy * dy <= 13.0 * 13.0;
            rgba.extend_from_slice(&[0, 0, 0, if inside { 255 } else { 0 }]);
        }
    }
    Icon::from_rgba(rgba, N, N).expect("32 x 32 RGBA is a valid icon")
}

pub fn install(cx: &mut App) {
    let layout = Layout {
        entries: entries(&State::new(crate::snapshot(cx))),
        shortcut: None,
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
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            id if id == Item::Area.id() => Command::ReadScreenArea,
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
    let builder = builder.with_icon_templated(icon());
    #[cfg(not(target_os = "macos"))]
    let builder = builder.with_icon(icon());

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

    #[test]
    #[cfg(any(target_os = "linux", target_os = "macos"))]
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
        };
        assert_eq!(labels(&state)[0], "Reading: Tom && Jerry");
    }

    #[test]
    fn playing_without_a_reading_has_no_status_line() {
        let state = State {
            status: Status::Playing,
            reading: None,
        };
        assert_eq!(labels(&state)[..2], ["Pause", "Stop"]);
    }

    #[test]
    fn items_have_distinct_ids() {
        let ids = [Item::Status, Item::Read, Item::Stop, Item::Open, Item::Quit].map(Item::id);
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        assert!(!ids.contains(&Item::Area.id()));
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
