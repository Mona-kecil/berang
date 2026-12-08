//! Picking a part of the screen, as `ScreenArea.swift` does: a dimmed picture of every display, the area the user
//! drags shown clear, Escape to cancel.
//!
//! The picture is taken with GDI (`BitBlt` from the screen) before the picker opens, and the area is cut from that
//! picture, not from the live screen. Windows.Graphics.Capture would need a Direct3D device, a frame pool, and a
//! copy back to the CPU for each display, to give the same pixels with a border drawn around them on Windows 10.
//! Cutting from the picture also means the picker is never in the image, and it needs no permission: Windows has no
//! Screen Recording switch for desktop apps. Windows can leave protected video black, which has no text to read.
//!
//! One window covers the virtual screen, so a drag may cross displays. The picker runs as per-monitor DPI aware
//! whatever the app is, so every coordinate here is in physical pixels, the pixels the picture and the OCR use.

#![cfg_attr(not(target_os = "windows"), allow(dead_code))]

#[cfg(target_os = "windows")]
pub use imp::pick;

/// The pixels of a picked area: `bgra` is `width` by `height`, top row first, fully opaque.
pub struct Capture {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

/// A drag shorter than this, in either direction, is a click or a slip, not an area.
const MIN_SIDE: i32 = 16;

/// A rectangle of the picture, in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Area {
    left: i32,
    top: i32,
    width: i32,
    height: i32,
}

impl Area {
    fn right(self) -> i32 {
        self.left + self.width
    }

    fn bottom(self) -> i32 {
        self.top + self.height
    }

    fn is_big_enough(self) -> bool {
        self.width >= MIN_SIDE && self.height >= MIN_SIDE
    }

    /// This and `other`, with `margin` pixels around, as one rectangle.
    fn union(self, other: Self, margin: i32) -> Self {
        let (left, top) = (self.left.min(other.left), self.top.min(other.top));
        Self {
            left: left - margin,
            top: top - margin,
            width: self.right().max(other.right()) - left + 2 * margin,
            height: self.bottom().max(other.bottom()) - top + 2 * margin,
        }
    }
}

/// The area dragged from `from` to `to`, kept inside a picture `bounds.0` pixels wide and `bounds.1` tall.
fn dragged(from: (i32, i32), to: (i32, i32), bounds: (i32, i32)) -> Area {
    let keep = |(x, y): (i32, i32)| (x.clamp(0, bounds.0), y.clamp(0, bounds.1));
    let (a, b) = (keep(from), keep(to));
    Area {
        left: a.0.min(b.0),
        top: a.1.min(b.1),
        width: (a.0 - b.0).abs(),
        height: (a.1 - b.1).abs(),
    }
}

/// The pixels of `area` in `bgra`, a picture `width` pixels wide. GDI leaves the alpha of what it draws at 0, which
/// Windows.Media.Ocr would read as transparent, so it is set to opaque.
fn crop(bgra: &[u8], width: i32, area: Area) -> Vec<u8> {
    let (row, take) = (width as usize * 4, area.width as usize * 4);
    let mut out = Vec::with_capacity(take * area.height as usize);
    for y in area.top..area.bottom() {
        let start = y as usize * row + area.left as usize * 4;
        out.extend_from_slice(&bgra[start..start + take]);
    }
    for pixel in out.as_chunks_mut::<4>().0 {
        pixel[3] = 255;
    }
    out
}

/// `src` at half its brightness, for what lies outside the area.
fn darken(src: &[u8], dst: &mut [u8]) {
    for (to, from) in dst
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(src.as_chunks::<4>().0)
    {
        *to = [from[0] >> 1, from[1] >> 1, from[2] >> 1, 255];
    }
}

/// Escape cancels only once it has been seen up: the shortcut that opened the picker may still be holding it.
#[derive(Default)]
struct EscapeKey {
    armed: bool,
}

