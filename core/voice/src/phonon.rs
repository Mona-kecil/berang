use std::path::Path;

use anyhow::{Context as _, Result, bail};
use ptts::checkpoint::{Checkpoint, DEFAULT_MODEL, ResolveOptions};
use ptts::preprocess::Lang;
use ptts::synth::{DeviceKind, Quant, Session, SpeechOptions, Synth};

use crate::install;
#[cfg(target_os = "macos")]
use crate::legacy_phonon::{self, LegacyPhonon};

const CPU_OPTIONS: ResolveOptions<'static> = ResolveOptions {
    quant: Quant::Q80,
    weights: None,
};

pub struct Phonon {
    synth: Synth,
}

impl Phonon {
    /// Size xn's CPU pool before loading the voice. Its workers synchronize on each
    /// operation, and using both threads of each core can delay long prompts.
    #[cfg(target_os = "linux")]
    pub fn use_physical_cores() {
        let cores = num_cpus::get_physical();
        if cores == 0
            || cores >= num_cpus::get()
            || std::env::var_os("RAYON_NUM_THREADS").is_some()
            || std::env::var_os("XN_THREADPOOL").is_some_and(|value| value == "0")
        {
            return;
        }

        xn::threadpool::start_pool_with(
            xn::threadpool::PoolConfig {
                workers: cores - 1,
                spin_budget: None,
            },
            |worker| {
                std::thread::spawn(worker);
            },
        );
    }

    /// Loads Phonon 31m, English, with q8 weights. `model` is a folder or an `hf://owner/name` address, and the
    /// default model is downloaded on first use.
    pub fn load(model: Option<&str>) -> Result<Self> {
        let source = model.unwrap_or(DEFAULT_MODEL);
        let checkpoint = Checkpoint::locate(source, CPU_OPTIONS)
            .with_context(|| format!("The voice at {source} can't be found."))?;
        Self::from_checkpoint(checkpoint)
    }

    fn from_checkpoint(checkpoint: Checkpoint) -> Result<Self> {
        let mut synth = checkpoint
            .builder(Lang::En)
            .device(DeviceKind::Cpu)
            .build()
            .context("The voice won't load.")?;
        checkpoint.register_voices(&mut synth);
        Ok(Self { synth })
    }

    pub fn sample_rate(&self) -> u32 {
        self.synth.sample_rate()
    }

    /// Speaks `text`, giving each piece of audio to `sink` as it is made.
    pub fn speak(&self, text: &str, mut sink: impl FnMut(&[f32]) -> Result<()>) -> Result<()> {
        for pcm in self
            .synth
            .stream(text)
            .context("The voice couldn't start.")?
        {
            sink(&pcm.context("The voice stopped.")?)?;
        }
        Ok(())
    }
}

/// A voice from Berang's CPU checkpoint or an existing Mac Core ML bundle.
pub struct InstalledPhonon {
    engine: InstalledEngine,
}

enum InstalledEngine {
    Cpu {
        model: Phonon,
        name: String,
        session: Session,
    },
    #[cfg(target_os = "macos")]
    Legacy(LegacyPhonon),
}

impl InstalledPhonon {
    pub fn voices(root: &Path) -> Vec<String> {
        if install::cpu_installed(root) {
            return install::cpu_voices();
        }
        #[cfg(target_os = "macos")]
        if let Some(voices) = legacy_phonon::voices(root) {
            return voices;
        }
        Vec::new()
    }

    pub fn load(root: &Path) -> Result<Self> {
        if install::cpu_installed(root) {
            let model = Phonon::from_checkpoint(Checkpoint::resolve(
                install::checkpoint(root),
                CPU_OPTIONS,
            )?)?;
            let name = "default".to_owned();
            let session = model
                .synth
                .session_default(&SpeechOptions::default().voice(&name))?;
            return Ok(Self {
                engine: InstalledEngine::Cpu {
                    model,
                    name,
                    session,
                },
            });
        }
        #[cfg(target_os = "macos")]
        if legacy_phonon::voices(root).is_some() {
            return Ok(Self {
                engine: InstalledEngine::Legacy(LegacyPhonon::load(root)?),
            });
        }
        bail!("Phonon isn't installed.")
    }

    pub fn set_voice(&mut self, voice: &str) -> Result<()> {
        match &mut self.engine {
            InstalledEngine::Cpu {
                model,
                name,
                session,
            } => {
                if name != voice {
                    *session = model
                        .synth
                        .session_default(&SpeechOptions::default().voice(voice))?;
                    *name = voice.to_owned();
                }
                Ok(())
            }
            #[cfg(target_os = "macos")]
            InstalledEngine::Legacy(model) => model.set_voice(voice),
        }
    }

