use gpui::{App, Bounds, Pixels, Point, Window, point, px, size};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, HMONITOR, MONITORINFO};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetWindowRect, IsWindow, SPI_GETCLIENTAREAANIMATION, SWP_NOACTIVATE,
    SWP_NOZORDER, SetWindowPos, SystemParametersInfoW,
};

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};

use super::Screen;

pub(super) fn screens(cx: &App) -> Vec<Screen> {
    let primary = cx.primary_display().map(|display| display.id());
    let mut screens: Vec<_> = cx
        .displays()
        .iter()
        .filter_map(|display| {
            let id = display.id();
            let monitor = u64::from(id) as HMONITOR;
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let (mut dpi, mut dpi_y) = (96, 96);
            // The display ID is the HMONITOR GPUI enumerated. A removed monitor simply fails this query.
            unsafe {
                if GetMonitorInfoW(monitor, &mut info) == 0 {
                    return None;
                }
                let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
            }
            Some(Screen {
                id,
                key: display.uuid().ok()?.to_string(),
                frame: bounds(info.rcMonitor),
                room: bounds(info.rcWork),
                scale: dpi as f32 / 96.0,
            })
        })
        .collect();
    screens.sort_by_key(|screen| Some(screen.id) != primary);
    screens
}

fn bounds(rect: RECT) -> Bounds<Pixels> {
    Bounds::new(
        point(px(rect.left as f32), px(rect.top as f32)),
        size(
            px((rect.right - rect.left) as f32),
            px((rect.bottom - rect.top) as f32),
        ),
    )
}

fn hwnd(window: &Window) -> Option<HWND> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return None;
    };
    Some(handle.hwnd.get() as HWND)
}

pub(super) fn prepare(_window: &Window) {}

pub(super) fn frame(window: &Window) -> Option<Bounds<Pixels>> {
    let hwnd = hwnd(window)?;
    let mut rect = RECT::default();
    // GPUI owns this HWND for the duration of the callback.
    (unsafe { GetWindowRect(hwnd, &mut rect) } != 0).then(|| bounds(rect))
}

pub(super) fn set_frame(window: &Window, frame: Bounds<Pixels>, cx: &App) {
    let Some(hwnd) = hwnd(window) else { return };
    let integer = |value: Pixels| value.as_f32().round() as i32;
    // The HWND and its resize callback both belong to GPUI's foreground thread.
    cx.foreground_executor()
        .spawn(async move {
            // Position in physical desktop coordinates, including on mixed-DPI displays.
            unsafe {
                if IsWindow(hwnd) != 0 {
                    SetWindowPos(
                        hwnd,
                        std::ptr::null_mut(),
                        integer(frame.left()),
                        integer(frame.top()),
                        integer(frame.size.width),
                        integer(frame.size.height),
                        SWP_NOACTIVATE | SWP_NOZORDER,
                    );
                }
            }
        })
        .detach();
}

pub(super) fn pointer() -> Option<Point<Pixels>> {
    let mut position = POINT::default();
    (unsafe { GetCursorPos(&mut position) } != 0)
        .then(|| point(px(position.x as f32), px(position.y as f32)))
}

pub(crate) fn reduce_motion() -> bool {
    let mut enabled = 1i32;
    // SPI_GETCLIENTAREAANIMATION writes a BOOL.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&mut enabled as *mut i32).cast(),
            0,
        )
    };
    ok != 0 && enabled == 0
}

pub(super) fn left_button_down() -> bool {
    // The high bit describes the current button state.
    (unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON)) }) < 0
}
