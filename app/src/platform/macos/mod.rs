//! What the Mac app does with AppKit and the Accessibility API: reading other apps (`grab`, `geometry`), the
//! highlight's window (`overlay`), and helpers the player shares. Files and pictures of text come from PDFKit,
//! Vision, and ScreenCaptureKit (`pdfkit`, `ocr`, `screen`, `document`). Global shortcuts are Carbon hot keys
//! (`hotkey`, `shortcuts`). Updates come through Sparkle (`updater`), and Open at login through `login`. The Swift
//! app's saved settings are read once by `swift_settings`.

pub mod capture;
mod document;
pub mod element;
pub mod frontmost;
pub mod geometry;
pub mod grab;
pub mod guide;
pub mod hotkey;
pub mod login;
pub mod ocr;
pub mod overlay;
pub mod pdfkit;
pub mod screen;
pub mod shortcuts;
pub mod swift_settings;
pub mod updater;

use gpui::{Bounds, Pixels, Window, point, px, size};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{NSScreen, NSView, NSWindow};
use objc2_foundation::NSRect;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

/// The height of the primary display, which AppKit measures its y axis from.
pub(crate) fn desktop_top() -> f64 {
    MainThreadMarker::new()
        .and_then(|main| NSScreen::screens(main).firstObject())
        .map_or(0.0, |screen| screen.frame().size.height)
}

/// The system's decimal separator, such as `,` for a Dutch or Indonesian Mac.
pub(crate) fn decimal_separator() -> String {
    objc2_foundation::NSLocale::currentLocale()
        .decimalSeparator()
        .to_string()
}

/// An AppKit rectangle in top-left desktop coordinates, y down.
pub(crate) fn bounds(rect: NSRect, top: f64) -> Bounds<Pixels> {
    Bounds::new(
        point(
            px(rect.origin.x as f32),
            px((top - rect.origin.y - rect.size.height) as f32),
        ),
        size(px(rect.size.width as f32), px(rect.size.height as f32)),
    )
}

pub(crate) fn ns_window(window: &Window) -> Option<Retained<NSWindow>> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return None;
    };
    // The window callback holds the GPUI content view alive on the AppKit thread.
    let view = unsafe { &*handle.ns_view.cast::<NSView>().as_ptr() };
    view.window()
}
