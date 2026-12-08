//! Keeps Berang up to date through Sparkle, the same framework, feed, and keys as the Swift app (`SUFeedURL` and
//! `SUPublicEDKey` in the bundle's Info.plist). Sparkle checks once a day and when you choose the menu item. It
//! installs an update only once you choose to, and only if both its EdDSA signature and its code signature match
//! this build's (model/Update.tla). A daily check that finds an update while another app is in front doesn't open a
//! window over your work: the menu bar icon gets a dot, and its menu offers the update.
//!
//! Sparkle.framework is loaded from the bundle's Frameworks folder when Berang starts, so building Berang needs
//! none of it. Outside a bundle, such as under `cargo run`, there is no updater.

use async_channel::Sender;
use gpui::{App, Global};
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject, Bool, NSObject, NSObjectProtocol};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::NSApplication;
use objc2_foundation::{NSBundle, NSString};

use crate::log;
use crate::platform::update::{self, Event};

/// Sparkle's `SUNoUpdateError`.
const NO_UPDATE: isize = 1001;

define_class!(
    /// Sparkle's delegate, for what it finds and for when its standard window may open. Sparkle calls it on the
    /// main thread and doesn't retain it.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "BerangUpdateDelegate"]
    #[ivars = Sender<Event>]
    struct Delegate;

    impl Delegate {
        #[unsafe(method(supportsGentleScheduledUpdateReminders))]
        fn gentle(&self) -> Bool {
            Bool::YES
        }

        #[unsafe(method(standardUserDriverShouldHandleShowingScheduledUpdate:andInImmediateFocus:))]
        fn shows_scheduled(&self, _update: &AnyObject, in_front: Bool) -> Bool {
            Bool::new(update::opens_window(in_front.as_bool()))
        }

        #[unsafe(method(standardUserDriverWillHandleShowingUpdate:forUpdate:state:))]
        fn will_show(&self, _handles: Bool, item: &AnyObject, state: &AnyObject) {
            let asked: Bool = unsafe { msg_send![state, userInitiated] };
            if !asked.as_bool() {
                self.send(Event::Found(version(item)));
            }
        }

        #[unsafe(method(standardUserDriverDidReceiveUserAttentionForUpdate:))]
        fn attended(&self, _update: &AnyObject) {
            self.send(Event::Done);
        }

        #[unsafe(method(standardUserDriverWillFinishUpdateSession))]
        fn finishing(&self) {
            self.send(Event::Done);
        }

        #[unsafe(method(updater:didFindValidUpdate:))]
        fn found(&self, _updater: &AnyObject, item: &AnyObject) {
            log(&format!("update found: {}", version(item)));
        }

        #[unsafe(method(updaterDidNotFindUpdate:))]
        fn none_found(&self, _updater: &AnyObject) {
            log("update: Berang is up to date");
        }

        #[unsafe(method(updater:didAbortWithError:))]
        fn aborted(&self, _updater: &AnyObject, error: &AnyObject) {
            // Sparkle ends a check that finds nothing the same way, with its "no update" error.
            let code: isize = unsafe { msg_send![error, code] };
            if code != NO_UPDATE {
                let reason: Retained<NSString> =
                    unsafe { msg_send![error, localizedDescription] };
                log(&format!("update failed: {reason}"));
            }
        }
    }

    unsafe impl NSObjectProtocol for Delegate {}
);

impl Delegate {
    fn send(&self, event: Event) {
        let _ = self.ivars().try_send(event);
    }
}

fn version(item: &AnyObject) -> String {
    let version: Retained<NSString> = unsafe { msg_send![item, displayVersionString] };
    version.to_string()
}

struct Sparkle {
    controller: Retained<AnyObject>,
    /// Sparkle holds its delegates weakly.
    _delegate: Retained<Delegate>,
}

impl Global for Sparkle {}

fn load() -> Result<&'static AnyClass, String> {
    let frameworks = NSBundle::mainBundle()
        .privateFrameworksPath()
        .ok_or("the app has no Frameworks folder")?;
    let path = NSString::from_str(&format!("{frameworks}/Sparkle.framework"));
    let bundle = NSBundle::bundleWithPath(&path).ok_or("Sparkle.framework is not in the app")?;
    // SAFETY: Sparkle is Berang's own bundled framework, signed with the app.
    if !unsafe { bundle.load() } {
        return Err("Sparkle.framework would not load".into());
    }
    AnyClass::get(c"SPUStandardUpdaterController").ok_or_else(|| "Sparkle has no updater".into())
}

/// Starts Sparkle's daily checks and shows what they find in the tray (`tray::set_update`).
pub fn start(cx: &mut App) {
    let Some(main) = MainThreadMarker::new() else {
        return;
    };
    let class = match load() {
        Ok(class) => class,
        Err(reason) => {
            log(&format!("updates off: {reason}"));
            return;
        }
    };
    let (events, found) = async_channel::unbounded();
    let this = main.alloc::<Delegate>().set_ivars(events);
    let delegate: Retained<Delegate> = unsafe { msg_send![super(this), init] };
    let controller: Retained<AnyObject> = unsafe {
        let allocated: Allocated<AnyObject> = msg_send![class, alloc];
        msg_send![
            allocated,
            initWithStartingUpdater: Bool::YES,
            updaterDelegate: &*delegate,
            userDriverDelegate: &*delegate,
        ]
    };
    cx.set_global(Sparkle {
        controller,
        _delegate: delegate,
    });
    cx.spawn(async move |cx| {
        while let Ok(event) = found.recv().await {
            cx.update(|cx| crate::tray::set_update(update::waiting(event), cx));
        }
    })
    .detach();
    log("updates on");
}

/// The tray's Update to item: brings Berang forward and shows the update Sparkle found.
pub fn check(cx: &App) {
    let (Some(main), Some(sparkle)) = (MainThreadMarker::new(), cx.try_global::<Sparkle>()) else {
        return;
    };
    NSApplication::sharedApplication(main).activate();
    let _: () = unsafe { msg_send![&*sparkle.controller, checkForUpdates: None::<&AnyObject>] };
}

/// Whether Sparkle checks once a day. Sparkle keeps this in the app's defaults, as it did for the Swift app.
pub fn checks_daily(cx: &App) -> bool {
    let Some(sparkle) = cx.try_global::<Sparkle>() else {
        return true;
    };
    let updater: Retained<AnyObject> = unsafe { msg_send![&*sparkle.controller, updater] };
    let daily: Bool = unsafe { msg_send![&*updater, automaticallyChecksForUpdates] };
    daily.as_bool()
}

pub fn set_checks_daily(daily: bool, cx: &App) {
    let Some(sparkle) = cx.try_global::<Sparkle>() else {
        return;
    };
    let updater: Retained<AnyObject> = unsafe { msg_send![&*sparkle.controller, updater] };
    let _: () = unsafe { msg_send![&*updater, setAutomaticallyChecksForUpdates: Bool::new(daily)] };
}

/// The version in the app's Info.plist, such as `0.1.15`. Outside a bundle, the version this was built as.
pub fn app_version() -> String {
    NSBundle::mainBundle()
        .objectForInfoDictionaryKey(&NSString::from_str("CFBundleShortVersionString"))
        .and_then(|value| value.downcast::<NSString>().ok())
        .map_or_else(
            || env!("CARGO_PKG_VERSION").to_owned(),
            |text| text.to_string(),
        )
}
