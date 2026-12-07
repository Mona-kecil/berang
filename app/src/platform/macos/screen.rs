//! The text on screen inside a window, read by recognizing it, for apps that draw their text without putting it in
//! the accessibility tree. Mirrors `readScreen` in `OCR.swift`: ScreenCaptureKit takes a picture of the part of the
//! display that the window fills, without Berang's own windows, and Vision reads it. It needs Screen Recording
//! access, and the picture is not kept.

use std::sync::mpsc;
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use berang_session::{Failure, Permission};
use berang_text::page::start::Rect;
use berang_text::pdf::PdfParagraph;
use block2::RcBlock;
use objc2::AnyThread as _;
use objc2::rc::Retained;
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGImage, CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess};
use objc2_foundation::{NSArray, NSError};
use objc2_screen_capture_kit::{
    SCContentFilter, SCDisplay, SCScreenshotManager, SCShareableContent, SCStreamConfiguration,
};

use super::ocr;

pub const TURN_ON: &str = "Turn on Screen Recording for Berang in System Settings > Privacy & Security > Screen & System Audio Recording.";

/// How long the system may take to answer before Berang gives up on a picture.
const ANSWER_WITHIN: Duration = Duration::from_secs(10);

pub fn allowed() -> bool {
    CGPreflightScreenCaptureAccess()
}

/// Asks macOS for Screen Recording, which lists Berang in System Settings. The caller asks only once.
pub fn request() {
    CGRequestScreenCaptureAccess();
}

/// What a read of an app that draws its text says when Screen Recording is off.
pub fn drawn_text_failure(app: &str) -> Failure {
    Failure {
        message: format!(
            "{app} draws its text as images. To read it, Berang recognizes the text on screen. {TURN_ON}"
        ),
        permission: Some(Permission::ScreenRecording),
        transient: false,
    }
}

/// The paragraphs of the text inside `frame`, in accessibility coordinates: the screen's, with the origin at the top
/// left of the main display. Leaves out Berang's own windows, such as the player.
pub fn read(frame: Rect) -> Result<Vec<PdfParagraph>> {
    let content = shareable_content()?;
    // SAFETY: The content is live, and its displays and apps are read on this thread.
    let (displays, apps) = unsafe { (content.displays(), content.applications()) };
    let areas: Vec<(Retained<SCDisplay>, Rect)> = displays
        .iter()
        .filter_map(|display| {
            // SAFETY: A display answers for its frame.
            let shown = overlap(frame, rect(unsafe { display.frame() }))?;
            Some((display, shown))
        })
        .collect();
    let Some((display, shown)) = areas
        .into_iter()
        .max_by(|a, b| area(a.1).total_cmp(&area(b.1)))
    else {
        return Ok(Vec::new());
    };
    let own = std::process::id() as libc::pid_t;
    let others: Vec<_> = apps
        .iter()
        // SAFETY: An app answers for its process.
        .filter(|app| unsafe { app.processID() } == own)
        .collect();
    let others = NSArray::from_retained_slice(&others);
    // SAFETY: The display, the apps, and the no windows are live.
    let filter = unsafe {
        SCContentFilter::initWithDisplay_excludingApplications_exceptingWindows(
            SCContentFilter::alloc(),
            &display,
            &others,
            &NSArray::new(),
        )
    };
    // SAFETY: A filter answers for its scale.
    let scale = f64::from(unsafe { filter.pointPixelScale() });
    // SAFETY: A display answers for its frame.
    let origin = rect(unsafe { display.frame() });
    let config = unsafe { SCStreamConfiguration::new() };
    // SAFETY: The configuration is live and takes these settings.
    unsafe {
        config.setSourceRect(CGRect::new(
            CGPoint::new(shown.x - origin.x, shown.y - origin.y),
            CGSize::new(shown.width, shown.height),
        ));
        config.setWidth((shown.width * scale) as usize);
        config.setHeight((shown.height * scale) as usize);
        config.setShowsCursor(false);
    }
    let image = screenshot(&filter, &config)?;
    Ok(ocr::paragraphs(&image))
}

