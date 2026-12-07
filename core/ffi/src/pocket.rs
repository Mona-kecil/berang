use std::fmt::{self, Display};
use std::path::Path;
use std::sync::{Arc, Mutex};

use berang_voice::pocket::{self, Pocket};

#[derive(Debug, uniffi::Error)]
pub enum PocketError {
    Failed { message: String },
}

impl Display for PocketError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Failed { message } => f.write_str(message),
        }
    }
}

impl std::error::Error for PocketError {}

fn error(err: impl Display) -> PocketError {
    PocketError::Failed {
        message: err.to_string(),
    }
}

#[uniffi::export(callback_interface)]
pub trait PocketProgress: Send + Sync {
    fn update(&self, fraction: f64) -> bool;
}

#[uniffi::export(callback_interface)]
pub trait PocketSamples: Send + Sync {
    fn push(&self, samples: Vec<f32>) -> bool;
}

#[uniffi::export]
pub fn pocket_download_size() -> u64 {
    pocket::download_size()
}

#[uniffi::export]
pub fn pocket_installed(root: String) -> bool {
    pocket::is_installed(Path::new(&root))
}

#[uniffi::export]
pub fn pocket_voices(root: String) -> Vec<String> {
    pocket::voices(Path::new(&root))
}

#[uniffi::export]
pub fn install_pocket(root: String, progress: Box<dyn PocketProgress>) -> Result<(), PocketError> {
    pocket::install(Path::new(&root), |fraction| progress.update(fraction)).map_err(error)
}

#[derive(uniffi::Object)]
pub struct PocketModel(Mutex<Pocket>);

#[uniffi::export]
impl PocketModel {
    #[uniffi::constructor]
    pub fn load(root: String, runtime: Option<String>) -> Result<Arc<Self>, PocketError> {
        let model =
            Pocket::load(Path::new(&root), runtime.as_deref().map(Path::new)).map_err(error)?;
        Ok(Arc::new(Self(Mutex::new(model))))
    }

    pub fn set_voice(&self, name: String) -> Result<(), PocketError> {
        self.0
            .lock()
            .map_err(error)?
            .set_voice(&name)
            .map_err(error)
    }

    pub fn speak(&self, text: String, sink: Box<dyn PocketSamples>) -> Result<(), PocketError> {
        self.0
            .lock()
            .map_err(error)?
            .speak(&text, |pcm| sink.push(pcm))
            .map_err(error)
    }
}
