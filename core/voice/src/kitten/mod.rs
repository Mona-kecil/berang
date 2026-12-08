//! Kitten TTS 2 nano in English, with Misaki and the official ONNX Runtime CPU library.

mod bart;
mod dq_fold;
mod g2p;
mod install;
mod model;

use std::path::Path;
use std::thread;

use anyhow::{Result, ensure};

pub use g2p::Phonemizer;
pub use install::{checkpoint, download_size, install, is_installed};
pub use model::voices;

use g2p::pieces;
use model::Model;

const CHUNK_PAUSE_SAMPLES: usize = 3_600;

pub struct Kitten {
    phonemizer: Phonemizer,
    model: Model,
    voice: String,
}

impl Kitten {
    /// Opens the installed checkpoint. The app passes its signed copy of ONNX Runtime.
    pub fn load(root: &Path, runtime: Option<&Path>) -> Result<Self> {
        ensure!(is_installed(root), "Download Kitten in Voices first.");
        let folder = checkpoint(root);
        let (phonemizer, model) = thread::scope(|scope| {
            let load_g2p = scope.spawn(|| Phonemizer::load(&folder));
            let model = Model::load(&folder, runtime);
            let phonemizer = load_g2p
                .join()
                .map_err(|_| anyhow::anyhow!("Kitten's phonemizer loader stopped."))?;
            Ok::<_, anyhow::Error>((phonemizer?, model?))
        })?;
        Ok(Self {
            phonemizer,
            model,
            voice: "eleanor".into(),
        })
    }

    pub fn set_voice(&mut self, voice: &str) -> Result<()> {
        let voice = voice.to_ascii_lowercase();
        ensure!(
            self.model.has_voice(&voice),
            "No Kitten voice named {voice}."
        );
        self.voice = voice;
        Ok(())
    }

    /// Sends mono PCM at 24 kHz. A false return stops at the current piece.
    pub fn speak(&mut self, text: &str, mut push: impl FnMut(Vec<f32>) -> bool) -> Result<()> {
        let phonemes = self.phonemizer.phonemes(text)?;
        for (index, piece) in pieces(&phonemes).iter().enumerate() {
            let audio = self.model.speak(piece, &self.voice, index == 0)?;
            if !audio.is_empty() && !push(audio) {
                return Ok(());
            }
        }
        push(vec![0.0; CHUNK_PAUSE_SAMPLES]);
        Ok(())
    }
}