/// What a completion handler hands over to the thread that waits for it.
struct Handoff<T>(T);

// SAFETY: The value moves from the handler's queue to the waiting thread, and only that thread uses it.
unsafe impl<T> Send for Handoff<T> {}

fn shareable_content() -> Result<Retained<SCShareableContent>> {
    let (send, receive) = mpsc::channel();
    let handler = RcBlock::new(
        move |content: *mut SCShareableContent, error: *mut NSError| {
            // SAFETY: The system passes a live content or a live error, and the handler retains what it keeps.
            let answer = unsafe { Retained::retain(content) }
                .ok_or_else(|| unsafe { Retained::retain(error) }.map(|error| error.to_string()));
            let _ = send.send(Handoff(answer));
        },
    );
    // SAFETY: The handler lives until the system has called it.
    unsafe {
        SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(
            false, true, &handler,
        );
    }
    match receive
        .recv_timeout(ANSWER_WITHIN)
        .context("The screen didn't answer.")?
        .0
    {
        Ok(content) => Ok(content),
        Err(error) => bail!(error.unwrap_or_else(|| "The screen has no content.".to_owned())),
    }
}

fn screenshot(
    filter: &SCContentFilter,
    config: &SCStreamConfiguration,
) -> Result<CFRetained<CGImage>> {
    let (send, receive) = mpsc::channel();
    let handler = RcBlock::new(move |image: *mut CGImage, error: *mut NSError| {
        // SAFETY: The system passes a live image or a live error, and the handler retains what it keeps.
        let answer = std::ptr::NonNull::new(image)
            .map(|image| unsafe { CFRetained::retain(image) })
            .ok_or_else(|| unsafe { Retained::retain(error) }.map(|error| error.to_string()));
        let _ = send.send(Handoff(answer));
    });
    // SAFETY: The filter and configuration are live, and so is the handler until the system has called it.
    unsafe {
        SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(
            filter,
            config,
            Some(&handler),
        );
    }
    match receive
        .recv_timeout(ANSWER_WITHIN)
        .context("The screen didn't answer.")?
        .0
    {
        Ok(image) => Ok(image),
        Err(error) => bail!(error.unwrap_or_else(|| "The screen gave no picture.".to_owned())),
    }
}

fn rect(frame: CGRect) -> Rect {
    Rect {
        x: frame.origin.x,
        y: frame.origin.y,
        width: frame.size.width,
        height: frame.size.height,
    }
}

/// Where `a` and `b` meet, or none when they don't.
fn overlap(a: Rect, b: Rect) -> Option<Rect> {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    let right = (a.x + a.width).min(b.x + b.width);
    let bottom = (a.y + a.height).min(b.y + b.height);
    (right > x && bottom > y).then_some(Rect {
        x,
        y,
        width: right - x,
        height: bottom - y,
    })
}

fn area(rect: Rect) -> f64 {
    rect.width * rect.height
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn a_window_across_two_displays_is_read_where_most_of_it_is() {
        let window = at(1400.0, 100.0, 400.0, 300.0);
        let left = overlap(window, at(0.0, 0.0, 1512.0, 982.0)).unwrap();
        let right = overlap(window, at(1512.0, 0.0, 1920.0, 1080.0)).unwrap();
        assert!(area(right) > area(left));
        assert_eq!(left, at(1400.0, 100.0, 112.0, 300.0));
    }

    #[test]
    fn a_window_off_every_display_meets_none() {
        assert_eq!(
            overlap(at(0.0, 2000.0, 10.0, 10.0), at(0.0, 0.0, 1512.0, 982.0)),
            None
        );
    }

    #[test]
    fn the_failure_names_the_app_and_the_permission() {
        let failure = drawn_text_failure("Reader");
        assert_eq!(failure.permission, Some(Permission::ScreenRecording));
        assert!(
            failure
                .message
                .starts_with("Reader draws its text as images.")
        );
        assert!(failure.message.ends_with(TURN_ON));
    }
}
