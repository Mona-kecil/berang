//! The app Berang reads: the last app in front other than Berang and System Settings. Pressing Read from Berang's
//! own window or from System Settings must not read those.

use std::ptr::NonNull;
use std::sync::Mutex;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSRunningApplication, NSWorkspace, NSWorkspaceApplicationKey,
    NSWorkspaceDidActivateApplicationNotification,
};
use objc2_foundation::NSNotification;

const SYSTEM_SETTINGS: &str = "com.apple.systempreferences";

/// An app to read. The process may have quit by the time it is read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub pid: i32,
    pub name: String,
    pub bundle: Option<String>,
}

static LAST: Mutex<Option<Target>> = Mutex::new(None);

fn target(app: &NSRunningApplication) -> Option<Target> {
    let pid = app.processIdentifier();
    let bundle = app.bundleIdentifier().map(|bundle| bundle.to_string());
    (pid != std::process::id() as i32 && bundle.as_deref() != Some(SYSTEM_SETTINGS)).then(|| {
        Target {
            pid,
            name: app
                .localizedName()
                .map(|name| name.to_string())
                .unwrap_or_default(),
            bundle,
        }
    })
}

fn remember(app: &NSRunningApplication) {
    if let Some(target) = target(app) {
        *LAST.lock().expect("frontmost app") = Some(target);
    }
}

/// Starts remembering which app is in front. Call it once, on the main thread.
pub fn watch() {
    let workspace = NSWorkspace::sharedWorkspace();
    if let Some(app) = workspace.frontmostApplication() {
        remember(&app);
    }
    let block = RcBlock::new(|note: NonNull<NSNotification>| {
        // SAFETY: The notification center passes a live notification.
        let note = unsafe { note.as_ref() };
        let app = note
            .userInfo()
            // SAFETY: A constant that AppKit defines.
            .and_then(|info| info.objectForKey(unsafe { NSWorkspaceApplicationKey }))
            .and_then(|app| app.downcast::<NSRunningApplication>().ok());
        if let Some(app) = app {
            remember(&app);
        }
    });
    // SAFETY: The block runs on the main thread, where the notification is posted, and the observer stays for as long
    // as Berang runs.
    let observer = unsafe {
        workspace
            .notificationCenter()
            .addObserverForName_object_queue_usingBlock(
                Some(NSWorkspaceDidActivateApplicationNotification),
                None,
                None,
                &block,
            )
    };
    std::mem::forget::<Retained<_>>(observer);
}

/// The app to read now.
pub fn current() -> Option<Target> {
    LAST.lock().expect("frontmost app").clone()
}
