//! The few lines of native code GPUI does not cover: click-through and no-activation on the
//! raw window handle.

use gpui::Window;

/// Lets mouse clicks fall through the window to whatever is below it.
///
/// Mac: `ignoresMouseEvents` on the NSWindow. Windows: `WS_EX_LAYERED | WS_EX_TRANSPARENT`.
/// Wayland: an empty input region, which GPUI exposes as `Window::set_input_region`.
pub fn click_through(window: &Window) -> bool {
    imp::click_through(window)
}

/// Makes a click on the window never activate it. The mac `PopUp` panel is already
/// non-activating; Windows' `PopUp` style (`WS_EX_TOOLWINDOW | WS_EX_TOPMOST`) is not.
pub fn no_activate(window: &Window) -> bool {
    imp::no_activate(window)
}

#[cfg(target_os = "macos")]
mod imp {
    use gpui::Window;
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    fn ns_window(window: &Window) -> Option<*mut AnyObject> {
        let handle = HasWindowHandle::window_handle(window).ok()?;
        let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
            return None;
        };
        let view: *mut AnyObject = handle.ns_view.as_ptr().cast();
        // SAFETY: `ns_view` is the live content view of a window GPUI owns, and this runs on the
        // main thread inside a GPUI window callback.
        let ns_window: *mut AnyObject = unsafe { msg_send![view, window] };
        (!ns_window.is_null()).then_some(ns_window)
    }

    pub fn click_through(window: &Window) -> bool {
        let Some(ns_window) = ns_window(window) else {
            return false;
        };
        // SAFETY: `ns_window` came from `ns_window` above and is a valid NSWindow.
        unsafe {
            let _: () = msg_send![ns_window, setIgnoresMouseEvents: true];
            msg_send![ns_window, ignoresMouseEvents]
        }
    }

    /// GPUI makes every window answer `canBecomeKeyWindow` with YES, so a click on the
    /// non-activating panel makes it the key window and keystrokes stop reaching the app in
    /// front. `becomesKeyOnlyIfNeeded` keeps the panel from becoming key on a click on a view
    /// that does not need text input.
    pub fn no_activate(window: &Window) -> bool {
        let Some(ns_window) = ns_window(window) else {
            return false;
        };
        // SAFETY: `ns_window` is a valid NSWindow; GPUI's PopUp windows are NSPanels.
        unsafe {
            let _: () = msg_send![ns_window, setBecomesKeyOnlyIfNeeded: true];
            msg_send![ns_window, becomesKeyOnlyIfNeeded]
        }
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use gpui::Window;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongPtrW, LWA_ALPHA, SetLayeredWindowAttributes, SetWindowLongPtrW,
        WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TRANSPARENT,
    };

    fn hwnd(window: &Window) -> Option<HWND> {
        let handle = HasWindowHandle::window_handle(window).ok()?;
        let RawWindowHandle::Win32(handle) = handle.as_raw() else {
            return None;
        };
        Some(handle.hwnd.get() as HWND)
    }

    fn add_ex_style(hwnd: HWND, bits: u32) -> bool {
        // SAFETY: `hwnd` is the live window GPUI created, and this runs on its thread.
        unsafe {
            let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | bits as isize);
            GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & bits as isize == bits as isize
        }
    }

    pub fn click_through(window: &Window) -> bool {
        let Some(hwnd) = hwnd(window) else {
            return false;
        };
        let set = add_ex_style(hwnd, WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE);
        // A layered window draws nothing until its attributes are set.
        // SAFETY: as above.
        unsafe { SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA) };
        set
    }

    pub fn no_activate(window: &Window) -> bool {
        hwnd(window).is_some_and(|hwnd| add_ex_style(hwnd, WS_EX_NOACTIVATE))
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use gpui::Window;

    pub fn click_through(window: &Window) -> bool {
        window.set_input_region(Some(&[]));
        true
    }

    /// The layer-shell player asks for `KeyboardInteractivity::None` instead.
    pub fn no_activate(_window: &Window) -> bool {
        true
    }
}
