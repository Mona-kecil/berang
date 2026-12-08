//! The highlight's window on the raw AppKit handle: transparent, clicks pass through, and it never takes focus.

use berang_text::page::start::Rect;
use gpui::{App, Rgba, Window};
use objc2_app_kit::{
    NSColor, NSColorSpace, NSFloatingWindowLevel, NSWindowAnimationBehavior,
    NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};

use super::{desktop_top, ns_window};

/// The window floats over every app, on every Space and over full-screen apps, like `Highlight.swift`'s.
pub fn prepare(window: &Window) {
    let Some(window) = ns_window(window) else {
        return;
    };
    window.setStyleMask(NSWindowStyleMask::NonactivatingPanel);
    window.setOpaque(false);
    window.setBackgroundColor(Some(&NSColor::clearColor()));
    window.setHasShadow(false);
    window.setIgnoresMouseEvents(true);
    window.setHidesOnDeactivate(false);
    window.setLevel(NSFloatingWindowLevel);
    // No fade when it is shown or hidden: the highlight never eases.
    window.setAnimationBehavior(NSWindowAnimationBehavior::None);
    window.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::IgnoresCycle
            | NSWindowCollectionBehavior::FullScreenAuxiliary,
    );
}

/// Covers `viewport`, in desktop coordinates with the origin at the top left, and shows the window without
/// activating Berang.
pub fn place(window: &Window, viewport: Rect, cx: &App) {
    let Some(window) = ns_window(window) else {
        return;
    };
    let frame = NSRect::new(
        NSPoint::new(viewport.x, desktop_top() - viewport.y - viewport.height),
        NSSize::new(viewport.width, viewport.height),
    );
    // AppKit calls GPUI's resize delegate synchronously. Let GPUI return the window to its store first.
    cx.foreground_executor()
        .spawn(async move {
            if window.frame() != frame {
                window.setFrame_display(frame, false);
            }
            window.orderFrontRegardless();
        })
        .detach();
}

pub fn hide(window: &Window, cx: &App) {
    let Some(window) = ns_window(window) else {
        return;
    };
    cx.foreground_executor()
        .spawn(async move { window.orderOut(None) })
        .detach();
}

/// Marks are in points, which are the window's.
pub fn unit(_: &Window) -> f64 {
    1.0
}

/// The system accent color, as the Swift highlight uses it.
pub fn accent() -> Option<Rgba> {
    let color =
        NSColor::controlAccentColor().colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())?;
    Some(Rgba {
        r: color.redComponent() as f32,
        g: color.greenComponent() as f32,
        b: color.blueComponent() as f32,
        a: 1.0,
    })
}
