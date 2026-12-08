use std::io::Write as _;
use std::path::{Path, PathBuf};

use berang_session::{Engine, Snapshot, Voice, VoicePaths};
use serde::{Deserialize, Serialize};

use crate::voices::{ENGINES, default_voice, first_voice, installed};

#[cfg(target_os = "macos")]
mod carry_over;

const SETTINGS: &str = "gpui-settings.json";

pub struct Data {
    root: PathBuf,
    pub paths: VoicePaths,
    pub preferences: Preferences,
}

#[derive(Deserialize, Serialize)]
#[serde(default)]
pub struct Preferences {
    engine: String,
    voice: String,
    pub speed: f32,
    pub keep_seconds: u32,
    pub has_read: bool,
    /// The Mac asks for Screen Recording once, the first time a screen area needs it.
    pub asked_screen_recording: bool,
    #[serde(flatten)]
    pub tips: crate::tips::History,
    pub player_spots: crate::player::Memory,
    /// The shortcuts that differ from the standard ones, by action.
    pub shortcuts: std::collections::BTreeMap<String, crate::shortcuts::Saved>,
    /// The Mac app has taken what the Swift app saved, once (`carry_over`).
    pub carried_over: bool,
    /// Whether Berang checks for an update once a day. Only Windows reads it: Sparkle keeps this setting on the Mac.
    pub check_updates_daily: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            engine: String::new(),
            voice: String::new(),
            speed: 1.0,
            keep_seconds: 300,
            has_read: false,
            asked_screen_recording: false,
            tips: Default::default(),
            player_spots: Default::default(),
            shortcuts: Default::default(),
            carried_over: false,
            check_updates_daily: true,
        }
    }
}

impl Data {
    pub fn load() -> Self {
        let data_dir = dirs::data_local_dir().unwrap_or_else(std::env::temp_dir);
        let override_dir = std::env::var_os("BERANG_DATA_DIR").map(PathBuf::from);
        let root = override_dir
            .clone()
            .unwrap_or_else(|| data_dir.join("Berang"));
        let phonon = if cfg!(target_os = "macos") && override_dir.is_none() {
            data_dir.join("PhononTTS")
        } else {
            root.join("Phonon")
        };
        #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
        let mut data = Self::at(root, phonon);
        #[cfg(target_os = "macos")]
        {
            data.paths.runtime = crate::platform::macos::bundled_onnx_runtime();
            data.carry_over();
        }
        data
    }

    pub(crate) fn at(root: PathBuf, phonon: PathBuf) -> Self {
        let paths = VoicePaths {
            phonon,
            kitten: root.join("Kitten"),
            pocket: root.join("Pocket"),
            runtime: None,
            ocr: cfg!(target_os = "linux").then(|| root.join("OCR")),
        };
        let preferences = std::fs::read(root.join(SETTINGS))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self {
            root,
            paths,
            preferences,
        }
    }

    pub fn voice(&self) -> Voice {
        let engine = match self.preferences.engine.as_str() {
            "Phonon" => Some(Engine::Phonon),
            "Kitten" => Some(Engine::Kitten),
            "Pocket" => Some(Engine::Pocket),
            _ => None,
        };
        if let Some(engine) = engine {
            return Voice {
                engine,
                name: self.preferences.voice.clone(),
            };
        }
        ENGINES
            .into_iter()
            .find(|engine| !installed(&self.paths, *engine).is_empty())
            .map_or_else(first_voice, default_voice)
    }

    pub fn positions(&self) -> Option<Vec<u8>> {
        std::fs::read(self.root.join("gpui-positions.json")).ok()
    }

    pub fn store_positions(&self, bytes: &[u8]) {
        self.store("gpui-positions.json", bytes);
    }

