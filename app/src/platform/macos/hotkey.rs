//! Global key combinations on the Mac. Mirrors `Hotkey.swift` and the keyboard watcher in `Shortcuts.swift`.
//!
//! A Carbon hot key needs no permission, and its key never reaches the app in front. The system lets several apps
//! register one combination and sends its presses to the latest (model/Shortcuts.tla), so registering never fails
//! because another app holds a combination. While you record a shortcut, an event tap watches the keyboard instead:
//! a press it sees that never arrives as a hot key went to macOS or another app. The tap is the Accessibility
//! permission's other use, and without the permission Berang can't tell and relies on its other checks.

use std::ffi::c_void;
use std::ptr::{self, NonNull};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, Once};
use std::time::Instant;

use berang_text::keys::{ComboKey, ComboModifiers, KeyCombo, MacKey, from_carbon, to_carbon};
use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{NSApplication, NSEvent, NSEventModifierFlags, NSEventType};
use objc2_core_foundation::{
    CFArray, CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType,
};

use crate::shortcuts::{Action, Keyboard, Message};

type Status = i32;
type Reference = *mut c_void;

/// 'brng', which marks Berang's hot keys.
const SIGNATURE: u32 = 0x6272_6E67;
/// 'keyb', and the event that a hot key is pressed.
const KEYBOARD: u32 = 0x6B65_7962;
const HOT_KEY_PRESSED: u32 = 5;
/// '----', the event's main parameter, and 'hkid', which is the type of a hot key's ID.
const DIRECT_OBJECT: u32 = 0x2D2D_2D2D;
const HOT_KEY_ID: u32 = 0x686B_6964;
const NOT_HANDLED: Status = -9874;

#[repr(C)]
#[derive(Clone, Copy)]
struct HotKeyId {
    signature: u32,
    id: u32,
}

#[repr(C)]
struct EventType {
    class: u32,
    kind: u32,
}

type Handler = extern "C" fn(call: Reference, event: Reference, data: *mut c_void) -> Status;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetApplicationEventTarget() -> Reference;
    fn RegisterEventHotKey(
        code: u32,
        modifiers: u32,
        id: HotKeyId,
        target: Reference,
        options: u32,
        out: *mut Reference,
    ) -> Status;
    fn UnregisterEventHotKey(hot_key: Reference) -> Status;
    fn InstallEventHandler(
        target: Reference,
        handler: Handler,
        count: usize,
        types: *const EventType,
        data: *mut c_void,
        out: *mut Reference,
    ) -> Status;
    fn GetEventParameter(
        event: Reference,
        name: u32,
        kind: u32,
        actual_kind: *mut u32,
        size: usize,
        actual_size: *mut usize,
        out: *mut c_void,
    ) -> Status;
    fn CopySymbolicHotKeys(out: *mut *const CFArray) -> Status;
}

/// The hot keys held, by ID, and where their presses go.
static TABLE: Mutex<Vec<(u32, Action)>> = Mutex::new(Vec::new());
static MESSAGES: Mutex<Option<async_channel::Sender<Message>>> = Mutex::new(None);
static NEXT_ID: AtomicU32 = AtomicU32::new(1);

/// Every hot key press comes through one handler on the application's event target. It sees every press, so it
/// passes on those that aren't Berang's.
extern "C" fn pressed(_call: Reference, event: Reference, _data: *mut c_void) -> Status {
    let mut id = HotKeyId {
        signature: 0,
        id: 0,
    };
    // SAFETY: `event` is the live event this handler was called with, and `id` is a `HotKeyId`, the type asked for.
    let status = unsafe {
        GetEventParameter(
            event,
            DIRECT_OBJECT,
            HOT_KEY_ID,
            ptr::null_mut(),
            size_of::<HotKeyId>(),
            ptr::null_mut(),
            (&raw mut id).cast(),
        )
    };
    if status != 0 || id.signature != SIGNATURE {
        return NOT_HANDLED;
    }
    let action = TABLE.lock().ok().and_then(|table| {
        table
            .iter()
            .find(|(held, _)| *held == id.id)
            .map(|(_, a)| *a)
    });
    let (Some(action), Ok(messages)) = (action, MESSAGES.lock()) else {
        return NOT_HANDLED;
    };
    if let Some(messages) = messages.as_ref() {
        let _ = messages.try_send(Message::Pressed(action));
    }
    0
}

