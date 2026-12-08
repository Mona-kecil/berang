//! What the Swift app saved in its defaults, for the first launch of this app over it. Both have the same bundle ID,
//! so they share one defaults domain: the Swift app's `engine`, `voice`, `speed`, `keepReady`, `hasRead`,
//! `askedScreenRecording`, `positions`, `playerSpot`, `tips.learned`, `tips.shown`, and `shortcut.<action>`.
//! `defaults export` reads them through the system's preferences service, which is also what the Swift app wrote
//! them through, so the newest values show even while the Swift app still runs.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Cursor;
use std::process::Command;

use anyhow::{Context as _, Result, bail};
use plist::{Dictionary, Value};
use serde::Deserialize;

use crate::shortcuts::Saved as Shortcut;

/// The defaults domain of every Berang release, for runs outside an app bundle.
pub const DOMAIN: &str = "io.github.mona-kecil.berang";

const KEEP_READY: [u32; 6] = [30, 60, 300, 600, 900, 0];
const SPEEDS: std::ops::RangeInclusive<f64> = 0.5..=3.0;

/// The player's place, as the Swift app saves it: the display's UUID, the edge, and how far down the display's
/// usable room the top of the player sits, from 0 to 1.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Spot {
    pub display: String,
    pub side: Side,
    pub y: f64,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Left,
    Right,
}

#[derive(Debug, Default, PartialEq)]
pub struct Saved {
    /// Whether the domain holds anything at all, which is so once the Swift app has run.
    pub present: bool,
    /// The Swift app's lowercase engine name.
    pub engine: Option<String>,
    pub voice: Option<String>,
    pub speed: Option<f32>,
    pub keep_seconds: Option<u32>,
    pub has_read: bool,
    pub asked_screen_recording: bool,
    /// The reading positions, in the JSON the core keeps them in.
    pub positions: Option<Vec<u8>>,
    pub player_spot: Option<Spot>,
    pub tips_learned: BTreeSet<String>,
    pub tips_shown: BTreeMap<String, u8>,
    /// The shortcuts that differ from the standard ones, by action.
    pub shortcuts: BTreeMap<String, Shortcut>,
}

