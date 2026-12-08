//! Windows target capture and cancellation follow `model/ReadApp.tla`.

use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use berang_text::page::{self, ViewportKind};
use berang_voice::audio::Gate;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetWindowThreadProcessId,
};

use super::geometry::PageGeometry;
use super::source::Source;
use super::uia::{Automation, Element, Piece};
use crate::platform::ax::layout::{Layout, Run};

#[derive(Clone, Copy, Debug)]
pub struct Target {
    hwnd: isize,
    pid: u32,
}

fn window_pid(hwnd: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid
}

/// Called by the tray click handler before TrackPopupMenu takes foreground focus.
pub fn frontmost() -> Option<Target> {
    let hwnd = unsafe { GetForegroundWindow() };
    let pid = window_pid(hwnd);
    (pid != 0 && pid != std::process::id()).then_some(Target {
        hwnd: hwnd.0 as isize,
        pid,
    })
}

pub struct Grabber(Automation);

/// What a read found: the blocks of the page, where reading starts, and where the blocks are drawn.
pub struct Grabbed {
    pub blocks: Vec<String>,
    pub start: u32,
    pub geometry: Option<PageGeometry>,
}

struct Loaded {
    source: Source<Element>,
    reading: page::Reading,
    chromium: bool,
}

impl Grabber {
    pub fn connect() -> Result<Self> {
        Ok(Self(
            Automation::connect().context("Couldn't connect to UI Automation")?,
        ))
    }

    fn load(&self, target: &Target, gate: &Gate) -> Result<Loaded> {
        let hwnd = HWND(target.hwnd as _);
        ensure!(
            window_pid(hwnd) == target.pid,
            "The captured window is gone"
        );
        let mut class = [0; 64];
        let len = unsafe { GetClassNameW(hwnd, &mut class) }.max(0) as usize;
        let chromium = String::from_utf16_lossy(&class[..len]) == "Chrome_WidgetWin_1";
        let load = || -> Result<_> {
            ensure!(!gate.stopped(), "Read was cancelled");
            ensure!(
                window_pid(hwnd) == target.pid,
                "The captured window is gone"
            );
            let root = self
                .0
                .window(hwnd)
                .context("Couldn't cache the window's UI Automation tree")?;
            let source = Source::new(root, gate)?;
            let reading = page::read(&source, 0, source.focused);
            Ok((source, reading))
        };
        let (mut source, mut reading) = load()?;
        let browser_ready = |reading: &page::Reading| {
            reading.viewport_kind != ViewportKind::Window && !reading.blocks.is_empty()
        };
        if chromium && !browser_ready(&reading) {
            crate::log("UI Automation found no Chromium document on the first request. Retrying.");
            // Chromium can enable accessibility while serving the first property request.
            std::thread::sleep(Duration::from_millis(40));
            (source, reading) = load()?;
        }
        Ok(Loaded {
            source,
            reading,
            chromium,
        })
    }

    /// Writes the page as the reader saw it, for a test page.
    pub fn save(&self, target: &Target, gate: &Gate, path: &Path) -> Result<()> {
        let Loaded {
            source, reading, ..
        } = self.load(target, gate)?;
        let snapshot = page::snapshot(&source, 0, source.focused);
        std::fs::write(path, snapshot).context("Couldn't write the saved page")?;
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
        {
            std::fs::write(path.with_extension("md"), page::markdown(&reading.blocks))?;
        }
        Ok(())
    }

    pub fn read(&self, target: &Target, gate: &Gate) -> Result<Grabbed> {
        let started = Instant::now();
        let loaded = self.load(target, gate)?;
        let Loaded {
            source,
            reading,
            chromium,
        } = &loaded;
        ensure!(
            !reading.blocks.is_empty(),
            "The active app has no readable content"
        );
        ensure!(
            !chromium
                || (reading.viewport_kind != ViewportKind::Window && !reading.blocks.is_empty()),
            "Chromium exposed no readable document after two requests"
        );
        let at = source.start(reading);
        ensure!(!gate.stopped(), "Read was cancelled");
        crate::log(&format!(
            "UI Automation pid={} tree {:.1} ms, {} blocks, start={} {:?}",
            target.pid,
            started.elapsed().as_secs_f64() * 1e3,
            reading.blocks.len(),
            at.block,
            at.point,
        ));
        Ok(Grabbed {
            blocks: reading
                .blocks
                .iter()
                .map(|block| block.text.clone())
                .collect(),
            start: at.block,
            geometry: geometry(target, source, reading),
        })
    }
}

/// Where each block's runs are drawn, asked of the app when the highlight needs it.
fn geometry(
    target: &Target,
    source: &Source<Element>,
    reading: &page::Reading,
) -> Option<PageGeometry> {
    let viewport = source.element(reading.viewport)?;
    let window = source.element(0)?;
    // A document has a text range for each of its children. An editor has one for all of its text. A window with
    // neither can say only where its elements are.
    let pattern = match reading.viewport_kind {
        ViewportKind::Window => None,
        _ => viewport.text_pattern(),
    };
    let whole = reading.viewport_kind == ViewportKind::TextArea;
    let layout = Layout::new(
        reading
            .blocks
            .iter()
            .map(|block| {
                block
                    .runs
                    .iter()
                    .map(|run| Run {
                        element: Piece::new(source.element(run.node), pattern.as_ref(), whole),
                        start: run.start,
                        end: run.end,
                        offset: run.offset,
                    })
                    .collect()
            })
            .collect(),
    );
    Some(PageGeometry::new(
        target.hwnd,
        layout,
        viewport.clone(),
        window.clone(),
    ))
}