/// A key combination held until this is dropped.
pub struct Hotkey {
    reference: Reference,
    id: u32,
}

impl Drop for Hotkey {
    fn drop(&mut self) {
        if self.reference.is_null() {
            return;
        }
        // SAFETY: `reference` came from `RegisterEventHotKey` and is unregistered once.
        unsafe { UnregisterEventHotKey(self.reference) };
        if let Ok(mut table) = TABLE.lock() {
            table.retain(|(id, _)| *id != self.id);
        }
    }
}

/// The Mac's keyboard, as the shortcuts hold it. Create it on the main thread.
pub struct Carbon {
    watcher: Option<Watcher>,
    messages: async_channel::Sender<Message>,
    /// Whether it registers with the system. A test's keyboard doesn't, so a test run never takes a shortcut from the
    /// Berang that is running.
    live: bool,
}

impl Carbon {
    pub fn new(messages: async_channel::Sender<Message>) -> Self {
        static INSTALL: Once = Once::new();
        *MESSAGES.lock().expect("hot key messages") = Some(messages.clone());
        INSTALL.call_once(|| {
            let spec = EventType {
                class: KEYBOARD,
                kind: HOT_KEY_PRESSED,
            };
            let mut handler: Reference = ptr::null_mut();
            // SAFETY: `spec` and `handler` are valid for the call, and `pressed` matches the handler's type.
            let status = unsafe {
                InstallEventHandler(
                    GetApplicationEventTarget(),
                    pressed,
                    1,
                    &raw const spec,
                    ptr::null_mut(),
                    &raw mut handler,
                )
            };
            if status != 0 {
                crate::log(&format!("hot key handler failed: {status}"));
            }
        });
        Self {
            watcher: None,
            messages,
            live: true,
        }
    }

    /// A keyboard that holds every combination without registering it.
    #[cfg(test)]
    pub fn silent(messages: async_channel::Sender<Message>) -> Self {
        Self {
            watcher: None,
            messages,
            live: false,
        }
    }
}

impl Keyboard for Carbon {
    type Hold = Hotkey;

    fn hold(&mut self, action: Action, combo: &KeyCombo) -> Option<Hotkey> {
        let MacKey { key, modifiers } = to_carbon(combo)?;
        if !self.live {
            return Some(Hotkey {
                reference: ptr::null_mut(),
                id: 0,
            });
        }
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let mut reference: Reference = ptr::null_mut();
        // SAFETY: `reference` is a valid pointer, and the target is the application's.
        let status = unsafe {
            RegisterEventHotKey(
                key,
                modifiers,
                HotKeyId {
                    signature: SIGNATURE,
                    id,
                },
                GetApplicationEventTarget(),
                0,
                &raw mut reference,
            )
        };
        if status != 0 || reference.is_null() {
            return None;
        }
        TABLE.lock().ok()?.push((id, action));
        Some(Hotkey { reference, id })
    }

    fn found(&self) -> Vec<KeyCombo> {
        if self.live {
            system_combos()
        } else {
            Vec::new()
        }
    }

    fn watch(&mut self, on: bool) {
        self.watcher = (on && self.live)
            .then(|| Watcher::start(&self.messages))
            .flatten();
    }
}