/// The Swift app's saved settings in the domain of the running app, or of Berang's releases outside a bundle.
pub fn read() -> Result<Saved> {
    let domain = bundle_domain();
    let output = Command::new("/usr/bin/defaults")
        .args(["export", domain.as_deref().unwrap_or(DOMAIN), "-"])
        .output()
        .context("couldn't run defaults")?;
    if !output.status.success() {
        bail!(
            "defaults failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    parse(&output.stdout)
}

fn bundle_domain() -> Option<String> {
    objc2_foundation::NSBundle::mainBundle()
        .bundleIdentifier()
        .map(|id| id.to_string())
}

/// The settings in `defaults export`'s property list.
pub fn parse(plist: &[u8]) -> Result<Saved> {
    let Value::Dictionary(defaults) = Value::from_reader(Cursor::new(plist))? else {
        bail!("the defaults are not a dictionary");
    };
    Ok(saved(&defaults))
}

fn saved(defaults: &Dictionary) -> Saved {
    let text = |key: &str| {
        defaults
            .get(key)
            .and_then(Value::as_string)
            .map(str::to_owned)
    };
    let flag = |key: &str| {
        defaults
            .get(key)
            .and_then(Value::as_boolean)
            .unwrap_or(false)
    };
    let data = |key: &str| match defaults.get(key) {
        Some(Value::Data(bytes)) => Some(bytes.clone()),
        _ => None,
    };
    let number = |key: &str| match defaults.get(key) {
        Some(Value::Real(value)) => Some(*value),
        Some(Value::Integer(value)) => value.as_signed().map(|value| value as f64),
        _ => None,
    };
    Saved {
        present: !defaults.is_empty(),
        engine: text("engine"),
        voice: text("voice"),
        speed: number("speed")
            .filter(|speed| SPEEDS.contains(speed))
            .map(|speed| berang_session::speed_step(speed as f32)),
        keep_seconds: number("keepReady")
            .and_then(|seconds| u32::try_from(seconds as i64).ok())
            .filter(|seconds| KEEP_READY.contains(seconds)),
        has_read: flag("hasRead"),
        asked_screen_recording: flag("askedScreenRecording"),
        positions: data("positions"),
        player_spot: data("playerSpot").and_then(|json| serde_json::from_slice(&json).ok()),
        tips_learned: match defaults.get("tips.learned") {
            Some(Value::Array(ids)) => ids
                .iter()
                .filter_map(|id| id.as_string().map(str::to_owned))
                .collect(),
            _ => BTreeSet::new(),
        },
        tips_shown: match defaults.get("tips.shown") {
            Some(Value::Dictionary(shown)) => shown
                .iter()
                .filter_map(|(id, count)| {
                    let count = count.as_signed_integer()?;
                    Some((id.clone(), u8::try_from(count.clamp(0, 255)).ok()?))
                })
                .collect(),
            _ => BTreeMap::new(),
        },
        shortcuts: defaults
            .iter()
            .filter_map(|(key, value)| {
                let action = key.strip_prefix("shortcut.")?;
                let Value::Data(json) = value else {
                    return None;
                };
                Some((action.to_owned(), serde_json::from_slice(json).ok()?))
            })
            .collect(),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A `defaults export` of the Swift app after use, with the player moved to the left edge and two shortcuts
    /// changed. `positions` holds `{"https://a.test/x": {"index": 3, "text": "Hello", "date": 1.5}}`.
    pub(crate) const EXPORT: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>SUEnableAutomaticChecks</key>
	<true/>
	<key>askedScreenRecording</key>
	<true/>
	<key>engine</key>
	<string>kitten</string>
	<key>hasRead</key>
	<true/>
	<key>keepReady</key>
	<integer>600</integer>
	<key>playerSpot</key>
	<data>
	eyJkaXNwbGF5IjoiMUUyRDVBQjMtMDAwMC0wMDAwLTAwMDAtMDAwMDAwMDAwMDAxIiwic2lkZSI6ImxlZnQiLCJ5IjowLjI1fQ==
	</data>
	<key>positions</key>
	<data>
	eyJodHRwczpcL1wvYS50ZXN0XC94Ijp7ImluZGV4IjozLCJ0ZXh0IjoiSGVsbG8iLCJkYXRlIjoxLjV9fQ==
	</data>
	<key>shortcut.faster</key>
	<data>
	eyJrZXkiOjQ3LCJtb2RpZmllcnMiOjIwOTZ9
	</data>
	<key>shortcut.page</key>
	<data>
	eyJrZXkiOjQ5LCJtb2RpZmllcnMiOjI1Nn0=
	</data>
	<key>speed</key>
	<real>1.5</real>
	<key>tips.learned</key>
	<array>
		<string>more</string>
		<string>speed</string>
	</array>
	<key>tips.shown</key>
	<dict>
		<key>area</key>
		<integer>3</integer>
		<key>jump</key>
		<integer>1</integer>
	</dict>
	<key>voice</key>
	<string>eleanor</string>
</dict>
</plist>"#;

    pub(crate) const EMPTY: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
</dict>
</plist>"#;

    #[test]
    fn reads_everything_the_swift_app_saved() {
        let saved = parse(EXPORT.as_bytes()).unwrap();
        assert!(saved.present);
        assert_eq!(saved.engine.as_deref(), Some("kitten"));
        assert_eq!(saved.voice.as_deref(), Some("eleanor"));
        assert_eq!(saved.speed, Some(1.5));
        assert_eq!(saved.keep_seconds, Some(600));
        assert!(saved.has_read && saved.asked_screen_recording);
        assert_eq!(
            saved.player_spot,
            Some(Spot {
                display: "1E2D5AB3-0000-0000-0000-000000000001".into(),
                side: Side::Left,
                y: 0.25,
            })
        );
        assert_eq!(
            saved.tips_learned,
            BTreeSet::from(["more".to_owned(), "speed".to_owned()])
        );
        assert_eq!(
            saved.tips_shown,
            BTreeMap::from([("area".to_owned(), 3), ("jump".to_owned(), 1)])
        );
        assert_eq!(
            saved.shortcuts,
            BTreeMap::from([
                (
                    "faster".to_owned(),
                    Shortcut {
                        key: 47,
                        modifiers: 2096
                    }
                ),
                (
                    "page".to_owned(),
                    Shortcut {
                        key: 49,
                        modifiers: 256
                    }
                ),
            ])
        );
        let positions: serde_json::Value =
            serde_json::from_slice(&saved.positions.unwrap()).unwrap();
        assert_eq!(positions["https://a.test/x"]["index"], 3);
    }

    #[test]
    fn a_domain_without_berangs_keys_has_nothing_to_take() {
        let saved = parse(EMPTY.as_bytes()).unwrap();
        assert!(!saved.present);
        assert_eq!(saved.speed, None);
        assert_eq!(saved.keep_seconds, None);
        assert!(saved.shortcuts.is_empty());
    }

    #[test]
    fn leaves_out_what_the_swift_app_would_not_have_accepted() {
        let text = EXPORT
            .replace("<real>1.5</real>", "<real>9</real>")
            .replace("<integer>600</integer>", "<integer>7</integer>");
        let saved = parse(text.as_bytes()).unwrap();
        assert_eq!(saved.speed, None);
        assert_eq!(saved.keep_seconds, None);
    }

    #[test]
    fn unreadable_defaults_are_an_error() {
        assert!(parse(b"not a plist").is_err());
    }

    #[test]
    fn the_domain_is_the_bundle_id_of_every_release() {
        let info = include_str!("../../../../mac/App/Info.plist");
        assert!(info.contains(&format!("<string>{DOMAIN}</string>")));
    }
}
