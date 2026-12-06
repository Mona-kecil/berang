//! What GPUI does not cover: keeping the player from ever taking the keyboard, on the raw window handle.

use gpui::Window;

/// Makes a click on the window never activate it. Wayland needs nothing here: the player is a layer-shell
/// surface that asks for no keyboard.
pub fn no_activate(window: &Window) -> bool {
    imp::no_activate(window)
}

#[cfg(target_os = "macos")]
mod imp {
    use gpui::Window;
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    /// GPUI makes every window answer `canBecomeKeyWindow` with YES, so a click on the non-activating panel
    /// would make it the key window and keystrokes would stop reaching the app in front.
    /// `becomesKeyOnlyIfNeeded` stops that for a click on a view that needs no text input.
    pub fn no_activate(window: &Window) -> bool {
        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return false;
        };
        let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
            return false;
        };
        let view: *mut AnyObject = handle.ns_view.as_ptr().cast();
        // SAFETY: `ns_view` is the live content view of a window GPUI owns, and this runs on the main thread
        // inside a GPUI window callback. GPUI's PopUp windows are NSPanels.
        unsafe {
            let ns_window: *mut AnyObject = msg_send![view, window];
            if ns_window.is_null() {
                return false;
            }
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
        GWL_EXSTYLE, GetWindowLongPtrW, SetWindowLongPtrW, WS_EX_NOACTIVATE,
    };

    /// GPUI's PopUp style is `WS_EX_TOOLWINDOW | WS_EX_TOPMOST`, which a click still activates.
    pub fn no_activate(window: &Window) -> bool {
        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return false;
        };
        let RawWindowHandle::Win32(handle) = handle.as_raw() else {
            return false;
        };
        let hwnd = handle.hwnd.get() as HWND;
        let bit = WS_EX_NOACTIVATE as isize;
        // SAFETY: `hwnd` is the live window GPUI created, and this runs on its thread.
        unsafe {
            let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | bit);
            GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & bit == bit
        }
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use gpui::Window;

    pub fn no_activate(_window: &Window) -> bool {
        true
    }
}
