//! The tray menu uses native app commands.
//!
//! Mac and Windows use tray-icon's native backends. Linux uses its `ksni` backend, which speaks
//! StatusNotifierItem over D-Bus on its own thread, so GPUI needs no GTK loop.

use gpui::{App, Global};
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use crate::{Command, log};

#[cfg(target_os = "windows")]
use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent};

struct Tray(#[allow(dead_code)] TrayIcon);

impl Global for Tray {}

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
    let open = MenuItem::new("Open Berang", true, None);
    let read = MenuItem::new("Read", true, None);
    let quit = MenuItem::new("Quit", true, None);
    let menu = Menu::new();
    #[cfg(target_os = "linux")]
    let area = MenuItem::new("Read Screen Area", true, None);
    if let Err(error) = menu.append_items(&[
        &open,
        &read,
        #[cfg(target_os = "linux")]
        &area,
        &quit,
    ]) {
        log(&format!("tray menu: {error}"));
    }
    let (open_id, read_id, quit_id) = (open.id().clone(), read.id().clone(), quit.id().clone());
    #[cfg(target_os = "linux")]
    let area_id = area.id().clone();
    #[cfg(target_os = "windows")]
    let target = {
        let captured = std::sync::Arc::new(std::sync::Mutex::new(None));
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
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: MenuEvent| {
        #[cfg(target_os = "linux")]
        if event.id == area_id {
            let _ = tx.try_send(Command::ReadScreenArea);
            return;
        }
        let command = if event.id == open_id {
            Command::ShowWindow
        } else if event.id == read_id {
            #[cfg(not(target_os = "windows"))]
            let command = Command::Read;
            #[cfg(target_os = "windows")]
            let command = Command::Read(
                target.lock().expect("tray target").take(),
                std::time::Instant::now(),
            );
            command
        } else if event.id == quit_id {
            Command::Quit
        } else {
            return;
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
        Ok(tray) => {
            cx.set_global(Tray(tray));
            log("tray installed");
        }
        Err(error) => log(&format!("tray failed: {error}")),
    }
}