    pub fn update(&mut self, snapshot: &Snapshot) {
        let engine = crate::voices::engine_name(snapshot.voice.engine);
        let settings = &mut self.preferences;
        if settings.engine == engine
            && settings.voice == snapshot.voice.name
            && settings.speed == snapshot.speed
            && settings.keep_seconds == snapshot.keep_seconds
            && settings.has_read == snapshot.has_read
        {
            return;
        }
        settings.engine = engine.into();
        settings.voice.clone_from(&snapshot.voice.name);
        settings.speed = snapshot.speed;
        settings.keep_seconds = snapshot.keep_seconds;
        settings.has_read = snapshot.has_read;
        self.store_preferences();
    }

    pub fn store_preferences(&self) {
        if let Ok(bytes) = serde_json::to_vec(&self.preferences) {
            self.store(SETTINGS, &bytes);
        }
    }

    fn store(&self, name: &str, bytes: &[u8]) {
        if let Err(error) = replace(&self.root, name, bytes) {
            crate::log(&format!("Couldn't save {name}: {error}"));
        }
    }
}

fn replace(root: &Path, name: &str, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::create_dir_all(root)?;
    let mut temp = tempfile::NamedTempFile::new_in(root)?;
    temp.write_all(bytes)?;
    temp.persist(root.join(name))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(root: &Path) -> Data {
        Data::at(root.into(), root.join("Phonon"))
    }

    /// `voices::installed` calls Kitten installed when its voice list can be read.
    pub(super) fn install_kitten(root: &Path) {
        let folder = root.join("Kitten/onnx-2-nano-en");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(
            folder.join("config.json"),
            r#"{"voices":{"en":[{"key":"eleanor"},{"key":"grace"}]}}"#,
        )
        .unwrap();
    }

    fn voice(engine: Engine, name: &str) -> Voice {
        Voice {
            engine,
            name: name.into(),
        }
    }

    #[test]
    fn a_fresh_install_starts_on_a_phonon_voice_that_has_a_preview() {
        let root = tempfile::tempdir().unwrap();
        let start = data(root.path()).voice();
        assert_eq!(start, voice(Engine::Phonon, "Delia"));
        assert!(crate::voices::recorded(Engine::Phonon).any(|name| name == start.name));
        assert!(crate::voices::profile(&start).is_some());
    }

    #[test]
    fn a_saved_kitten_voice_is_kept_even_with_nothing_installed() {
        let root = tempfile::tempdir().unwrap();
        let mut first = data(root.path());
        first.preferences.engine = "Kitten".into();
        first.preferences.voice = "grace".into();
        first.store_preferences();

        assert_eq!(data(root.path()).voice(), voice(Engine::Kitten, "grace"));
    }

    #[test]
    fn no_saved_voice_with_kitten_installed_stays_on_kitten() {
        let root = tempfile::tempdir().unwrap();
        install_kitten(root.path());
        assert_eq!(data(root.path()).voice(), voice(Engine::Kitten, "eleanor"));
    }

    #[test]
    fn engines_already_on_the_device_keep_their_standard_voices() {
        assert_eq!(default_voice(Engine::Phonon).name, "default");
        assert_eq!(default_voice(Engine::Kitten).name, "eleanor");
        assert_eq!(default_voice(Engine::Pocket).name, "alba");
    }

    /// An update replaces the program but must leave what the last build saved, whatever fields it had.
    #[test]
    fn settings_an_older_build_saved_load_with_the_daily_check_on() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(
            root.path().join(SETTINGS),
            br#"{"engine":"Kitten","voice":"Eleanor","speed":2.5,"keep_seconds":60,"has_read":true}"#,
        )
        .unwrap();
        let data = Data::at(root.path().into(), root.path().join("Phonon"));
        assert_eq!(data.preferences.speed, 2.5);
        assert_eq!(data.preferences.keep_seconds, 60);
        assert!(data.preferences.has_read);
        assert!(data.preferences.check_updates_daily);
    }

    #[test]
    fn turning_the_daily_check_off_is_saved() {
        let root = tempfile::tempdir().unwrap();
        let mut data = Data::at(root.path().into(), root.path().join("Phonon"));
        data.preferences.check_updates_daily = false;
        data.store_preferences();
        let reopened = Data::at(root.path().into(), root.path().join("Phonon"));
        assert!(!reopened.preferences.check_updates_daily);
    }
}
