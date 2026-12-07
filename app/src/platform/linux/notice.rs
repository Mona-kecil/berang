//! Desktop notifications, for what the user must do and the player can't say.

use anyhow::Result;
use zbus::{Connection, Proxy, zvariant::Value};

pub const APP_ID: &str = "org.berang.Berang";

pub async fn show(summary: &str, body: &str) -> Result<()> {
    let connection = Connection::session().await?;
    let name = "org.freedesktop.Notifications";
    let notifications =
        Proxy::new(&connection, name, "/org/freedesktop/Notifications", name).await?;
    let _: u32 = notifications
        .call(
            "Notify",
            &(
                "Berang",
                0u32,
                APP_ID,
                summary,
                body,
                Vec::<&str>::new(),
                std::collections::HashMap::<&str, Value<'_>>::new(),
                -1i32,
            ),
        )
        .await?;
    Ok(())
}
