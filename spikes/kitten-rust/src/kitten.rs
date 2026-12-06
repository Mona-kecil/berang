//! Kitten TTS 2 nano on ONNX Runtime, and the speaking around it: `Kitten2.speak` and `Kitten2.say`.

use crate::g2p::{pieces, Phonemizer};
use anyhow::{anyhow, bail, Context, Result};
use ort::session::Session;
use ort::value::Tensor;
use serde::Deserialize;
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use std::time::Instant;

pub const SAMPLE_RATE: usize = 24_000;
/// Kitten's silence after each chunk.
const PAUSE_SECONDS: f64 = 0.15;
const END_TOKEN: i64 = 10;

#[derive(Deserialize)]
struct VoiceEntry {
    key: String,
    name: String,
    description: String,
}

#[derive(Deserialize)]
struct Listing {
    voices: HashMap<String, Vec<VoiceEntry>>,
}

pub struct Voice {
    pub key: String,
    pub name: String,
    pub description: String,
}

/// Seconds `say` has spent so far, by stage, for finding what limits the speed.
#[derive(Default, Clone, Copy)]
pub struct Spent {
    pub phonemes: f64,
    pub model: f64,
}

pub struct Kitten {
    pub spent: Spent,
    session: Session,
    vocab: HashMap<char, i64>,
    /// One style vector per input length, per voice: `[510, 256]`.
    packs: HashMap<String, Vec<Vec<f32>>>,
    pub voices: Vec<Voice>,
}

impl Kitten {
    /// Loads one language of a folder laid out as KittenML/kitten-tts-2-nano: config.json, vocab.json, the language's
    /// int8 ONNX graph, and its voice packs (voices_<language>.npz).
    pub fn load(folder: &Path, language: &str, threads: usize) -> Result<Self> {
        let listing: Listing = serde_json::from_slice(&std::fs::read(folder.join("config.json"))?)?;
        let table: HashMap<String, i64> = serde_json::from_slice(&std::fs::read(folder.join("vocab.json"))?)?;
        let vocab = table.into_iter().filter_map(|(s, id)| single(&s).map(|c| (c, id))).collect();
        let packs = read_npz(&folder.join(format!("voices_{language}.npz")))?;
        let voices = listing
            .voices
            .get(language)
            .map(|v| v.iter().filter(|e| packs.contains_key(&e.key)).map(|e| Voice { key: e.key.clone(), name: e.name.clone(), description: e.description.clone() }).collect())
            .unwrap_or_default();
        let session = session(&folder.join(format!("kitten_tts_2_nano_{language}.onnx")), threads)?;
        Ok(Kitten { spent: Spent::default(), session, vocab, packs, voices })
    }

    /// The tokens Kitten 2 reads for `phonemes`: the start token, each symbol in the vocabulary (parentheses read as
    /// commas, anything else dropped), the end token, and the start token again.
    pub fn tokens(&self, phonemes: &str) -> Vec<i64> {
        let mut ids = vec![0];
        for c in phonemes.chars() {
            if let Some(id) = self.vocab.get(&c) {
                ids.push(*id);
            } else if c == '(' || c == ')' {
                if let Some(comma) = self.vocab.get(&',') {
                    ids.push(*comma);
                }
            }
        }
        ids.push(END_TOKEN);
        ids.push(0);
        ids
    }

