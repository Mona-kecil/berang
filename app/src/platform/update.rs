//! What Sparkle tells Berang about an update, and what the menu bar shows of it (model/Update.tla: `GentleReminders`,
//! `ClearBadge`). Sparkle opens its own window; this decides when, and which version the dot and menu item wait with.

/// What Sparkle's user driver reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// A daily check found this version. A check you asked for opens Sparkle's window and is not an event here.
    Found(String),
    /// You opened the update, or the update session ended.
    Done,
}

/// The version the dot and menu item offer, after `event`.
pub fn waiting(event: Event) -> Option<String> {
    match event {
        Event::Found(version) => Some(version),
        Event::Done => None,
    }
}

/// A check Berang made on its own opens Sparkle's window only when Berang is already the app in front.
pub fn opens_window(in_front: bool) -> bool {
    in_front
}

/// The menu item's label.
pub fn label(version: &str) -> String {
    format!("Update to {version}…")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_found_version_waits_until_you_look_or_the_session_ends() {
        assert_eq!(
            waiting(Event::Found("0.2.0".into())).as_deref(),
            Some("0.2.0")
        );
        assert_eq!(waiting(Event::Done), None);
    }

    #[test]
    fn a_daily_check_stays_behind_other_apps() {
        assert!(!opens_window(false));
        assert!(opens_window(true));
    }

    #[test]
    fn the_item_names_the_version() {
        assert_eq!(label("0.2.0"), "Update to 0.2.0…");
    }
}
