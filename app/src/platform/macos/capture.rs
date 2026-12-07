//! Picking a part of the screen, as `ScreenArea.swift` does: macOS's own `screencapture` draws the crosshair and
//! saves the dragged area as a PNG. It needs Screen Recording access, or it saves a picture without other apps'
//! windows.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use anyhow::{Context as _, Result};
use berang_session::{Failure, Permission};
use berang_voice::audio::Gate;
use objc2_core_graphics::{CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};

pub const TURN_ON: &str = "Turn on Screen Recording for Berang in System Settings > Privacy & Security > Screen & System Audio Recording.";

/// The picture of a picked area. The file goes away with it.
pub struct Capture {
    path: PathBuf,
    _folder: tempfile::TempDir,
}

impl Capture {
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Whether Berang may record the screen. The first time it may not, macOS
/// asks, which also lists Berang in System Settings. `asked` remembers that it did, as `askedScreenRecording` does.
pub fn authorize(asked: &mut bool) -> Result<(), Failure> {
    ask_once(CGPreflightScreenCaptureAccess(), asked, || {
        CGRequestScreenCaptureAccess();
    })
}

fn ask_once(allowed: bool, asked: &mut bool, request: impl FnOnce()) -> Result<(), Failure> {
    if allowed {
        return Ok(());
    }
    if !std::mem::replace(asked, true) {
        request();
    }
    Err(Failure {
        message: TURN_ON.to_owned(),
        permission: Some(Permission::ScreenRecording),
        transient: false,
    })
}

/// ScreenArea.tla, PickedBeforeSpeaking. Shows the crosshair until the user drags an area, or presses Escape.
/// Nothing is returned for Escape, and when `gate` stops first, which closes the crosshair.
pub fn pick(gate: &Gate) -> Result<Option<Capture>> {
    if gate.stopped() {
        return Ok(None);
    }
    let folder = tempfile::Builder::new()
        .prefix("berang-area-")
        .tempdir()
        .context("Berang couldn't prepare a place to save the area.")?;
    let path = folder.path().join("area.png");
    let mut picker = Command::new("/usr/sbin/screencapture")
        .arg("-i")
        .arg("-x")
        .arg(&path)
        .spawn()
        .context("Berang couldn't start the screen area picker.")?;
    loop {
        if gate.stopped() {
            // SIGTERM, as the Swift app sends, so screencapture removes its crosshair.
            // SAFETY: `kill` only signals the process this call started and still owns.
            unsafe { libc::kill(picker.id() as libc::pid_t, libc::SIGTERM) };
            let _ = picker.wait();
            return Ok(None);
        }
        if picker.try_wait()?.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(path.exists().then_some(Capture {
        path,
        _folder: folder,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stopped_pick_never_shows_the_crosshair() {
        let gate = Gate::default();
        gate.stop();
        assert!(pick(&gate).unwrap().is_none());
    }

    #[test]
    fn asks_once_and_the_failure_names_the_permission() {
        let (mut asked, mut requests) = (false, 0);
        for _ in 0..3 {
            let failure = ask_once(false, &mut asked, || requests += 1).unwrap_err();
            assert_eq!(failure.permission, Some(Permission::ScreenRecording));
            assert_eq!(failure.message, TURN_ON);
        }
        assert_eq!(requests, 1);
        assert!(asked);
    }

    #[test]
    fn a_granted_screen_asks_nothing() {
        let mut asked = false;
        ask_once(true, &mut asked, || panic!("asked")).unwrap();
        assert!(!asked);
    }
}