impl EscapeKey {
    fn pressed(&mut self, down: bool) -> bool {
        self.armed |= !down;
        down && self.armed
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use std::ffi::c_void;
    use std::sync::Once;
    use std::time::Duration;

    use anyhow::{Context as _, Result, ensure};
    use berang_voice::audio::Gate;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, BitBlt, CAPTUREBLT, CreateCompatibleDC,
        CreateDIBSection, CreateSolidBrush, DIB_RGB_COLORS, DeleteDC, DeleteObject, EndPaint,
        ExcludeClipRect, FillRect, GdiFlush, GetDC, HBITMAP, HDC, HGDIOBJ, IntersectClipRect,
        InvalidateRect, PAINTSTRUCT, ReleaseDC, RestoreDC, SRCCOPY, SaveDC, SelectObject,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, ReleaseCapture, SetCapture, VK_ESCAPE,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CREATESTRUCTW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
        GWLP_USERDATA, GetMessageW, GetSystemMetrics, GetWindowLongPtrW, HWND_TOPMOST, IDC_CROSS,
        KillTimer, LoadCursorW, MSG, PostQuitMessage, RegisterClassExW, SM_CXVIRTUALSCREEN,
        SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_SHOWNA, SWP_NOACTIVATE,
        SetCursor, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage,
        WM_CAPTURECHANGED, WM_DESTROY, WM_ERASEBKGND, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
        WM_NCCREATE, WM_PAINT, WM_RBUTTONDOWN, WM_SETCURSOR, WM_TIMER, WNDCLASSEXW,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    };
    use windows::core::w;

    use super::{Area, Capture, EscapeKey, crop, darken, dragged};

    /// Menus fade out for a moment after they close, and the picture is of what is there when it is taken.
    const MENU_FADE: Duration = Duration::from_millis(150);
    /// How often the picker looks at Escape and at `Gate`, which window messages don't report.
    const WATCH_MS: u32 = 20;
    /// The width of the frame around the area, and so how far past it a repaint reaches.
    const FRAME: i32 = 2;

