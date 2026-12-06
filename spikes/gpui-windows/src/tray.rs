//! Tray icon with Show player, Hide player, Show highlight, Hide highlight, and Quit.
//!
//! Mac and Windows use tray-icon's native backends. Linux uses its `ksni` backend, which
//! speaks StatusNotifierItem over D-Bus on its own thread, so GPUI needs no GTK loop.

use gpui::{App, Global};
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use crate::{Command, log};

struct Tray(#[allow(dead_code)] TrayIcon);

impl Global for Tray {}

/// A 32 x 32 filled circle. Black on clear, so a Mac template icon follows the menu bar.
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
    let items = [
        (Command::ShowPlayer, MenuItem::new("Show player", true, None)),
        (Command::HidePlayer, MenuItem::new("Hide player", true, None)),
        (Command::ShowHighlight, MenuItem::new("Show highlight", true, None)),
        (Command::HideHighlight, MenuItem::new("Hide highlight", true, None)),
        (Command::Quit, MenuItem::new("Quit", true, None)),
    ];
    let menu = Menu::new();
    for (command, item) in &items {
        if matches!(command, Command::HideHighlight | Command::Quit) {
            let _ = menu.append(&PredefinedMenuItem::separator());
        }
        if let Err(error) = menu.append(item) {
            log(&format!("tray menu: {error}"));
        }
    }
    let ids: Vec<(MenuId, Command)> =
        items.iter().map(|(command, item)| (item.id().clone(), *command)).collect();

    let (tx, rx) = async_channel::unbounded();
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: MenuEvent| {
        if let Some((_, command)) = ids.iter().find(|(id, _)| *id == event.id) {
            let _ = tx.try_send(*command);
        }
    })));
    cx.spawn(async move |cx| {
        while let Ok(command) = rx.recv().await {
            cx.update(|cx| crate::run(command, cx));
        }
    })
    .detach();

    let builder = TrayIconBuilder::new().with_menu(Box::new(menu)).with_tooltip("Berang spike");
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
