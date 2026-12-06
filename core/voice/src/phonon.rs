use anyhow::{Context as _, Result};
use ptts::checkpoint::{Checkpoint, DEFAULT_MODEL, ResolveOptions};
use ptts::preprocess::Lang;
use ptts::synth::{DeviceKind, Quant, Synth};

pub struct Phonon {
    synth: Synth,
}

impl Phonon {
    /// Loads Phonon 31m, English, with q8 weights. `model` is a folder or an `hf://owner/name` address, and the
    /// default model is downloaded on first use.
    pub fn load(model: Option<&str>) -> Result<Self> {
        let source = model.unwrap_or(DEFAULT_MODEL);
        let checkpoint = Checkpoint::locate(
            source,
            ResolveOptions {
                quant: Quant::Q80,
                weights: None,
            },
        )
        .with_context(|| format!("The voice at {source} can't be found."))?;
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

#[cfg(test)]
mod tests {
    use super::*;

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