    /// Speaks `phonemes` in `voice` and returns its audio, trimmed and faded as kittenml does: the end token's frames are
    /// cut, and the start token's too unless `keep_start`, then 5 ms fades.
    pub fn speak(&mut self, phonemes: &str, voice: &str, speed: f32, keep_start: bool) -> Result<Vec<f32>> {
        let ids = self.tokens(phonemes);
        let pack = self.packs.get(&voice.to_lowercase()).ok_or_else(|| anyhow!("no voice named {voice}"))?;
        if ids.len() <= 3 {
            return Ok(Vec::new());
        }
        let style = pack[(ids.len() - 1).min(pack.len() - 1)].clone();
        let n = ids.len();
        let outputs = self.session.run(ort::inputs![
            "input_ids" => Tensor::from_array(([1usize, n], ids))?,
            "style" => Tensor::from_array(([1usize, 256], style))?,
            "speed" => Tensor::from_array(([1usize], vec![speed]))?,
        ])?;
        let (_, audio) = outputs[0].try_extract_tensor::<f32>()?;
        let (_, durations) = outputs[1].try_extract_tensor::<i64>()?;
        let mut wave: Vec<f32> = audio.iter().map(|s| s.clamp(-1.0, 1.0)).collect();
        let frames = durations.iter().sum::<i64>().max(1) as f64;
        let per_frame = ((wave.len() as f64 / frames).round() as usize).max(1);
        let lead = if keep_start { 0 } else { (durations[0] - 1).max(0) as usize * per_frame };
        let trail = (durations[durations.len() - 1] - 1).max(0) as usize * per_frame;
        if lead + trail + per_frame < wave.len() {
            wave = wave[lead..wave.len() - trail].to_vec();
        }
        let fade = 120.min(wave.len() / 8);
        let end = wave.len();
        for i in 0..fade {
            let gain = i as f32 / (fade - 1).max(1) as f32;
            wave[i] *= gain;
            wave[end - 1 - i] *= gain;
        }
        Ok(wave)
    }

    /// Says one chunk of text the way Berang does: pieces of at most 350 phonemes, only the first keeping its start, and
    /// Kitten's 0.15 s pause after the chunk. Each piece goes to `emit` as it is made; the pause comes last, flagged.
    pub fn say(&mut self, phonemizer: &Phonemizer, text: &str, voice: &str, mut emit: impl FnMut(Vec<f32>, bool)) -> Result<()> {
        let clock = Instant::now();
        let phonemes = phonemizer.phonemes(text)?;
        self.spent.phonemes += clock.elapsed().as_secs_f64();
        for (i, piece) in pieces(&phonemes).iter().enumerate() {
            let clock = Instant::now();
            let audio = self.speak(piece, voice, 1.0, i == 0)?;
            self.spent.model += clock.elapsed().as_secs_f64();
            emit(audio, false);
        }
        emit(vec![0.0; (PAUSE_SECONDS * SAMPLE_RATE as f64) as usize], true);
        Ok(())
    }
}

/// The CPU provider with `threads` threads inside an operator and one across operators, as the Python adapter pins it.
fn session(model: &Path, threads: usize) -> ort::Result<Session> {
    let environment = ort::init().build()?;
    let mut session = Session::builder(&environment)?.with_intra_threads(threads)?.with_inter_threads(1)?;
    Ok(session.commit_from_file(model)?)
}

fn single(s: &str) -> Option<char> {
    let mut it = s.chars();
    match (it.next(), it.next()) {
        (Some(c), None) => Some(c),
        _ => None,
    }
}

/// Every `[rows, cols]` float array in a numpy `.npz`, by name.
fn read_npz(path: &Path) -> Result<HashMap<String, Vec<Vec<f32>>>> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path).with_context(|| path.display().to_string())?)?;
    let mut packs = HashMap::new();
    for i in 0..zip.len() {
        let mut file = zip.by_index(i)?;
        let Some(name) = file.name()?.strip_suffix(".npy").map(str::to_string) else { continue };
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        packs.insert(name, read_npy(&bytes)?);
    }
    Ok(packs)
}

fn read_npy(bytes: &[u8]) -> Result<Vec<Vec<f32>>> {
    if bytes.len() < 12 || &bytes[..6] != b"\x93NUMPY" {
        bail!("not a .npy file");
    }
    let (header_len, start) = if bytes[6] == 1 { (u16::from_le_bytes([bytes[8], bytes[9]]) as usize, 10) } else { (u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize, 12) };
    let header = std::str::from_utf8(&bytes[start..start + header_len])?;
    if !header.contains("'<f4'") || header.contains("True") {
        bail!("only little-endian float32 C-order arrays are read: {header}");
    }
    let shape = header.split("'shape': (").nth(1).and_then(|s| s.split(')').next()).ok_or_else(|| anyhow!("no shape in {header}"))?;
    let dims: Vec<usize> = shape.split(',').filter_map(|d| d.trim().parse().ok()).collect();
    let [rows, cols] = dims[..] else { bail!("want a 2-d array, got {dims:?}") };
    let data: Vec<f32> = bytes[start + header_len..].chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    if data.len() != rows * cols {
        bail!("{} values for a {rows}x{cols} array", data.len());
    }
    Ok(data.chunks(cols).map(<[f32]>::to_vec).collect())
}
