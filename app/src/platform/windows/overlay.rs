//! The highlight's window on its Win32 handle: transparent, clicks pass through, it never takes focus, and it floats
//! above every app. GPUI already opens a pop-up window with no taskbar button, on top of the others, and with
//! nothing drawn behind what the view draws.

use berang_text::page::start::Rect;
use gpui::{App, Rgba, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Dwm::DwmGetColorizationColor;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetWindowLongPtrW, GetWindowRect, HWND_TOPMOST, IsWindow, LWA_ALPHA,
    SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW,
    SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
};

use super::pixels::{Pixels, window_pixels};

fn hwnd(window: &Window) -> Option<HWND> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return None;
    };
    Some(handle.hwnd.get() as HWND)
}

/// A layered window that is transparent to the mouse lets clicks reach what is under it, and one that doesn't
/// activate never takes focus from it.
pub fn prepare(window: &Window) {
    let Some(hwnd) = hwnd(window) else {
        return;
    };
    let added =
        WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
    // SAFETY: GPUI owns this HWND for the duration of the callback.
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | added as isize);
        // A layered window draws nothing until it has its opacity, and the view draws its own transparency.
        SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
    }
}

fn is_at(hwnd: HWND, target: Pixels) -> bool {
    let mut rect = RECT::default();
    // SAFETY: `rect` is a valid out parameter.
    let found = unsafe { GetWindowRect(hwnd, &mut rect) } != 0;
    found
        && (
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
        ) == (target.x, target.y, target.width, target.height)
}

/// Covers `viewport`, in physical pixels of the virtual screen, and shows the window without activating Berang.
/// Moving to a display of another scale makes GPUI resize the window to what Windows suggests, so a window that
/// isn't where it was put is put again.
pub fn place(window: &Window, viewport: Rect, cx: &App) {
    let Some(hwnd) = hwnd(window) else {
        return;
    };
    let target = window_pixels(viewport);
    // The HWND and its resize callback both belong to GPUI's foreground thread, which runs this after the window
    // update that asked for it, because Windows calls GPUI's resize handler from inside `SetWindowPos`.
    cx.foreground_executor()
        .spawn(async move {
            // SAFETY: the window is checked before each use.
            unsafe {
                for _ in 0..2 {
                    if IsWindow(hwnd) == 0 {
                        return;
                    }
                    SetWindowPos(
                        hwnd,
                        HWND_TOPMOST,
                        target.x,
                        target.y,
                        target.width,
                        target.height,
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                    if is_at(hwnd, target) {
                        return;
                    }
                }
            }
        })
        .detach();
}

pub fn hide(window: &Window, cx: &App) {
    let Some(hwnd) = hwnd(window) else {
        return;
    };
    cx.foreground_executor()
        .spawn(async move {
            // SAFETY: the window is checked before it is used.
            unsafe {
                if IsWindow(hwnd) != 0 {
                    SetWindowPos(
                        hwnd,
                        std::ptr::null_mut(),
                        0,
                        0,
                        0,
                        0,
                        SWP_HIDEWINDOW | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER,
                    );
                }
            }
        })
        .detach();
}

/// Marks are in physical pixels, and the window draws in points of its own scale.
pub fn unit(window: &Window) -> f64 {
    f64::from(window.scale_factor())
}

/// The accent color from Settings, which Windows also uses for its window borders.
pub fn accent() -> Option<Rgba> {
    let (mut argb, mut opaque) = (0u32, 0i32);
    // SAFETY: both are valid out parameters.
    let result = unsafe { DwmGetColorizationColor(&mut argb, &mut opaque) };
    let channel = |shift: u32| ((argb >> shift) & 0xff) as f32 / 255.0;
    (result >= 0).then(|| Rgba {
        r: channel(16),
        g: channel(8),
        b: channel(0),
        a: 1.0,
    })
}
