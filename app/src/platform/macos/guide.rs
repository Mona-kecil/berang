//! What the permission guide asks of AppKit: opening System Settings at a permission's pane, finding Settings'
//! window, the guide's window that never takes the keyboard, the icon you drag into Settings' list, and bringing
//! Berang back to the front. The rules are in `platform::guide`.

use berang_session::Permission;
use berang_text::page::start::Rect;
use gpui::{Bounds, Pixels, Window};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{AllocAnyThread, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAccessibility, NSApplication, NSDragOperation, NSDraggingContext, NSDraggingItem,
    NSDraggingSession, NSDraggingSource, NSEvent, NSFloatingWindowLevel, NSImageView,
    NSRunningApplication, NSScreen, NSWindow, NSWindowCollectionBehavior, NSWorkspace,
    NSWorkspaceOpenConfiguration,
};
use objc2_application_services::AXIsProcessTrusted;
use objc2_core_foundation::{CFDictionary, CFNumber, CFString, CFType, CGRect};
use objc2_core_graphics::{
    CGRectMakeWithDictionaryRepresentation, CGWindowListCopyWindowInfo, CGWindowListOption,
    kCGNullWindowID, kCGWindowBounds, kCGWindowLayer, kCGWindowOwnerPID,
};
use objc2_foundation::{
    NSArray, NSBundle, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSURL, ns_string,
};

use super::{desktop_top, ns_window};

const SYSTEM_SETTINGS: &str = "com.apple.systempreferences";

/// Opens System Settings at the permission's pane.
pub fn open_pane(permission: Permission) {
    let url = NSURL::URLWithString(&NSString::from_str(crate::platform::guide::pane(
        permission,
    )));
    if let Some(url) = url {
        NSWorkspace::sharedWorkspace().openURL(&url);
    }
}

pub fn accessibility_on() -> bool {
    // SAFETY: Takes no arguments.
    unsafe { AXIsProcessTrusted() }
}

/// Where System Settings' window is, if one shows, with the origin at the top left of the main screen. The list of
/// windows gives their bounds without Screen Recording access.
pub fn settings_frame() -> Option<Rect> {
    let pid = NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(
        SYSTEM_SETTINGS,
    ))
    .firstObject()?
    .processIdentifier();
    let windows = CGWindowListCopyWindowInfo(
        CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements,
        kCGNullWindowID,
    )?;
    // SAFETY: Each entry of the window list is a dictionary.
    let windows = unsafe { windows.cast_unchecked::<CFDictionary<CFString, CFType>>() };
    windows
        .iter()
        .filter(|window| number(window, unsafe { kCGWindowOwnerPID }) == Some(pid))
        .filter(|window| number(window, unsafe { kCGWindowLayer }) == Some(0))
        .filter_map(|window| bounds_of(&window))
        .max_by(|a, b| (a.width * a.height).total_cmp(&(b.width * b.height)))
}

fn number(window: &CFDictionary<CFString, CFType>, key: &CFString) -> Option<i32> {
    window
        .get(key)?
        .downcast_ref::<CFNumber>()
        .and_then(CFNumber::as_i32)
}

fn bounds_of(window: &CFDictionary<CFString, CFType>) -> Option<Rect> {
    let bounds = window.get(unsafe { kCGWindowBounds })?;
    let bounds = bounds.downcast_ref::<CFDictionary>()?;
    let mut rect = CGRect::ZERO;
    // SAFETY: `bounds` is a live dictionary, and `rect` is a valid place to write.
    unsafe { CGRectMakeWithDictionaryRepresentation(Some(bounds), &mut rect) }.then_some(Rect {
        x: rect.origin.x,
        y: rect.origin.y,
        width: rect.size.width,
        height: rect.size.height,
    })
}

/// Each screen's whole frame and the part of it that the menu bar and the Dock leave free, with the origin at the
/// top left of the main screen.
pub fn screens() -> Vec<(Rect, Rect)> {
    let Some(main) = MainThreadMarker::new() else {
        return Vec::new();
    };
    let top = desktop_top();
    let rect = |rect: NSRect| Rect {
        x: rect.origin.x,
        y: top - rect.origin.y - rect.size.height,
        width: rect.size.width,
        height: rect.size.height,
    };
    NSScreen::screens(main)
        .iter()
        .map(|screen| (rect(screen.frame()), rect(screen.visibleFrame())))
        .collect()
}

/// Makes the window a card that floats over every app and Space, takes no shadow of its own, and starts clear so it
/// can fade in. A click on it never makes it the key window, so System Settings keeps the keyboard.
pub fn prepare(window: &Window) -> bool {
    let kept = crate::native::no_activate(window);
    if let Some(window) = ns_window(window) {
        window.setOpaque(false);
        window.setHasShadow(false);
        window.setHidesOnDeactivate(false);
        window.setLevel(NSFloatingWindowLevel);
        window.setAlphaValue(0.0);
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary,
        );
    }
    kept
}

