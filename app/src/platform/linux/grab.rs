//! Linux's app reader. Target capture and cancellation follow `model/ReadApp.tla`.

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use atspi::proxy::accessible::AccessibleProxyBlocking;
use atspi::proxy::bus::{BusProxyBlocking, StatusProxyBlocking};
use atspi::proxy::registry::RegistryProxyBlocking;
use atspi::{ObjectRefOwned, State};
use berang_text::page::start::{self, Rect, Selection};
use berang_text::page::{self, PageSource};
use berang_voice::audio::Gate;
use serde::Deserialize;
use zbus::blocking::{Connection, connection::Builder, fdo::DBusProxy};
use zbus::proxy::CacheProperties;

use super::source::{Extents, Source};

#[derive(Debug, Deserialize)]
pub struct Target {
    pid: u32,
    title: String,
    size: [f64; 2],
}

/// Capture at Read, before dispatching work or opening the player. A later focus change must not redirect it.
pub fn frontmost() -> Result<Target> {
    let output = Command::new("hyprctl")
        .args(["activewindow", "-j"])
        .output()
        .context("Hyprland's active window is unavailable (hyprctl)")?;
    ensure!(output.status.success(), "hyprctl activewindow failed");
    let target: Target =
        serde_json::from_slice(&output.stdout).context("No active Hyprland window")?;
    ensure!(
        target.pid > 0 && target.pid != std::process::id(),
        "No other app is in front"
    );
    Ok(target)
}

pub struct Grabber {
    session: Connection,
    bus: Connection,
}

impl Grabber {
    pub fn connect() -> Result<Self> {
        let session = Builder::session()?
            .method_timeout(Duration::from_millis(150))
            .build()?;
        let status = StatusProxyBlocking::new(&session)?;
        status
            .set_is_enabled(true)
            .context("Couldn't enable the accessibility bus")?;
        // Older at-spi-bus-launcher versions, including Omarchy's, expose only IsEnabled.
        if let Err(error) = status.set_screen_reader_enabled(true) {
            crate::log(&format!("AT-SPI ScreenReaderEnabled unavailable: {error}"));
        }
        let address = BusProxyBlocking::new(&session)?.get_address()?;
        let bus = Builder::address(address.as_str())?
            .method_timeout(Duration::from_millis(150))
            .build()?;
        RegistryProxyBlocking::new(&bus)?.register_event("object:state-changed:focused")?;
        Ok(Self { session, bus })
    }

    fn application(&self, pid: u32) -> Result<ObjectRefOwned> {
        StatusProxyBlocking::new(&self.session)?.set_is_enabled(true)?;
        let desktop = AccessibleProxyBlocking::builder(&self.bus)
            .destination("org.a11y.atspi.Registry")?
            .cache_properties(CacheProperties::No)
            .build()?;
        let dbus = DBusProxy::new(&self.bus)?;
        for app in desktop.get_children()? {
            let Some(name) = app.name() else {
                continue;
            };
            if dbus
                .get_connection_unix_process_id(name.clone().into())
                .ok()
                == Some(pid)
            {
                return Ok(app);
            }
        }
        bail!(
            "App pid={pid} has no AT-SPI tree; it may need restarting after accessibility was enabled"
        )
    }

    pub fn read(&self, target: &Target, gate: &Gate, save: Option<&Path>) -> Result<String> {
        let started = Instant::now();
        let app = self.application(target.pid)?;
        let source = Source::new(&self.bus, gate, save.is_some());
        let root = source.intern(app.clone())?;
        let frames = source.children(root)?;
        let mut exact = Vec::new();
        let mut active = Vec::new();
        for &id in &frames {
            let name: String = source.proxy(id, "Accessible")?.get_property("Name")?;
            if name == target.title {
                exact.push(id);
            }
            if source.states(id)?.contains(State::Active) {
                active.push(id);
            }
        }
        let frame = match (exact.as_slice(), active.as_slice(), frames.as_slice()) {
            ([id], _, _) | ([], [id], _) | ([], [], [id]) => *id,
            _ => bail!("No unambiguous AT-SPI frame for pid={}", target.pid),
        };
        let focused = source.focused(frame);
        let reading = page::read(&source, frame, focused);
        source.check()?;
        ensure!(
            !reading.blocks.is_empty(),
            "The active app has no readable content"
        );
        let screen = source.extent(reading.viewport).unwrap_or(Rect {
            x: 0.0,
            y: 0.0,
            width: target.size[0],
            height: target.size[1],
        });
        let area =
            (reading.viewport_kind == page::ViewportKind::TextArea).then_some(reading.viewport);
        let extents = Extents {
            source: &source,
            blocks: &reading.blocks,
            area,
        };
        let selection = area.and_then(|id| text_selection(&source, id, &reading.blocks));
        let at = start::web_start(reading.blocks.len() as u32, screen, selection, &extents);
        source.check()?;
        crate::log(&format!(
            "AT-SPI pid={} tree {:.1} ms, {} blocks, start={} {:?}, first={:?}",
            target.pid,
            started.elapsed().as_secs_f64() * 1000.0,
            reading.blocks.len(),
            at.block,
            at.point,
            reading.blocks[at.block as usize]
                .text
                .chars()
                .take(100)
                .collect::<String>()
        ));
        if let Some(path) = save {
            let snapshot = page::snapshot(&source, frame, focused);
            source.check()?;
            std::fs::write(path, snapshot)?;
            std::fs::write(path.with_extension("md"), page::markdown(&reading.blocks))?;
        }
        Ok(reading.blocks[at.block as usize..]
            .iter()
            .map(|b| b.text.as_str())
            .collect::<Vec<_>>()
            .join("\n\n"))
    }
}

fn text_selection(source: &Source<'_>, id: u32, blocks: &[page::PageBlock]) -> Option<Selection> {
    let proxy = source.proxy(id, "Text").ok()?;
    let count: i32 = proxy.call("GetNSelections", &()).ok()?;
    let (offset, selected) = if count > 0 {
        let (start, end): (i32, i32) = proxy.call("GetSelection", &(0i32,)).ok()?;
        (start, end > start)
    } else {
        (proxy.get_property::<i32>("CaretOffset").ok()?, false)
    };
    if offset <= 0 && !selected {
        return None;
    }
    let text = source.node(id).value?;
    let utf16 = text
        .chars()
        .take(offset.max(0) as usize)
        .map(char::len_utf16)
        .sum::<usize>() as u32;
    let block = blocks
        .iter()
        .rposition(|b| b.runs.first().is_some_and(|r| r.offset <= utf16))? as u32;
    Some(if selected {
        Selection::Range { block }
    } else {
        Selection::Caret { block }
    })
}
