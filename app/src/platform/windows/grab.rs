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

use super::source::Source;
use super::uia::Automation;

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

impl Grabber {
    pub fn connect() -> Result<Self> {
        Ok(Self(
            Automation::connect().context("Couldn't connect to UI Automation")?,
        ))
    }

    pub fn read(&self, target: &Target, gate: &Gate, save: Option<&Path>) -> Result<String> {
        let started = Instant::now();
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
        if let Some(path) = save {
            let snapshot = page::snapshot(&source, 0, source.focused);
            std::fs::write(path, snapshot).context("Couldn't write the saved page")?;
            if !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
            {
                std::fs::write(path.with_extension("md"), page::markdown(&reading.blocks))?;
            }
            return Ok(String::new());
        }
        ensure!(
            !reading.blocks.is_empty(),
            "The active app has no readable content"
        );
        ensure!(
            !chromium || browser_ready(&reading),
            "Chromium exposed no readable document after two requests"
        );
        let at = source.start(&reading);
        ensure!(!gate.stopped(), "Read was cancelled");
        crate::log(&format!(
            "UI Automation pid={} tree {:.1} ms, {} blocks, start={} {:?}",
            target.pid,
            started.elapsed().as_secs_f64() * 1e3,
            reading.blocks.len(),
            at.block,
            at.point,
        ));
        Ok(reading.blocks[at.block as usize..]
            .iter()
            .map(|block| block.text.as_str())
            .collect::<Vec<_>>()
            .join("\n\n"))
    }
}
