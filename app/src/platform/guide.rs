//! When the permission guide closes and where it sits, apart from AppKit. Mirrors the rules of `PermissionGuide.swift`.
//!
//! model/Permission.tla checks the rules this implements:
//! - Accessibility's guide closes once the once-a-second check finds access on (`Step::Granted`). No other guide
//!   closes that way.
//! - A guide closes after System Settings has been gone for a moment, and waits longer until it has found Settings'
//!   window. Asking again while Settings is open finds the window at once (`ask`).

use std::time::{Duration, Instant};

use berang_session::Permission;
use berang_text::page::start::Rect;

/// How often the guide looks for System Settings' window.
pub const LOOK_EVERY: Duration = Duration::from_millis(40);
/// How often it looks at whether Accessibility is on.
const CHECK_EVERY: Duration = Duration::from_secs(1);
/// How long System Settings may be gone before a guide that found it closes, and before one that has not found it
/// yet gives up, because System Settings can take a while to open.
const GRACE: Duration = Duration::from_millis(1500);
const LAUNCH_GRACE: Duration = Duration::from_secs(6);

/// The room around the card for its shadow, its gap to System Settings, and its drop below Settings' top edge.
pub const MARGIN: f64 = 12.0;
const GAP: f64 = 8.0;
const DROP: f64 = 72.0;

pub fn pane(permission: Permission) -> &'static str {
    match permission {
        Permission::Accessibility => {
            "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"
        }
        Permission::ScreenRecording => {
            "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture"
        }
    }
}

pub fn line(permission: Permission) -> &'static str {
    match permission {
        Permission::Accessibility => "Switch on Berang",
        // macOS reports Screen Recording as on only once Berang has reopened, and offers to do it.
        Permission::ScreenRecording => "Switch on Berang, then choose Quit & Reopen",
    }
}

/// What a look at System Settings and Accessibility asks the guide to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Stay,
    Close,
    /// Accessibility is on: close the guide, clear the failure, and bring Berang to the front.
    Granted,
}

/// The guide on screen: which permission it is for, and what it has seen of System Settings.
#[derive(Debug)]
pub struct Guide {
    pub permission: Permission,
    /// Whether System Settings' window has been seen, so the guide sits beside it. Once set, it stays set until
    /// the guide is asked for again with no window to be seen.
    pub beside: bool,
    last_seen: Instant,
    last_checked: Instant,
}

impl Guide {
    /// Permission.tla, Ask: a guide shown while System Settings is `open`.
    pub fn new(permission: Permission, open: bool, now: Instant) -> Self {
        Self {
            permission,
            beside: open,
            last_seen: now,
            last_checked: now,
        }
    }

    /// Permission.tla, Ask: asked again while this guide shows. System Settings that isn't there may be opening,
    /// which the guide waits for as it does for a new one.
    pub fn ask(&mut self, open: bool, now: Instant) {
        self.beside = open;
        self.last_seen = now;
        self.last_checked = now;
    }

    /// Permission.tla, Look, Check and Watch: one look. `open` is whether System Settings has a window now, and
    /// `trusted` reads Accessibility, which only a guide for Accessibility, once a second, does.
    pub fn look(&mut self, open: bool, trusted: impl FnOnce() -> bool, now: Instant) -> Step {
        if open {
            self.last_seen = now;
            self.beside = true;
        }
        if self.permission == Permission::Accessibility
            && now.duration_since(self.last_checked) >= CHECK_EVERY
        {
            self.last_checked = now;
            if trusted() {
                return Step::Granted;
            }
        }
        let patience = if self.beside { GRACE } else { LAUNCH_GRACE };
        if now.duration_since(self.last_seen) > patience {
            Step::Close
        } else {
            Step::Stay
        }
    }
}

