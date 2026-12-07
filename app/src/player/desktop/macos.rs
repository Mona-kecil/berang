use gpui::{App, Bounds, DisplayId, Pixels, Point, Window, point, px, size};
use objc2::{MainThreadMarker, msg_send};
use objc2_app_kit::{
    NSEvent, NSFloatingWindowLevel, NSScreen, NSView, NSWindow, NSWindowStyleMask, NSWorkspace,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, ns_string};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use super::Screen;

pub(super) fn screens(cx: &App) -> Vec<Screen> {
    let Some(main) = MainThreadMarker::new() else {
        return Vec::new();
    };
    let displays = cx.displays();
    let native = NSScreen::screens(main);
    let top = native
        .firstObject()
        .map_or(0.0, |screen| screen.frame().size.height);
    native
        .iter()
        .filter_map(|screen| {
            let number = screen
                .deviceDescription()
                .objectForKey(ns_string!("NSScreenNumber"))?;
            // AppKit stores the CGDirectDisplayID here as an NSNumber.
            let number: u32 = unsafe { msg_send![&*number, unsignedIntValue] };
            let id = DisplayId::new(u64::from(number));
            let display = displays.iter().find(|display| display.id() == id)?;
            Some(Screen {
                id,
                key: display
                    .uuid()
                    .map_or_else(|_| number.to_string(), |uuid| uuid.to_string()),
                frame: bounds(screen.frame(), top),
                room: bounds(screen.visibleFrame(), top),
                scale: 1.0,
            })
        })
        .collect()
}

fn desktop_top() -> f64 {
    MainThreadMarker::new()
        .and_then(|main| NSScreen::screens(main).firstObject())
        .map_or(0.0, |screen| screen.frame().size.height)
}

fn bounds(rect: NSRect, top: f64) -> Bounds<Pixels> {
    Bounds::new(
        point(
            px(rect.origin.x as f32),
            px((top - rect.origin.y - rect.size.height) as f32),
        ),
        size(px(rect.size.width as f32), px(rect.size.height as f32)),
    )
}

fn ns_window(window: &Window) -> Option<objc2::rc::Retained<NSWindow>> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return None;
    };
    // The window callback holds the GPUI content view alive on the AppKit thread.
    let view = unsafe { &*handle.ns_view.cast::<NSView>().as_ptr() };
    view.window()
}

pub(super) fn prepare(window: &Window) {
    if let Some(window) = ns_window(window) {
        window.setStyleMask(NSWindowStyleMask::NonactivatingPanel);
        window.setHasShadow(false);
        window.setHidesOnDeactivate(false);
        window.setLevel(NSFloatingWindowLevel);
    }
}

pub(super) fn frame(window: &Window) -> Option<Bounds<Pixels>> {
    ns_window(window).map(|window| bounds(window.frame(), desktop_top()))
}

pub(super) fn set_frame(window: &Window, frame: Bounds<Pixels>, cx: &App) {
    let rect = NSRect::new(
        NSPoint::new(
            f64::from(frame.left().as_f32()),
            desktop_top() - f64::from(frame.bottom().as_f32()),
        ),
        NSSize::new(
            f64::from(frame.size.width.as_f32()),
            f64::from(frame.size.height.as_f32()),
        ),
    );
    let Some(window) = ns_window(window) else {
        return;
    };
    // AppKit calls GPUI's resize delegate synchronously. Let GPUI return the window
    // to its store before asking AppKit to change the frame.
    cx.foreground_executor()
        .spawn(async move {
            if window.isVisible() && window.frame() != rect {
                window.setFrame_display(rect, true);
            }
        })
        .detach();
}

pub(super) fn pointer() -> Option<Point<Pixels>> {
    let p = NSEvent::mouseLocation();
    Some(point(px(p.x as f32), px((desktop_top() - p.y) as f32)))
}

pub(crate) fn reduce_motion() -> bool {
    let workspace = NSWorkspace::sharedWorkspace();
    // AppKit exposes this accessibility preference on the shared workspace.
    unsafe { msg_send![&*workspace, accessibilityDisplayShouldReduceMotion] }
}

pub(super) fn left_button_down() -> bool {
    NSEvent::pressedMouseButtons() & 1 != 0
}
