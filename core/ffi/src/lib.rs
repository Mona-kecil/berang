//! The Swift app's way into the Rust core. UniFFI turns what this crate exports into Swift.

use berang_text::speakable::{self, Chunk, SourceSpan, UrlStyle};

#[cfg(feature = "voice")]
mod audio;
mod files;
mod keys;
#[cfg(feature = "voice")]
mod kitten;
mod page;
#[cfg(feature = "voice")]
mod phonon;
#[cfg(feature = "voice")]
mod pocket;
#[cfg(feature = "voice")]
mod session;

uniffi::setup_scaffolding!();

/// The core's version, such as "0.1.0".
#[uniffi::export]
pub fn core_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

#[uniffi::remote(Record)]
pub struct SourceSpan {
    pub start: u32,
    pub end: u32,
}

#[uniffi::remote(Record)]
pub struct Chunk {
    pub text: String,
    pub source: SourceSpan,
    pub words: Vec<SourceSpan>,
}

#[uniffi::remote(Enum)]
pub enum UrlStyle {
    Domain,
    Skip,
}

/// What a voice says when chosen, and in its preview clip.
#[uniffi::export]
pub fn voice_sample_text() -> String {
    berang_text::VOICE_SAMPLE_TEXT.to_string()
}

/// Rewrites `text` into what a voice should say, in sentence chunks with their source spans. Offsets are UTF-16.
#[uniffi::export]
pub fn prepare(text: String, urls: UrlStyle) -> Vec<Chunk> {
    speakable::prepare(&text, urls)
}

/// When each space-separated word of `text` starts in `samples`, in seconds.
#[uniffi::export]
pub fn word_starts(text: String, samples: Vec<f32>, sample_rate: f64) -> Vec<f64> {
    speakable::word_starts(&text, &samples, sample_rate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_is_three_numbers() {
        let parts: Vec<_> = core_version().split('.').map(str::parse::<u32>).collect();
        assert_eq!(parts.len(), 3);
        assert!(parts.iter().all(Result::is_ok));
    }
}
