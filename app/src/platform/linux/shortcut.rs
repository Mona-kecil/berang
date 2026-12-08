//! Omarchy's Read action follows model/ReadShortcut.tla. Hyprland assigns its keys in the compositor.

use anyhow::{Context, Result};
use ashpd::desktop::global_shortcuts::{GlobalShortcuts, NewShortcut};
use futures_lite::{FutureExt, StreamExt};
use gpui::{App, AppContext};
use zbus::Connection;

use crate::{Command, log, run};

use super::RegisteredReadShortcut;
use super::instance::{Instance, Request};
use super::notice::{self, APP_ID};

const READ: &str = "read";
const AREA: &str = "read-screen-area";
pub const DEFAULT_TRIGGER: &str = "LOGO+r";
const EXEC_BIND: &str = "bind = SUPER, R, exec, berang-app --read";

enum Notice {
    Command(Command),
    Registered(bool),
}

pub fn install(cx: &mut App, instance: Instance, trigger: String) {
    let (commands, requests) = async_channel::bounded(16);
    cx.background_spawn(listen(trigger, commands)).detach();
    cx.spawn(async move |cx| {
        while let Ok(notice) = requests.recv().await {
            cx.update(|cx| match notice {
                Notice::Command(command) => run(command, cx),
                Notice::Registered(registered) => {
                    if registered {
                        cx.set_global(RegisteredReadShortcut);
                    } else if cx.has_global::<RegisteredReadShortcut>() {
                        cx.remove_global::<RegisteredReadShortcut>();
                    }
                    crate::main_window::refresh(cx);
                }
            });
        }
    })
    .detach();
    cx.spawn(async move |cx| {
        loop {
            let request = match instance.request().await {
                Ok(request) => request,
                Err(error) => {
                    log(&format!("Command socket unavailable: {error}"));
                    break;
                }
            };
            let command = match request {
                Request::Read => Command::ReadShortcut,
                Request::Open => Command::ShowWindow,
            };
            cx.update(|cx| run(command, cx));
        }
        // Keep the instance lock even if the socket fails.
        std::future::pending::<()>().await;
    })
    .detach();
}

async fn listen(trigger: String, commands: async_channel::Sender<Notice>) {
    if let Err(error) = portal(&trigger, &commands).await {
        let _ = commands.send(Notice::Registered(false)).await;
        log(&format!(
            "Read shortcut unavailable: {error:#}. Add this Hyprland binding. {EXEC_BIND}"
        ));
        let _ = notify_fallback().await;
    }
}

async fn portal(trigger: &str, commands: &async_channel::Sender<Notice>) -> Result<()> {
    // Use a dedicated connection. The portal sends Activated only to the session's owner.
    let connection = Connection::session().await?;
    ashpd::register_host_app_with_connection(connection.clone(), APP_ID.try_into()?)
        .await
        .context("Couldn't register Berang with the desktop portal")?;
    let portal = GlobalShortcuts::with_connection(connection).await?;
    let session = portal.create_session(Default::default()).await?;
    let mut closed = std::pin::pin!(session.receive_closed().await?);
    let mut activated = std::pin::pin!(portal.receive_activated().await?);
    let shortcuts = [
        NewShortcut::new(READ, "Read or stop reading").preferred_trigger(trigger),
        NewShortcut::new(AREA, "Read Screen Area"),
    ];
    let result = portal
        .bind_shortcuts(&session, &shortcuts, None, Default::default())
        .await?;
    let binding = result.response()?;
    let read = binding
        .shortcuts()
        .iter()
        .find(|shortcut| shortcut.id() == READ)
        .context("The portal didn't register Read")?;
    if read.trigger_description().is_empty() {
        log(
            "Read registered with the portal. In Hyprland, bind SUPER + R to org.berang.Berang:read.",
        );
    } else {
        log(&format!("Read shortcut: {}", read.trigger_description()));
    }
    let _ = commands.send(Notice::Registered(true)).await;
    if binding
        .shortcuts()
        .iter()
        .any(|shortcut| shortcut.id() == AREA)
    {
        log("Read Screen Area registered. Set a key in your desktop's shortcut settings.");
    }
    async {
        while let Some(event) = activated.next().await {
            let command = match event.shortcut_id() {
                READ => Command::ReadShortcut,
                AREA => Command::ReadScreenArea,
                _ => continue,
            };
            if commands.send(Notice::Command(command)).await.is_err() {
                return Ok(());
            }
        }
        anyhow::bail!("The desktop portal disconnected")
    }
    .race(async {
        closed.next().await;
        anyhow::bail!("The desktop portal closed the Read shortcut")
    })
    .await
}

async fn notify_fallback() -> Result<()> {
    let body = format!("Add a Hyprland binding for berang-app --read.\n{EXEC_BIND}");
    notice::show("Read shortcut unavailable", &body).await
}

#[cfg(test)]
mod tests {
    use berang_text::keys::{ComboKey, KeyCombo, ShortcutSystem, refusal};

    #[test]
    fn default_trigger_is_free_in_the_linux_shortcut_list() {
        assert_eq!(super::DEFAULT_TRIGGER, "LOGO+r");
        let combo = KeyCombo::new(ComboKey::character("R"), "ma");
        assert_eq!(refusal(ShortcutSystem::Linux, &combo, &[], &[]), None);
    }
}