    pub fn sample_rate(&self) -> u32 {
        match &self.engine {
            InstalledEngine::Cpu { model, .. } => model.sample_rate(),
            #[cfg(target_os = "macos")]
            InstalledEngine::Legacy(_) => 24_000,
        }
    }

    pub fn speak(&mut self, text: &str, mut sink: impl FnMut(&[f32]) -> bool) -> Result<()> {
        match &mut self.engine {
            InstalledEngine::Cpu { session, .. } => {
                for pcm in session.stream(text).context("The voice couldn't start.")? {
                    if !sink(&pcm.context("The voice stopped.")?) {
                        break;
                    }
                }
                Ok(())
            }
            #[cfg(target_os = "macos")]
            InstalledEngine::Legacy(model) => model.speak(text, &mut sink),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Swift app's Core ML voice, in `PhononTTS/models`, is what a user updating from it has. The GPUI app reads
    /// it as it is, so the update asks for no download (docs/cross-platform-plan.md, M3).
    #[cfg(target_os = "macos")]
    #[test]
    fn a_swift_installs_core_ml_voice_is_offered_without_a_download() {
        let root = tempfile::tempdir().unwrap();
        let models = legacy_phonon::directory(root.path());
        std::fs::create_dir_all(&models).unwrap();
        std::fs::write(models.join("host.safetensors"), b"weights").unwrap();
        let bundle = |size: usize| {
            format!(
                r#"{{"voices":["Zed","default","Alfie"],"files":[{{"path":"host.safetensors","size":{size}}}]}}"#
            )
        };
        std::fs::write(models.join("bundle.json"), bundle(7)).unwrap();
        assert_eq!(
            InstalledPhonon::voices(root.path()),
            ["default", "Alfie", "Zed"]
        );

        // A bundle with a file cut short is not offered, so it can be downloaded again.
        std::fs::write(models.join("bundle.json"), bundle(8)).unwrap();
        assert!(InstalledPhonon::voices(root.path()).is_empty());
    }

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "requires the Swift app's Core ML voice; set BERANG_TEST_PHONON_CORE_ML to the folder holding `models`"]
    fn a_swift_installs_core_ml_voice_makes_audio_at_24_khz() {
        let root =
            std::env::var_os("BERANG_TEST_PHONON_CORE_ML").expect("the folder holding models");
        let root = Path::new(&root);
        assert!(!install::cpu_installed(root));
        let voices = InstalledPhonon::voices(root);
        assert!(voices.contains(&"default".to_owned()), "{voices:?}");
        let mut voice = InstalledPhonon::load(root).expect("the voice loads");
        assert_eq!(voice.sample_rate(), 24_000);
        for name in ["default", voices.last().unwrap()] {
            voice.set_voice(name).expect(name);
            let mut samples = Vec::new();
            voice
                .speak("Otters are playful animals.", |pcm| {
                    samples.extend_from_slice(pcm);
                    true
                })
                .expect("it speaks");
            let seconds = samples.len() as f32 / 24_000.0;
            assert!((0.5..6.0).contains(&seconds), "{name}: {seconds} s");
            assert!(samples.iter().any(|s| s.abs() > 0.05), "{name}");
        }
    }

    #[test]
    #[ignore = "requires a downloaded CPU checkpoint; set BERANG_TEST_PHONON to its install root"]
    fn installed_voice_makes_audio_at_24_khz() {
        let root = std::env::var_os("BERANG_TEST_PHONON").expect("Phonon install root");
        let root = Path::new(&root);
        assert!(install::cpu_installed(root));
        let mut voice = InstalledPhonon::load(root).expect("the voice loads");
        assert_eq!(voice.sample_rate(), 24_000);
        for name in InstalledPhonon::voices(root) {
            voice.set_voice(&name).expect(&name);
            let mut samples = Vec::new();
            voice
                .speak("Otters are playful animals.", |pcm| {
                    samples.extend_from_slice(pcm);
                    true
                })
                .expect("it speaks");
            let seconds = samples.len() as f32 / 24_000.0;
            assert!((0.5..6.0).contains(&seconds), "{name}: {seconds} s");
            assert!(samples.iter().all(|s| s.is_finite()), "{name}");
            assert!(samples.iter().any(|s| s.abs() > 0.05), "{name}");
        }
    }

    #[test]
    #[ignore = "downloads the voice"]
    fn a_sentence_makes_audio_at_24_khz() {
        let voice = Phonon::load(None).expect("the voice loads");
        assert_eq!(voice.sample_rate(), 24_000);
        let mut samples = Vec::new();
        voice
            .speak("Otters are playful animals.", |pcm| {
                samples.extend_from_slice(pcm);
                Ok(())
            })
            .expect("it speaks");
        let seconds = samples.len() as f32 / 24_000.0;
        assert!((0.8..4.0).contains(&seconds), "{seconds} s");
        assert!(samples.iter().any(|s| s.abs() > 0.05));
    }
}
