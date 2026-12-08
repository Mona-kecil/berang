use std::collections::BTreeMap;
use std::io::{Cursor, ErrorKind};
use std::sync::LazyLock;

use anyhow::{Context as _, Result, ensure};
use berang_session::{Engine, Voice, VoicePaths};
use berang_voice::audio::{AudioOut, Gate, VOICE_RATE};
use berang_voice::{kitten, phonon::InstalledPhonon, pocket};
use serde::Deserialize;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::errors::Error;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::probe::Hint;

pub const ENGINES: [Engine; 3] = [Engine::Phonon, Engine::Kitten, Engine::Pocket];

const PREVIEWS: &[(Engine, &str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/previews.rs"));

#[derive(Deserialize, Default)]
pub struct Profile {
    pub gender: Option<String>,
    pub group: Option<String>,
    pub style: Option<String>,
}

static PROFILES: LazyLock<BTreeMap<String, BTreeMap<String, Profile>>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../mac/App/Previews/voices.json"))
        .expect("voice profiles")
});

pub fn engine_name(engine: Engine) -> &'static str {
    match engine {
        Engine::Phonon => "Phonon",
        Engine::Kitten => "Kitten",
        Engine::Pocket => "Pocket",
    }
}

fn engine_key(engine: Engine) -> &'static str {
    match engine {
        Engine::Phonon => "phonon",
        Engine::Kitten => "kitten",
        Engine::Pocket => "pocket",
    }
}

/// The voice for a Berang that has no voice downloaded, which its first read downloads. Phonon streams, so its first
/// audio comes sooner than Kitten's, and it is the smaller of the two streaming engines. Delia is its American female
/// voice nearest to Kitten's Eleanor, which a user of the Swift app may remember.
pub fn first_voice() -> Voice {
    Voice {
        engine: Engine::Phonon,
        name: "Delia".into(),
    }
}

/// The voice an engine already on this device reads with when none was chosen. These stay as they were, so nobody's
/// voice changes under them.
pub fn default_voice(engine: Engine) -> Voice {
    Voice {
        engine,
        name: match engine {
            Engine::Phonon => "default",
            Engine::Kitten => "eleanor",
            Engine::Pocket => "alba",
        }
        .into(),
    }
}

pub fn installed(paths: &VoicePaths, engine: Engine) -> Vec<String> {
    match engine {
        Engine::Phonon => InstalledPhonon::voices(&paths.phonon),
        Engine::Kitten => kitten::voices(&paths.kitten).unwrap_or_default(),
        Engine::Pocket => pocket::voices(&paths.pocket),
    }
}

pub fn recorded(engine: Engine) -> impl Iterator<Item = &'static str> {
    PREVIEWS
        .iter()
        .filter_map(move |(kind, name, _)| (*kind == engine).then_some(*name))
}

pub fn profile(voice: &Voice) -> Option<&'static Profile> {
    PROFILES.get(engine_key(voice.engine))?.get(&voice.name)
}

pub fn title(name: &str) -> String {
    let mut letters = name.chars();
    letters
        .next()
        .into_iter()
        .flat_map(char::to_uppercase)
        .chain(letters)
        .collect()
}

pub fn summary(voice: &Voice) -> String {
    let Some(profile) = profile(voice) else {
        return engine_name(voice.engine).into();
    };
    let summary = profile
        .gender
        .iter()
        .map(|s| title(s))
        .chain(profile.style.iter().cloned())
        .collect::<Vec<_>>()
        .join(" · ");
    if summary.is_empty() {
        engine_name(voice.engine).into()
    } else {
        summary
    }
}

pub fn clip(voice: &Voice) -> Option<String> {
    recorded(voice.engine)
        .any(|name| voice.name == name)
        .then(|| format!("{}/{}", engine_key(voice.engine), voice.name))
}

pub fn play_clip(key: &str, gate: Gate) -> Result<()> {
    let (engine, name) = key.split_once('/').context("Invalid voice preview")?;
    let (_, _, bytes) = PREVIEWS
        .iter()
        .find(|(kind, item, _)| engine_key(*kind) == engine && *item == name)
        .context("Voice preview is missing")?;
    let input = MediaSourceStream::new(Box::new(Cursor::new(*bytes)), Default::default());
    let mut hint = Hint::new();
    hint.with_extension("m4a");
    let mut format = symphonia::default::get_probe()
        .format(&hint, input, &Default::default(), &Default::default())?
        .format;
    let track = format
        .default_track()
        .context("Voice preview has no audio")?;
    let track_id = track.id;
    let mut decoder =
        symphonia::default::get_codecs().make(&track.codec_params, &Default::default())?;
    let mut audio = AudioOut::open_with(gate.clone())?;
    while !gate.stopped() {
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(Error::IoError(err)) if err.kind() == ErrorKind::UnexpectedEof => break,
            Err(err) => return Err(err.into()),
        };
        if packet.track_id() != track_id {
            continue;
        }
        let decoded = decoder.decode(&packet)?;
        let spec = *decoded.spec();
        ensure!(
            spec.rate == VOICE_RATE && spec.channels.count() == 1,
            "Expected a mono, 24 kHz preview"
        );
        let mut samples = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
        samples.copy_interleaved_ref(decoded);
        audio.enqueue(samples.samples())?;
    }
    let played = audio.finish()?;
    if let Some(first) = played.first_sound {
        crate::log(&format!(
            "preview {key}: first audio in {:.0} ms, played {:.2} s, {} device errors",
            first.as_secs_f64() * 1000.0,
            played.played.as_secs_f64(),
            played.device_errors
        ));
    }
    Ok(())
}
