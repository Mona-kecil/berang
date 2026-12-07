use std::fmt::{self, Display};
use std::path::Path;
use std::sync::{Arc, Mutex};

use berang_voice::kitten::{self, Kitten, Phonemizer};

#[derive(Debug, uniffi::Error)]
pub enum KittenError {
    Failed { message: String },
}

impl Display for KittenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Failed { message } => f.write_str(message),
        }
    }
}

impl std::error::Error for KittenError {}

fn error(err: impl Display) -> KittenError {
    KittenError::Failed {
        message: err.to_string(),
    }
}

#[uniffi::export(callback_interface)]
pub trait KittenProgress: Send + Sync {
    fn update(&self, fraction: f64) -> bool;
}

#[uniffi::export(callback_interface)]
pub trait KittenSamples: Send + Sync {
    fn push(&self, samples: Vec<f32>) -> bool;
}

#[uniffi::export]
pub fn kitten_download_size() -> u64 {
    kitten::download_size()
}

#[uniffi::export]
pub fn kitten_installed(root: String) -> bool {
    kitten::is_installed(Path::new(&root))
}

#[uniffi::export]
pub fn kitten_voices(root: String) -> Vec<String> {
    kitten::voices(Path::new(&root)).unwrap_or_default()
}

#[uniffi::export]
pub fn install_kitten(root: String, progress: Box<dyn KittenProgress>) -> Result<(), KittenError> {
    kitten::install(Path::new(&root), |fraction| progress.update(fraction)).map_err(error)
}

#[derive(uniffi::Object)]
pub struct KittenPhonemizer(Phonemizer);

#[uniffi::export]
impl KittenPhonemizer {
    #[uniffi::constructor]
    pub fn load(root: String, cache: Option<String>) -> Result<Arc<Self>, KittenError> {
        let phonemizer =
            Phonemizer::from_install(Path::new(&root), cache.as_deref().map(Path::new))
                .map_err(error)?;
        Ok(Arc::new(Self(phonemizer)))
    }

    pub fn phonemes(&self, text: String) -> Result<String, KittenError> {
        self.0.phonemes(&text).map_err(error)
    }
}

#[derive(uniffi::Object)]
pub struct KittenModel(Mutex<Kitten>);

#[uniffi::export]
impl KittenModel {
    #[uniffi::constructor]
    pub fn load(root: String, runtime: Option<String>) -> Result<Arc<Self>, KittenError> {
        let model =
            Kitten::load(Path::new(&root), runtime.as_deref().map(Path::new)).map_err(error)?;
        Ok(Arc::new(Self(Mutex::new(model))))
    }

    pub fn set_voice(&self, name: String) -> Result<(), KittenError> {
        self.0
            .lock()
            .map_err(error)?
            .set_voice(&name)
            .map_err(error)
    }

    pub fn speak(&self, text: String, sink: Box<dyn KittenSamples>) -> Result<(), KittenError> {
        self.0
            .lock()
            .map_err(error)?
            .speak(&text, |pcm| sink.push(pcm))
            .map_err(error)
    }
}
