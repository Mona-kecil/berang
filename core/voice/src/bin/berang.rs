use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail};
use berang_text::speakable::{UrlStyle, prepare};
use berang_voice::audio::{AudioOut, VOICE_RATE};
use berang_voice::phonon::Phonon;

const USAGE: &str = "usage: berang FILE [--model FOLDER_OR_HF_ADDRESS] [--silent]";

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let (mut file, mut model, mut silent) = (None, None, false);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--model" => model = Some(args.next().context(USAGE)?),
            "--silent" => silent = true,
            _ if file.is_none() => file = Some(arg),
            _ => bail!(USAGE),
        }
    }
    let file = file.context(USAGE)?;
    let text = std::fs::read_to_string(&file).with_context(|| format!("{file} can't be read."))?;
    let chunks = prepare(&text, UrlStyle::Domain);
    if chunks.is_empty() {
        bail!("{file} has nothing to read.");
    }

    let loading = Instant::now();
    let voice = Phonon::load(model.as_deref())?;
    anyhow::ensure!(
        voice.sample_rate() == VOICE_RATE,
        "The voice makes {} Hz audio, not {VOICE_RATE} Hz.",
        voice.sample_rate()
    );
    eprintln!("voice loaded in {:.2} s", loading.elapsed().as_secs_f64());

    let mut out = if silent {
        None
    } else {
        Some(AudioOut::open()?)
    };
    let started = Instant::now();
    let (mut first, mut samples) = (None, 0usize);
    for chunk in &chunks {
        voice.speak(&chunk.text, |pcm| {
            first.get_or_insert_with(|| started.elapsed());
            if let Some(out) = out.as_mut() {
                out.enqueue(pcm)?;
            }
            samples += pcm.len();
            Ok(())
        })?;
    }
    let spoken = started.elapsed();
    let playback = out.map(AudioOut::finish).transpose()?;

    let audio = samples as f64 / f64::from(VOICE_RATE);
    let words: usize = chunks
        .iter()
        .map(|c| c.text.split_whitespace().count())
        .sum();
    eprintln!(
        "{} chunks, {words} words, {audio:.1} s of speech",
        chunks.len()
    );
    let ms = |d: Duration| d.as_secs_f64() * 1e3;
    let Some(playback) = playback else {
        eprintln!(
            "first audio {:.0} ms after the text was handed over",
            ms(first.unwrap_or_default())
        );
        eprintln!(
            "work per second of speech {:.3} s ({:.1} s of work)",
            spoken.as_secs_f64() / audio,
            spoken.as_secs_f64()
        );
        return Ok(());
    };
    if let Some(first) = playback.first_sound {
        eprintln!(
            "first sound {:.0} ms after the device opened, plus {:.0} ms in the device's buffer",
            ms(first),
            ms(playback.device_latency)
        );
    }
    eprintln!(
        "played {:.1} s, {} underruns, {:.0} ms of silence after the first sound",
        playback.played.as_secs_f64(),
        playback.underruns,
        ms(playback.missed)
    );
    if let Some(at) = playback.first_device_error {
        eprintln!(
            "the device reported {} errors, the first {:.2} s after it opened",
            playback.device_errors,
            at.as_secs_f64()
        );
    }
    Ok(())
}