/// The screen that System Settings is mostly on, as the room the guide may use. Each screen is its whole frame and
/// the part of it free of the menu bar and the Dock.
pub fn room_for(settings: Rect, screens: &[(Rect, Rect)]) -> Option<Rect> {
    screens
        .iter()
        .max_by(|(a, _), (b, _)| overlap(*a, settings).total_cmp(&overlap(*b, settings)))
        .map(|(_, room)| *room)
}

fn overlap(a: Rect, b: Rect) -> f64 {
    let width = (a.x + a.width).min(b.x + b.width) - a.x.max(b.x);
    let height = (a.y + a.height).min(b.y + b.height) - a.y.max(b.y);
    if width > 0.0 && height > 0.0 {
        width * height
    } else {
        0.0
    }
}

/// Where the guide's window goes: beside `settings`, on its right or else its left, level with a spot near its top.
/// The window is `width` by `height` including its margin, and all rectangles have the origin at the top left.
pub fn beside(settings: Rect, room: Rect, width: f64, height: f64) -> (f64, f64) {
    let mut x = settings.x + settings.width + GAP - MARGIN;
    if x + width - MARGIN > room.x + room.width {
        x = settings.x - GAP - width + MARGIN;
    }
    let x = x.clamp(room.x - MARGIN, room.x + room.width - width + MARGIN);
    let y =
        (settings.y + DROP - MARGIN).clamp(room.y - MARGIN, room.y + room.height - height + MARGIN);
    (x, y)
}

/// Where the guide waits before System Settings' window shows: the right of the main screen, centered.
pub fn resting(room: Rect, width: f64, height: f64) -> (f64, f64) {
    (
        room.x + room.width - width + MARGIN - 16.0,
        room.y + (room.height - height) / 2.0,
    )
}