    /// ScreenArea.tla, PickedBeforeSpeaking. Shows the picture until the user drags an area, or presses Escape.
    /// Nothing is returned for Escape, for a right click, and when `gate` stops first, which closes the picker.
    pub fn pick(gate: &Gate) -> Result<Option<Capture>> {
        if gate.stopped() {
            return Ok(None);
        }
        std::thread::sleep(MENU_FADE);
        if gate.stopped() {
            return Ok(None);
        }
        // SAFETY: the previous context is put back when `_dpi` drops, on this same thread.
        let _dpi = DpiContext(unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)
        });
        let (x, y, width, height) = unsafe {
            (
                GetSystemMetrics(SM_XVIRTUALSCREEN),
                GetSystemMetrics(SM_YVIRTUALSCREEN),
                GetSystemMetrics(SM_CXVIRTUALSCREEN),
                GetSystemMetrics(SM_CYVIRTUALSCREEN),
            )
        };
        ensure!(width > 0 && height > 0, "Berang couldn't find your screen.");
        let started = std::time::Instant::now();
        let frozen = Surface::new(width, height)?;
        frozen.copy_from_screen(x, y)?;
        let mut dimmed = Surface::new(width, height)?;
        darken(frozen.pixels(), dimmed.pixels_mut());
        crate::log(&format!(
            "screen picture of {width} by {height} took {:.0} ms",
            started.elapsed().as_secs_f64() * 1000.0
        ));

        let mut picker = Box::new(Picker {
            frozen,
            dimmed,
            gate: gate.clone(),
            drag: None,
            chosen: None,
            escape: EscapeKey::default(),
        });
        let window = open(&mut picker, (x, y, width, height))?;
        let mut message = MSG::default();
        // SAFETY: `message` outlives each call. The loop ends on WM_QUIT, which the picker posts when it is done.
        while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
            unsafe {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        drop(window);
        Ok(picker.chosen.map(|area| Capture {
            width: area.width as u32,
            height: area.height as u32,
            bgra: crop(picker.frozen.pixels(), width, area),
        }))
    }

    /// What the window procedure needs, behind a pointer in the window.
    struct Picker {
        frozen: Surface,
        dimmed: Surface,
        gate: Gate,
        /// Where the button went down and where the pointer is now, while it is down.
        drag: Option<((i32, i32), (i32, i32))>,
        chosen: Option<Area>,
        escape: EscapeKey,
    }

    impl Picker {
        fn bounds(&self) -> (i32, i32) {
            (self.frozen.width, self.frozen.height)
        }

        fn area(&self) -> Option<Area> {
            self.drag.map(|(from, to)| dragged(from, to, self.bounds()))
        }
    }

    /// The previous DPI awareness of the thread, put back on drop.
    struct DpiContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT);

    impl Drop for DpiContext {
        fn drop(&mut self) {
            if !self.0.0.is_null() {
                // SAFETY: the value came from the same call on this thread.
                unsafe { SetThreadDpiAwarenessContext(self.0) };
            }
        }
    }

    /// A device-independent bitmap that GDI draws into and the CPU reads, top row first.
    struct Surface {
        dc: HDC,
        bitmap: HBITMAP,
        previous: HGDIOBJ,
        bits: *mut u8,
        width: i32,
        height: i32,
    }

    impl Surface {
        fn new(width: i32, height: i32) -> Result<Self> {
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    // A negative height puts the top row first.
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            // SAFETY: `info` and `bits` outlive the call, and the bitmap is released in `drop`.
            unsafe {
                let dc = CreateCompatibleDC(None);
                ensure!(
                    !dc.is_invalid(),
                    "Berang couldn't prepare the screen picture."
                );
                let bitmap = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)
                    .inspect_err(|_| {
                        let _ = DeleteDC(dc);
                    })
                    .context("Berang couldn't prepare the screen picture.")?;
                let previous = SelectObject(dc, bitmap.into());
                Ok(Self {
                    dc,
                    bitmap,
                    previous,
                    bits: bits.cast(),
                    width,
                    height,
                })
            }
        }

        fn len(&self) -> usize {
            self.width as usize * self.height as usize * 4
        }

        fn pixels(&self) -> &[u8] {
            // SAFETY: the bitmap owns `len` bytes at `bits` until it drops, and GDI is not drawing into it here.
            unsafe { std::slice::from_raw_parts(self.bits, self.len()) }
        }

        fn pixels_mut(&mut self) -> &mut [u8] {
            // SAFETY: as in `pixels`, and `&mut self` makes this the only reference.
            unsafe { std::slice::from_raw_parts_mut(self.bits, self.len()) }
        }

        /// Copies the screen from (`x`, `y`) on, over the size of this picture.
        fn copy_from_screen(&self, x: i32, y: i32) -> Result<()> {
            // SAFETY: the screen DC is released before returning, and GDI is finished with the bits after GdiFlush.
            unsafe {
                let screen = GetDC(None);
                ensure!(!screen.is_invalid(), "Berang couldn't see your screen.");
                // CAPTUREBLT keeps windows that are layered, as most of today's are.
                let copied = BitBlt(
                    self.dc,
                    0,
                    0,
                    self.width,
                    self.height,
                    Some(screen),
                    x,
                    y,
                    SRCCOPY | CAPTUREBLT,
                );
                ReleaseDC(None, screen);
                let _ = GdiFlush();
                copied.context("Berang couldn't copy your screen.")
            }
        }
    }

    impl Drop for Surface {
        fn drop(&mut self) {
            // SAFETY: each handle was made in `new` and is released once.
            unsafe {
                SelectObject(self.dc, self.previous);
                let _ = DeleteObject(self.bitmap.into());
                let _ = DeleteDC(self.dc);
            }
        }
    }

    /// The picker's window, destroyed on drop.
    struct Window(HWND);

    impl Drop for Window {
        fn drop(&mut self) {
            // SAFETY: the window belongs to this thread, which made it.
            unsafe {
                let _ = KillTimer(Some(self.0), 1);
                let _ = DestroyWindow(self.0);
            }
        }
    }

    const CLASS: windows::core::PCWSTR = w!("BerangScreenArea");

    /// A window over the whole virtual screen, above everything and never taking focus from the app being read.
    fn open(picker: &mut Picker, (x, y, width, height): (i32, i32, i32, i32)) -> Result<Window> {
        static REGISTER: Once = Once::new();
        let instance =
            unsafe { GetModuleHandleW(None) }.context("Berang couldn't open the picker.")?;
        REGISTER.call_once(|| {
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(procedure),
                hInstance: instance.into(),
                lpszClassName: CLASS,
                ..Default::default()
            };
            // SAFETY: `class` is valid for the call, and the name is a static string.
            unsafe { RegisterClassExW(&class) };
        });
        // SAFETY: `picker` outlives the window, which `pick` drops before it returns the picker's fields.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                CLASS,
                w!("Berang screen area"),
                WS_POPUP,
                x,
                y,
                width,
                height,
                None,
                None,
                Some(instance.into()),
                Some((picker as *mut Picker).cast()),
            )
        }
        .context("Berang couldn't open the picker.")?;
        let window = Window(hwnd);
        // SAFETY: `hwnd` is the window just made. It is placed without activating it, so the app stays in front.
        unsafe {
            SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                x,
                y,
                width,
                height,
                SWP_NOACTIVATE,
            )?;
            SetTimer(Some(hwnd), 1, WATCH_MS, None);
            let _ = ShowWindow(hwnd, SW_SHOWNA);
        }
        Ok(window)
    }

    fn picker<'a>(hwnd: HWND) -> Option<&'a mut Picker> {
        // SAFETY: the pointer is the `Picker` that `open` passed, which outlives the window, and is only used on
        // this thread, one message at a time.
        unsafe { (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Picker).as_mut() }
    }

    fn point(lparam: LPARAM) -> (i32, i32) {
        (
            i32::from(lparam.0 as i16),
            i32::from((lparam.0 >> 16) as i16),
        )
    }

    unsafe extern "system" fn procedure(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if message == WM_NCCREATE {
            // SAFETY: for this message `lparam` points to the CREATESTRUCTW that `CreateWindowExW` filled in.
            unsafe {
                let create = &*(lparam.0 as *const CREATESTRUCTW);
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize);
            }
        }
        let Some(picker) = picker(hwnd) else {
            return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
        };
        match message {
            WM_LBUTTONDOWN => {
                let at = point(lparam);
                picker.drag = Some((at, at));
                // SAFETY: capturing the mouse for this window, which is released on button up.
                unsafe { SetCapture(hwnd) };
            }
            WM_MOUSEMOVE if picker.drag.is_some() => {
                let before = picker.area();
                if let Some((from, _)) = picker.drag {
                    picker.drag = Some((from, point(lparam)));
                }
                repaint(hwnd, before, picker.area());
            }
            WM_LBUTTONUP if picker.drag.is_some() => {
                if let Some((from, _)) = picker.drag {
                    picker.drag = Some((from, point(lparam)));
                }
                let area = picker.area();
                picker.drag = None;
                // SAFETY: releases the capture taken on button down.
                let _ = unsafe { ReleaseCapture() };
                repaint(hwnd, area, None);
                // A click or a slip is not an area, and the picker stays.
                if let Some(area) = area.filter(|area| area.is_big_enough()) {
                    picker.chosen = Some(area);
                    unsafe { PostQuitMessage(0) };
                }
            }
            // The capture is taken away if another window grabs it: the drag ends with nothing picked.
            WM_CAPTURECHANGED if picker.drag.is_some() => {
                let before = picker.area();
                picker.drag = None;
                repaint(hwnd, before, None);
            }
            WM_RBUTTONDOWN => unsafe { PostQuitMessage(0) },
            WM_TIMER => {
                // SAFETY: reads the key state, which needs no focus.
                let escape = unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE.0)) } < 0;
                if picker.escape.pressed(escape) || picker.gate.stopped() {
                    unsafe { PostQuitMessage(0) };
                }
            }
            WM_SETCURSOR => {
                // SAFETY: the system cross cursor is shared and needs no release.
                unsafe {
                    if let Ok(cursor) = LoadCursorW(None, IDC_CROSS) {
                        SetCursor(Some(cursor));
                    }
                }
                return LRESULT(1);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                paint(hwnd, picker);
                return LRESULT(0);
            }
            WM_DESTROY => {
                // SAFETY: the window is going away, so nothing may reach the picker through it.
                unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) };
            }
            _ => {}
        }
        if matches!(
            message,
            WM_LBUTTONDOWN
                | WM_LBUTTONUP
                | WM_MOUSEMOVE
                | WM_RBUTTONDOWN
                | WM_TIMER
                | WM_CAPTURECHANGED
        ) {
            return LRESULT(0);
        }
        unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
    }

    /// Invalidates what a change from `before` to `after` redraws.
    fn repaint(hwnd: HWND, before: Option<Area>, after: Option<Area>) {
        let dirty = match (before, after) {
            (Some(a), Some(b)) => a.union(b, FRAME),
            (Some(a), None) | (None, Some(a)) => a.union(a, FRAME),
            (None, None) => return,
        };
        let rect = RECT {
            left: dirty.left,
            top: dirty.top,
            right: dirty.right(),
            bottom: dirty.bottom(),
        };
        // SAFETY: `rect` is valid for the call.
        unsafe {
            let _ = InvalidateRect(Some(hwnd), Some(&rect), false);
        }
    }

    /// Draws the dimmed picture outside the area, the clear picture inside, and a frame around it. Every pixel is
    /// written once, so nothing flickers.
    fn paint(hwnd: HWND, picker: &Picker) {
        let mut paint = PAINTSTRUCT::default();
        // SAFETY: `paint` outlives the pair of calls, and each device context is used only between them.
        unsafe {
            let dc = BeginPaint(hwnd, &mut paint);
            let rect = paint.rcPaint;
            let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
            if width > 0 && height > 0 {
                let area = picker.area();
                let saved = SaveDC(dc);
                if let Some(area) = area {
                    ExcludeClipRect(dc, area.left, area.top, area.right(), area.bottom());
                }
                let _ = BitBlt(
                    dc,
                    rect.left,
                    rect.top,
                    width,
                    height,
                    Some(picker.dimmed.dc),
                    rect.left,
                    rect.top,
                    SRCCOPY,
                );
                let _ = RestoreDC(dc, saved);
                if let Some(area) = area {
                    let saved = SaveDC(dc);
                    IntersectClipRect(dc, area.left, area.top, area.right(), area.bottom());
                    let _ = BitBlt(
                        dc,
                        rect.left,
                        rect.top,
                        width,
                        height,
                        Some(picker.frozen.dc),
                        rect.left,
                        rect.top,
                        SRCCOPY,
                    );
                    let _ = RestoreDC(dc, saved);
                    frame(dc, area);
                }
            }
            let _ = EndPaint(hwnd, &paint);
        }
    }

    /// A white frame just outside `area`, so the pixels inside are the ones that will be read.
    fn frame(dc: HDC, area: Area) {
        let sides = [
            (
                area.left - FRAME,
                area.top - FRAME,
                area.right() + FRAME,
                area.top,
            ),
            (
                area.left - FRAME,
                area.bottom(),
                area.right() + FRAME,
                area.bottom() + FRAME,
            ),
            (area.left - FRAME, area.top, area.left, area.bottom()),
            (area.right(), area.top, area.right() + FRAME, area.bottom()),
        ];
        // SAFETY: the brush is made and deleted here.
        unsafe {
            let brush = CreateSolidBrush(windows::Win32::Foundation::COLORREF(0x00FF_FFFF));
            for (left, top, right, bottom) in sides {
                FillRect(
                    dc,
                    &RECT {
                        left,
                        top,
                        right,
                        bottom,
                    },
                    brush,
                );
            }
            let _ = DeleteObject(brush.into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_in_any_direction_is_the_same_area() {
        let area = dragged((300, 400), (100, 150), (1920, 1080));
        assert_eq!(
            area,
            Area {
                left: 100,
                top: 150,
                width: 200,
                height: 250
            }
        );
        assert_eq!(dragged((100, 400), (300, 150), (1920, 1080)), area);
        assert_eq!(dragged((300, 150), (100, 400), (1920, 1080)), area);
    }

    #[test]
    fn a_drag_past_the_screen_stops_at_its_edge() {
        let area = dragged((1800, 1000), (2500, -40), (1920, 1080));
        assert_eq!(
            area,
            Area {
                left: 1800,
                top: 0,
                width: 120,
                height: 1000
            }
        );
    }

    #[test]
    fn a_click_or_a_slip_is_not_an_area() {
        assert!(!dragged((50, 50), (50, 50), (1920, 1080)).is_big_enough());
        assert!(!dragged((50, 50), (400, 55), (1920, 1080)).is_big_enough());
        assert!(!dragged((50, 50), (55, 400), (1920, 1080)).is_big_enough());
        assert!(dragged((50, 50), (66, 66), (1920, 1080)).is_big_enough());
    }

    #[test]
    fn a_repaint_covers_the_old_and_new_area_and_the_frame() {
        let old = Area {
            left: 10,
            top: 10,
            width: 50,
            height: 40,
        };
        let new = Area {
            left: 10,
            top: 10,
            width: 80,
            height: 30,
        };
        assert_eq!(
            old.union(new, 2),
            Area {
                left: 8,
                top: 8,
                width: 84,
                height: 44
            }
        );
    }

    /// A 4 by 3 picture whose pixel at (x, y) is [x, y, 7, 0].
    fn picture() -> Vec<u8> {
        (0..3u8)
            .flat_map(|y| (0..4u8).flat_map(move |x| [x, y, 7, 0]))
            .collect()
    }

    #[test]
    fn a_crop_takes_the_pixels_of_the_area_and_makes_them_opaque() {
        let area = Area {
            left: 1,
            top: 1,
            width: 2,
            height: 2,
        };
        assert_eq!(
            crop(&picture(), 4, area),
            [1, 1, 7, 255, 2, 1, 7, 255, 1, 2, 7, 255, 2, 2, 7, 255]
        );
    }

    #[test]
    fn the_dimmed_picture_is_half_as_bright_and_opaque() {
        let mut dimmed = [0; 8];
        darken(&[200, 100, 51, 0, 0, 255, 1, 0], &mut dimmed);
        assert_eq!(dimmed, [100, 50, 25, 255, 0, 127, 0, 255]);
    }

    #[test]
    fn escape_held_from_the_shortcut_does_not_cancel() {
        let mut escape = EscapeKey::default();
        assert!(!escape.pressed(true));
        assert!(!escape.pressed(true));
        assert!(!escape.pressed(false));
        assert!(escape.pressed(true));
    }
}
