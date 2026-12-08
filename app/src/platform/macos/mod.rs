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

/// The ONNX Runtime library that `build-app.sh` puts in the bundle's Frameworks folder, for Kitten and Pocket. Not
/// when `ORT_DYLIB_PATH` names one, so a test run can still use its own.
pub(crate) fn bundled_onnx_runtime() -> Option<std::path::PathBuf> {
    let frameworks = objc2_foundation::NSBundle::mainBundle().privateFrameworksPath()?;
    onnx_runtime_in(
        std::path::Path::new(&frameworks.to_string()),
        std::env::var_os("ORT_DYLIB_PATH").as_deref(),
    )
}

fn onnx_runtime_in(
    frameworks: &std::path::Path,
    override_path: Option<&std::ffi::OsStr>,
) -> Option<std::path::PathBuf> {
    override_path
        .is_none_or(|path| path.is_empty())
        .then(|| frameworks.join("libonnxruntime.dylib"))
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

/// Holds `slot` while the session is working and empties it the moment the session stops, so every way a read can
/// end releases the token.
pub(crate) fn hold<T>(slot: &mut Option<T>, working: bool, begin: impl FnOnce() -> Option<T>) {
    if !working {
        *slot = None;
    } else if slot.is_none() {
        *slot = begin();
    }
}

/// Keeps macOS from throttling Berang under App Nap while the session is working, so capture and synthesis stay on
/// performance cores even before the floating player window opens. Dropping the token ends the activity.
pub(crate) struct ReadingActivity(Retained<objc2::runtime::AnyObject>);

impl ReadingActivity {
    pub(crate) fn begin() -> Option<Self> {
        // NSActivityUserInitiatedAllowingIdleSystemSleep | NSActivityLatencyCritical from Foundation/NSProcessInfo.h.
        const OPTIONS: u64 = (0x00FF_FFFF & !(1 << 20)) | 0xFF_0000_0000;
        let reason = objc2_foundation::NSString::from_str("Reading text aloud");
        let class = objc2::class!(NSProcessInfo);
        // SAFETY: `NSProcessInfo` is a Foundation class; `beginActivityWithOptions:reason:` returns an activity
        // token that `Drop` passes to `endActivity:`.
        unsafe {
            let info: *mut objc2::runtime::AnyObject = objc2::msg_send![class, processInfo];
            if info.is_null() {
                return None;
            }
            let token: Option<Retained<objc2::runtime::AnyObject>> =
                objc2::msg_send![info, beginActivityWithOptions: OPTIONS, reason: &*reason];
            token.map(Self)
        }
    }
}

impl Drop for ReadingActivity {
    fn drop(&mut self) {
        let class = objc2::class!(NSProcessInfo);
        // SAFETY: `self.0` is the live token returned by `beginActivityWithOptions:reason:`.
        unsafe {
            let info: *mut objc2::runtime::AnyObject = objc2::msg_send![class, processInfo];
            if !info.is_null() {
                let _: () = objc2::msg_send![info, endActivity: &*self.0];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{hold, onnx_runtime_in};
    use std::ffi::OsStr;
    use std::path::Path;

    #[test]
    fn the_bundled_runtime_yields_to_an_explicit_one() {
        let frameworks = Path::new("/Applications/Berang.app/Contents/Frameworks");
        assert_eq!(
            onnx_runtime_in(frameworks, None),
            Some(frameworks.join("libonnxruntime.dylib"))
        );
        assert_eq!(
            onnx_runtime_in(frameworks, Some(OsStr::new(""))),
            onnx_runtime_in(frameworks, None)
        );
        assert_eq!(
            onnx_runtime_in(frameworks, Some(OsStr::new("/tmp/ort.dylib"))),
            None
        );
    }

    #[test]
    fn the_token_is_held_only_while_the_session_works() {
        let mut slot = None;
        let mut began = 0;
        let mut begin = || {
            began += 1;
            Some(began)
        };
        hold(&mut slot, false, &mut begin);
        assert_eq!(slot, None);
        hold(&mut slot, true, &mut begin);
        hold(&mut slot, true, &mut begin);
        assert_eq!(slot, Some(1));
        hold(&mut slot, false, &mut begin);
        assert_eq!(slot, None);
        hold(&mut slot, true, &mut begin);
        assert_eq!(slot, Some(2));
    }
}
