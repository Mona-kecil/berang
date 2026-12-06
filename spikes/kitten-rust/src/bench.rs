//! Times the voice the way `bench/adapters/common.py` does: a warm voice, one sentence at a time, the first audio of each
//! passage, and seconds of work per second of audio. Playback is simulated: it starts when the first audio exists, and
//! each later sentence stalls it if it is not ready when the previous one ends.

use crate::g2p::Phonemizer;
use crate::kitten::{Kitten, SAMPLE_RATE};
use crate::wav::write_wav;
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::Instant;

#[derive(Deserialize)]
struct Corpus {
    warmup: String,
    passages: Vec<Passage>,
}

#[derive(Deserialize)]
struct Passage {
    id: String,
    sentences: Vec<String>,
}

#[derive(Serialize)]
struct PassageMetrics {
    id: String,
    first_audio_s: f64,
    synth_s: f64,
    /// Seconds of speech, without Kitten's pause after each sentence.
    speech_s: f64,
    /// Seconds Berang plays: speech and pauses.
    audio_s: f64,
    /// Work per second of audio played, pauses included.
    rtf: f64,
    /// Work per second of speech, pauses left out: the stricter number.
    rtf_speech: f64,
    stall_s: f64,
    empty_sentences: usize,
    /// Of `synth_s`: turning text into phonemes, and running the ONNX model.
    phonemes_s: f64,
    model_s: f64,
}

#[derive(Serialize)]
struct Metrics {
    threads: usize,
    voice: String,
    load_s: f64,
    cold_first_s: f64,
    sr: usize,
    passages: Vec<PassageMetrics>,
}

pub fn run(corpus: &Path, out: &Path, model: &Path, phonemizer_dir: &Path, voice: &str, threads: usize, wanted: Option<&str>, embedded: bool) -> Result<()> {
    let corpus: Corpus = serde_json::from_slice(&std::fs::read(corpus)?)?;
    std::fs::create_dir_all(out)?;

    let clock = Instant::now();
    let phonemizer = Phonemizer::load(phonemizer_dir, embedded)?;
    let mut kitten = Kitten::load(model, "en", threads)?;
    let load_s = clock.elapsed().as_secs_f64();

    let clock = Instant::now();
    let mut warm = 0;
    kitten.say(&phonemizer, &corpus.warmup, voice, |audio, pause| {
        if !pause {
            warm += audio.len()
        }
    })?;
    let cold_first_s = clock.elapsed().as_secs_f64();
    if warm == 0 {
        bail!("warmup produced no audio");
    }

    let wanted: Option<Vec<&str>> = wanted.map(|w| w.split(',').collect());
    let mut passages = Vec::new();
    for passage in &corpus.passages {
        if wanted.as_ref().is_some_and(|w| !w.contains(&passage.id.as_str())) {
            continue;
        }
        let (mut samples, mut ready, mut lengths, mut speech) = (Vec::<f32>::new(), Vec::new(), Vec::new(), 0usize);
        let mut first: Option<f64> = None;
        let spent_before = kitten.spent;
        let start = Instant::now();
        for sentence in &passage.sentences {
            let before = samples.len();
            kitten.say(&phonemizer, sentence, voice, |audio, pause| {
                if first.is_none() && !pause && !audio.is_empty() {
                    first = Some(start.elapsed().as_secs_f64());
                }
                if !pause {
                    speech += audio.len();
                }
                samples.extend(audio);
            })?;
            ready.push(start.elapsed().as_secs_f64());
            lengths.push((samples.len() - before) as f64 / SAMPLE_RATE as f64);
        }
        let synth_s = start.elapsed().as_secs_f64();
        let first = first.unwrap_or(f64::NAN);
        let audio_s = samples.len() as f64 / SAMPLE_RATE as f64;
        let speech_s = speech as f64 / SAMPLE_RATE as f64;

        let mut clock = (first + lengths[0]).max(ready[0]);
        let mut stall = 0.0;
        for i in 1..ready.len() {
            stall += (ready[i] - clock).max(0.0);
            clock = clock.max(ready[i]) + lengths[i];
        }

        write_wav(&samples, &out.join(format!("{}.wav", passage.id)))?;
        passages.push(PassageMetrics {
            id: passage.id.clone(),
            first_audio_s: first,
            synth_s,
            speech_s,
            audio_s,
            rtf: synth_s / audio_s,
            rtf_speech: synth_s / speech_s,
            stall_s: stall,
            empty_sentences: lengths.iter().filter(|l| **l < 0.2).count(),
            phonemes_s: kitten.spent.phonemes - spent_before.phonemes,
            model_s: kitten.spent.model - spent_before.model,
        });
    }
    let metrics = Metrics { threads, voice: voice.to_string(), load_s, cold_first_s, sr: SAMPLE_RATE, passages };
    std::fs::write(out.join("metrics.json"), serde_json::to_string_pretty(&metrics)?)?;
    Ok(())
}