/// The combinations macOS keeps for itself and has turned on, such as ⌘ Space for Spotlight.
fn system_combos() -> Vec<KeyCombo> {
    let mut list: *const CFArray = ptr::null();
    // SAFETY: `list` is a valid pointer. On success it holds a retained array.
    if unsafe { CopySymbolicHotKeys(&raw mut list) } != 0 {
        return Vec::new();
    }
    // SAFETY: A successful copy returns a retained array.
    let Some(list) =
        NonNull::new(list.cast_mut()).map(|list| unsafe { CFRetained::from_raw(list) })
    else {
        return Vec::new();
    };
    // SAFETY: The array holds dictionaries from string keys to CoreFoundation values.
    let list = unsafe { list.cast_unchecked::<CFDictionary<CFString, CFType>>() };
    // Carbon's `kHISymbolicHotKey…` keys are macros for these strings.
    let [enabled, code, modifiers] = [
        "kHISymbolicHotKeyEnabled",
        "kHISymbolicHotKeyCode",
        "kHISymbolicHotKeyModifiers",
    ]
    .map(CFString::from_str);
    list.iter()
        .filter_map(|entry| {
            let on = entry.get(&enabled)?.downcast_ref::<CFBoolean>()?.as_bool();
            let number = |name: &CFString| {
                entry
                    .get(name)?
                    .downcast_ref::<CFNumber>()?
                    .as_i32()
                    .and_then(|value| u32::try_from(value).ok())
            };
            on.then_some(())?;
            Some(from_carbon(MacKey {
                key: number(&code)?,
                modifiers: number(&modifiers)?,
            }))
        })
        .collect()
}

const KEY_DOWN: u32 = 10;
const TAP_DISABLED_BY_TIMEOUT: u32 = 0xFFFF_FFFE;
const TAP_DISABLED_BY_USER_INPUT: u32 = 0xFFFF_FFFF;
const KEYBOARD_EVENT_KEYCODE: u32 = 9;
const FLAG_SHIFT: u64 = 0x2_0000;
const FLAG_CONTROL: u64 = 0x4_0000;
const FLAG_ALT: u64 = 0x8_0000;
const FLAG_COMMAND: u64 = 0x10_0000;

type TapCallback =
    extern "C" fn(proxy: Reference, kind: u32, event: Reference, data: *mut c_void) -> Reference;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventTapCreate(
        tap: u32,
        place: u32,
        options: u32,
        events: u64,
        callback: TapCallback,
        data: *mut c_void,
    ) -> Reference;
    fn CGEventTapEnable(tap: Reference, enable: bool);
    fn CGEventGetFlags(event: Reference) -> u64;
    fn CGEventGetIntegerValueField(event: Reference, field: u32) -> i64;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFRunLoopCommonModes: *const c_void;
    fn CFMachPortCreateRunLoopSource(
        allocator: *const c_void,
        port: Reference,
        order: isize,
    ) -> Reference;
    fn CFMachPortInvalidate(port: Reference);
    fn CFRunLoopGetMain() -> Reference;
    fn CFRunLoopAddSource(run_loop: Reference, source: Reference, mode: *const c_void);
    fn CFRunLoopRemoveSource(run_loop: Reference, source: Reference, mode: *const c_void);
    fn CFRelease(object: *const c_void);
}

struct TapState {
    messages: async_channel::Sender<Message>,
    tap: Mutex<Reference>,
}

/// Reports each key press that anything in the session receives, while it lives. Berang never changes or holds back
/// a press.
struct Watcher {
    state: *mut TapState,
    tap: Reference,
    source: Reference,
}