/// Moves the window so its top left is at (`x`, `y`) in desktop coordinates, and shows it without activating Berang.
pub fn place(window: &NSWindow, size: (f64, f64), x: f64, y: f64) {
    window.setFrame_display(frame(x, y, size), true);
    window.orderFrontRegardless();
}

/// Where the window's top left is now.
pub fn origin(window: &NSWindow) -> (f64, f64) {
    let frame = window.frame();
    (
        frame.origin.x,
        desktop_top() - frame.origin.y - frame.size.height,
    )
}

pub fn set_origin(window: &NSWindow, size: (f64, f64), x: f64, y: f64) {
    window.setFrame_display(frame(x, y, size), true);
}

fn frame(x: f64, y: f64, (width, height): (f64, f64)) -> NSRect {
    NSRect::new(
        NSPoint::new(x, desktop_top() - y - height),
        NSSize::new(width, height),
    )
}

pub fn set_alpha(window: &NSWindow, alpha: f64) {
    window.setAlphaValue(alpha);
}

/// Puts Berang's icon over `bounds`, in the window's own coordinates, as a drag source: dragged into System
/// Settings' list, it adds Berang to it.
pub fn drag_icon(window: &Window, bounds: Bounds<Pixels>) {
    let (Some(main), Some(window)) = (MainThreadMarker::new(), ns_window(window)) else {
        return;
    };
    let Some(content) = window.contentView() else {
        return;
    };
    let top = bounds.origin.y.as_f32() as f64;
    let height = bounds.size.height.as_f32() as f64;
    let y = if content.isFlipped() {
        top
    } else {
        content.bounds().size.height - top - height
    };
    let frame = NSRect::new(
        NSPoint::new(bounds.origin.x.as_f32() as f64, y),
        NSSize::new(bounds.size.width.as_f32() as f64, height),
    );
    for view in content.subviews().iter() {
        let any: &AnyObject = &view;
        if any.downcast_ref::<DragIcon>().is_some() {
            if view.frame() != frame {
                view.setFrame(frame);
            }
            return;
        }
    }
    let icon: Retained<DragIcon> =
        unsafe { msg_send![DragIcon::alloc(main), initWithFrame: frame] };
    icon.setImage(
        NSApplication::sharedApplication(main)
            .applicationIconImage()
            .as_deref(),
    );
    icon.setAccessibilityLabel(Some(ns_string!("Berang. Drag it into the list.")));
    content.addSubview(&icon);
}

define_class!(
    /// Berang's icon. Pressing on it starts dragging the app, as Finder does, even when System Settings has the
    /// keyboard.
    #[unsafe(super(NSImageView))]
    #[thread_kind = MainThreadOnly]
    #[name = "BerangGuideIcon"]
    struct DragIcon;

    impl DragIcon {
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            let url = NSBundle::mainBundle().bundleURL();
            let item = NSDraggingItem::initWithPasteboardWriter(
                NSDraggingItem::alloc(),
                ProtocolObject::from_ref(&*url),
            );
            // SAFETY: The icon is a live view, and its image is the item's picture.
            let image = self.image();
            let contents: Option<&AnyObject> = image.as_deref().map(|image| &***image);
            unsafe { item.setDraggingFrame_contents(self.bounds(), contents) };
            let items = NSArray::from_retained_slice(&[item]);
            self.beginDraggingSessionWithItems_event_source(
                &items,
                event,
                ProtocolObject::from_ref(self),
            );
        }
    }

    unsafe impl NSObjectProtocol for DragIcon {}

    unsafe impl NSDraggingSource for DragIcon {
        #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))]
        fn operation(&self, _session: &NSDraggingSession, _context: NSDraggingContext) -> NSDragOperation {
            NSDragOperation::Copy
        }
    }
);

pub fn reduce_motion() -> bool {
    let workspace = NSWorkspace::sharedWorkspace();
    // AppKit exposes this accessibility preference on the shared workspace.
    unsafe { msg_send![&*workspace, accessibilityDisplayShouldReduceMotion] }
}

/// Brings Berang to the front after you switch Accessibility on. macOS may not let an app activate itself while
/// another is in front, so Berang also asks to be opened, which it always honors.
pub fn open_self() {
    let url = NSBundle::mainBundle().bundleURL();
    if url
        .pathExtension()
        .is_none_or(|ext| ext.to_string() != "app")
    {
        return;
    }
    let open = NSWorkspaceOpenConfiguration::configuration();
    open.setActivates(true);
    NSWorkspace::sharedWorkspace()
        .openApplicationAtURL_configuration_completionHandler(&url, &open, None);
}
