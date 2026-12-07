use std::fmt::{self, Display};
use std::path::Path;
use std::sync::{Arc, Mutex};

use berang_voice::{install, phonon::InstalledPhonon};

#[derive(Debug, uniffi::Error)]
pub enum PhononError {
    Failed { message: String },
}

impl Display for PhononError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Failed { message } => f.write_str(message),
        }
    }
}

impl std::error::Error for PhononError {}

fn error(err: impl Display) -> PhononError {
    PhononError::Failed {
        message: err.to_string(),
    }
}

#[uniffi::export(callback_interface)]
pub trait PhononProgress: Send + Sync {
    fn update(&self, fraction: f64) -> bool;
}

#[uniffi::export(callback_interface)]
pub trait PhononSamples: Send + Sync {
    fn push(&self, samples: Vec<f32>) -> bool;
}

#[uniffi::export]
pub fn phonon_download_size() -> u64 {
    install::download_size()
}

#[uniffi::export]
pub fn phonon_voices(root: String) -> Vec<String> {
    InstalledPhonon::voices(Path::new(&root))
}

#[uniffi::export]
pub fn install_phonon(root: String, progress: Box<dyn PhononProgress>) -> Result<(), PhononError> {
    install::install(Path::new(&root), |fraction| progress.update(fraction)).map_err(error)
}

#[derive(uniffi::Object)]
pub struct PhononModel(Mutex<InstalledPhonon>);

#[uniffi::export]
impl PhononModel {
    #[uniffi::constructor]
    pub fn load(root: String) -> Result<Arc<Self>, PhononError> {
        let model = InstalledPhonon::load(Path::new(&root)).map_err(error)?;
        if model.sample_rate() != 24_000 {
            return Err(error("Phonon must produce 24 kHz audio."));
        }
        Ok(Arc::new(Self(Mutex::new(model))))
    }

    pub fn set_voice(&self, name: String) -> Result<(), PhononError> {
        self.0
            .lock()
            .map_err(error)?
            .set_voice(&name)
            .map_err(error)
    }

    /// Delivers mono PCM at 24 kHz. Returning false from the sink stops generation.
    pub fn speak(&self, text: String, sink: Box<dyn PhononSamples>) -> Result<(), PhononError> {
        self.0
            .lock()
            .map_err(error)?
            .speak(&text, |pcm| sink.push(pcm.to_vec()))
            .map_err(error)
    }
}
