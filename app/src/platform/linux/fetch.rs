use std::collections::HashMap;

use anyhow::{Result, ensure};
use atspi::{ObjectRefOwned, Role as AtspiRole, StateSet};
use berang_text::page::{Purpose, Role};
use futures_lite::future::{try_zip, zip};
use zbus::{Connection, Proxy, proxy::CacheProperties};

use super::roles;

pub type Attributes = HashMap<String, String>;

pub struct Fetched {
    pub role: Role,
    pub purpose: Purpose,
    pub value: Option<String>,
    pub states: StateSet,
    pub attributes: Attributes,
    pub children: Vec<ObjectRefOwned>,
}

/// Siblings share one batch of D-Bus round trips, instead of waiting for each property in turn.
pub async fn node(bus: &Connection, object: ObjectRefOwned) -> Result<Fetched> {
    let accessible: Proxy<'_> = zbus::proxy::Builder::new(bus)
        .destination(object.name().expect("non-null object").clone())?
        .path(object.path().clone())?
        .interface("org.a11y.atspi.Accessible")?
        .cache_properties(CacheProperties::No)
        .build()
        .await?;
    let raw: AtspiRole = accessible.call("GetRole", &()).await?;
    let states: StateSet = if matches!(
        raw,
        AtspiRole::Text
            | AtspiRole::Entry
            | AtspiRole::Frame
            | AtspiRole::Window
            | AtspiRole::InternalFrame
    ) {
        accessible.call("GetState", &()).await?
    } else {
        StateSet::empty()
    };
    let role = roles::role(raw, states);
    let attributes = async {
        if matches!(role, Role::Group | Role::Document)
            || role == Role::Other && raw != AtspiRole::Link
        {
            accessible.call("GetAttributes", &()).await
        } else {
            Ok(Attributes::default())
        }
    };
    let children = async {
        if matches!(
            role,
            Role::Control | Role::Image | Role::TextArea | Role::Text
        ) {
            Ok(Vec::new())
        } else {
            accessible.call("GetChildren", &()).await
        }
    };
    let value = async {
        if role == Role::TextArea {
            let text = Proxy::new(
                bus,
                accessible.destination().to_owned(),
                accessible.path().to_owned(),
                "org.a11y.atspi.Text",
            )
            .await?;
            let count: i32 = text.get_property("CharacterCount").await?;
            if !(0..=2_000_000).contains(&count) {
                return Err(zbus::Error::Failure("AT-SPI text is too large".into()));
            }
            text.call("GetText", &(0i32, count)).await.map(Some)
        } else if matches!(role, Role::Text | Role::Heading) {
            accessible.get_property("Name").await.map(Some)
        } else {
            Ok(None)
        }
    };
    let (attributes_children, value) = zip(try_zip(attributes, children), value).await;
    let (attributes, children) = attributes_children?;
    ensure!(
        children.len() <= 20_000,
        "AT-SPI node has too many children"
    );
    let attr = |name: &str| attributes.get(name).map(String::as_str).unwrap_or_default();
    Ok(Fetched {
        role,
        purpose: roles::purpose(raw, attr("xml-roles"), attr("tag")),
        value: value?,
        states,
        attributes,
        children,
    })
}