impl Watcher {
    /// None without the Accessibility permission, which an event tap that can change events needs.
    fn start(messages: &async_channel::Sender<Message>) -> Option<Self> {
        let state = Box::into_raw(Box::new(TapState {
            messages: messages.clone(),
            tap: Mutex::new(ptr::null_mut()),
        }));
        // SAFETY: `state` outlives the tap, which `drop` removes before it frees `state`. The callback matches the
        // callback's type.
        let tap =
            unsafe { CGEventTapCreate(1, 0, 0, 1u64 << KEY_DOWN, watched, state.cast::<c_void>()) };
        if tap.is_null() {
            // SAFETY: `state` was just made by `Box::into_raw` and nothing else holds it.
            drop(unsafe { Box::from_raw(state) });
            return None;
        }
        // SAFETY: `tap` is a live event tap, which makes a run loop source, the main run loop takes, and `state`
        // is live.
        let source = unsafe {
            *(*state).tap.lock().expect("tap") = tap;
            let source = CFMachPortCreateRunLoopSource(ptr::null(), tap, 0);
            CFRunLoopAddSource(CFRunLoopGetMain(), source, kCFRunLoopCommonModes);
            CGEventTapEnable(tap, true);
            source
        };
        Some(Self { state, tap, source })
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        // SAFETY: Each object was made in `start`, and is released once. The tap is gone before `state` is freed.
        unsafe {
            CGEventTapEnable(self.tap, false);
            CFRunLoopRemoveSource(CFRunLoopGetMain(), self.source, kCFRunLoopCommonModes);
            CFMachPortInvalidate(self.tap);
            CFRelease(self.source);
            CFRelease(self.tap);
            drop(Box::from_raw(self.state));
        }
    }
}

extern "C" fn watched(
    _proxy: Reference,
    kind: u32,
    event: Reference,
    data: *mut c_void,
) -> Reference {
    // SAFETY: `data` is the `TapState` that `Watcher::start` made, which lives as long as the tap does.
    let state = unsafe { &*data.cast::<TapState>() };
    match kind {
        TAP_DISABLED_BY_TIMEOUT | TAP_DISABLED_BY_USER_INPUT => {
            if let Ok(tap) = state.tap.lock() {
                // SAFETY: The tap is live.
                unsafe { CGEventTapEnable(*tap, true) };
            }
        }
        KEY_DOWN => {
            // SAFETY: `event` is the live key event this callback was called with.
            let (code, flags) = unsafe {
                (
                    CGEventGetIntegerValueField(event, KEYBOARD_EVENT_KEYCODE),
                    CGEventGetFlags(event),
                )
            };
            let combo = combo(
                u32::try_from(code).unwrap_or(u32::MAX),
                ComboModifiers {
                    control: flags & FLAG_CONTROL != 0,
                    alt: flags & FLAG_ALT != 0,
                    shift: flags & FLAG_SHIFT != 0,
                    meta: flags & FLAG_COMMAND != 0,
                },
            );
            let _ = state
                .messages
                .try_send(Message::Seen(combo, Instant::now()));
        }
        _ => {}
    }
    event
}

/// The combination for a key code and its modifiers.
fn combo(code: u32, modifiers: ComboModifiers) -> KeyCombo {
    KeyCombo {
        key: from_carbon(MacKey {
            key: code,
            modifiers: 0,
        })
        .key,
        modifiers,
    }
}

/// The combination typed in the key event being handled, as `Shortcuts.combo(_ event: NSEvent)` reads it. Call it from
/// a key down handler on the main thread.
pub fn typed() -> Option<KeyCombo> {
    let app = NSApplication::sharedApplication(MainThreadMarker::new()?);
    let event: Retained<NSEvent> = app.currentEvent()?;
    if event.r#type() != NSEventType::KeyDown {
        return None;
    }
    let flags = event.modifierFlags();
    Some(combo(
        u32::from(event.keyCode()),
        ComboModifiers {
            control: flags.contains(NSEventModifierFlags::Control),
            alt: flags.contains(NSEventModifierFlags::Option),
            shift: flags.contains(NSEventModifierFlags::Shift),
            meta: flags.contains(NSEventModifierFlags::Command),
        },
    ))
}

/// Whether Berang is the app in front, which is when it can tell the keys you press while recording from the ones
/// you press elsewhere.
pub fn active() -> bool {
    MainThreadMarker::new().is_some_and(|main| NSApplication::sharedApplication(main).isActive())
}

/// Escape with no modifier, which cancels recording.
pub fn is_cancel(combo: &KeyCombo) -> bool {
    combo.key == ComboKey::Escape && combo.modifiers == ComboModifiers::default()
}