/// How far a glide to the guide's place has gone after `t` of its time, from 0 to 1: it leaves fast and settles.
pub fn glide(t: f64) -> f64 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(5)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    fn after(start: Instant, ms: u64) -> Instant {
        start + Duration::from_millis(ms)
    }

    #[test]
    fn the_check_closes_the_accessibility_guide_once_access_is_on() {
        let start = Instant::now();
        let mut guide = Guide::new(Permission::Accessibility, true, start);
        // Settings is open, access is off: stay, and read Accessibility only once a second.
        let mut reads = 0;
        for ms in (40..=990).step_by(40) {
            let step = guide.look(
                true,
                || {
                    reads += 1;
                    false
                },
                after(start, ms),
            );
            assert_eq!(step, Step::Stay);
        }
        assert_eq!(reads, 0);
        assert_eq!(guide.look(true, || false, after(start, 1000)), Step::Stay);
        assert_eq!(guide.look(true, || true, after(start, 1500)), Step::Stay);
        assert_eq!(guide.look(true, || true, after(start, 2000)), Step::Granted);
    }

    #[test]
    fn a_screen_recording_guide_never_reads_accessibility() {
        let start = Instant::now();
        let mut guide = Guide::new(Permission::ScreenRecording, true, start);
        let step = guide.look(true, || panic!("read Accessibility"), after(start, 5000));
        assert_eq!(step, Step::Stay);
    }

    #[test]
    fn a_guide_that_found_settings_closes_after_it_is_gone_for_a_moment() {
        let start = Instant::now();
        let mut guide = Guide::new(Permission::ScreenRecording, true, start);
        assert_eq!(guide.look(false, || false, after(start, 1500)), Step::Stay);
        assert_eq!(guide.look(false, || false, after(start, 1501)), Step::Close);
    }

    #[test]
    fn a_guide_waits_longer_for_settings_to_open() {
        let start = Instant::now();
        let mut guide = Guide::new(Permission::ScreenRecording, false, start);
        assert_eq!(guide.look(false, || false, after(start, 5900)), Step::Stay);
        assert_eq!(guide.look(false, || false, after(start, 6001)), Step::Close);
    }

    #[test]
    fn finding_settings_ends_the_longer_wait() {
        let start = Instant::now();
        let mut guide = Guide::new(Permission::ScreenRecording, false, start);
        guide.look(true, || false, after(start, 2000));
        assert!(guide.beside);
        assert_eq!(guide.look(false, || false, after(start, 3501)), Step::Close);
    }

    #[test]
    fn asking_again_finds_an_open_settings_at_once() {
        let start = Instant::now();
        let mut guide = Guide::new(Permission::Accessibility, false, start);
        guide.ask(true, after(start, 1000));
        assert!(guide.beside);
        assert_eq!(guide.look(false, || false, after(start, 2501)), Step::Close);
    }

    #[test]
    fn asking_again_with_no_settings_waits_for_it_to_open() {
        let start = Instant::now();
        let mut guide = Guide::new(Permission::Accessibility, true, start);
        guide.ask(false, after(start, 1000));
        assert!(!guide.beside);
        assert_eq!(guide.look(false, || false, after(start, 6000)), Step::Stay);
    }

    #[test]
    fn the_guide_goes_right_of_settings_and_a_drop_below_its_top() {
        let room = rect(0.0, 25.0, 1440.0, 800.0);
        let settings = rect(100.0, 100.0, 700.0, 500.0);
        assert_eq!(beside(settings, room, 220.0, 150.0), (796.0, 160.0));
    }

    #[test]
    fn the_guide_goes_left_when_the_right_has_no_room() {
        let room = rect(0.0, 25.0, 1440.0, 800.0);
        let settings = rect(700.0, 100.0, 700.0, 500.0);
        let (x, _) = beside(settings, room, 220.0, 150.0);
        assert_eq!(x, 700.0 - 8.0 - 220.0 + 12.0);
    }

    #[test]
    fn the_guide_stays_on_the_screen() {
        let room = rect(0.0, 25.0, 1000.0, 600.0);
        let settings = rect(0.0, 0.0, 1000.0, 600.0);
        let (x, y) = beside(settings, room, 220.0, 150.0);
        assert!(x >= -MARGIN && x + 220.0 <= 1000.0 + MARGIN);
        assert!(y >= 25.0 - MARGIN && y + 150.0 <= 625.0 + MARGIN);
    }

    #[test]
    fn the_room_is_the_screen_settings_is_mostly_on() {
        let left = (
            rect(0.0, 0.0, 1000.0, 800.0),
            rect(0.0, 25.0, 1000.0, 775.0),
        );
        let right = (
            rect(1000.0, 0.0, 1000.0, 800.0),
            rect(1000.0, 25.0, 1000.0, 775.0),
        );
        let settings = rect(900.0, 100.0, 600.0, 400.0);
        assert_eq!(room_for(settings, &[left, right]), Some(right.1));
        assert_eq!(room_for(settings, &[]), None);
    }

    #[test]
    fn each_permission_opens_its_own_pane_with_its_own_line() {
        assert!(pane(Permission::Accessibility).ends_with("Privacy_Accessibility"));
        assert!(pane(Permission::ScreenRecording).ends_with("Privacy_ScreenCapture"));
        assert_eq!(line(Permission::Accessibility), "Switch on Berang");
        assert!(line(Permission::ScreenRecording).contains("Quit & Reopen"));
    }

    #[test]
    fn berang_looks_for_settings_far_faster_than_a_guide_gives_up() {
        assert!(LOOK_EVERY * 10 < GRACE);
    }

    #[test]
    fn the_guide_rests_at_the_right_of_the_screen_until_settings_shows() {
        let room = rect(0.0, 25.0, 1440.0, 800.0);
        assert_eq!(
            resting(room, 220.0, 150.0),
            (1440.0 - 220.0 + 12.0 - 16.0, 25.0 + 325.0)
        );
    }

    #[test]
    fn the_glide_starts_at_nothing_and_ends_at_all() {
        assert_eq!(glide(0.0), 0.0);
        assert_eq!(glide(1.0), 1.0);
        assert!(glide(0.5) > 0.9);
    }
}
