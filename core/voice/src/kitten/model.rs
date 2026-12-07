use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use anyhow::{Context, Result, anyhow, ensure};
use ort::session::Session;
use ort::value::Tensor;
use serde::Deserialize;

use super::checkpoint;

const STYLE_WIDTH: usize = 256;
const END_TOKEN: i64 = 10;
const MODEL_FILE: &str = "kitten_tts_2_nano_en.onnx";

#[derive(Deserialize)]
struct VoiceEntry {
    key: String,
}

#[derive(Deserialize)]
struct Listing {
    voices: HashMap<String, Vec<VoiceEntry>>,
}

pub fn voices(root: &Path) -> Result<Vec<String>> {
    let listing: Listing =
        serde_json::from_slice(&fs::read(checkpoint(root).join("config.json"))?)?;
    Ok(listing
        .voices
        .get("en")
        .into_iter()
        .flatten()
        .map(|entry| entry.key.clone())
        .collect())
}

pub(super) struct Model {
    session: Session,
    vocab: HashMap<char, i64>,
    packs: HashMap<String, Vec<f32>>,
}

impl Model {
    pub(super) fn load(folder: &Path, runtime: Option<&Path>) -> Result<Self> {
        let table: HashMap<String, i64> =
            serde_json::from_slice(&fs::read(folder.join("vocab.json"))?)?;
        let vocab = table
            .into_iter()
            .filter_map(|(symbol, id)| {
                let mut chars = symbol.chars();
                match (chars.next(), chars.next()) {
                    (Some(c), None) => Some((c, id)),
                    _ => None,
                }
            })
            .collect();
        let packs = read_packs(&folder.join("voices_en.npz"))?;
        ensure!(
            packs.contains_key("eleanor"),
            "Kitten's Eleanor voice is missing."
        );

        let override_path = std::env::var_os("ORT_DYLIB_PATH").filter(|path| !path.is_empty());
        let library_name = format!(
            "{}onnxruntime{}",
            std::env::consts::DLL_PREFIX,
            std::env::consts::DLL_SUFFIX
        );
        let runtime = runtime
            .or(override_path.as_deref().map(Path::new))
            .unwrap_or(Path::new(&library_name));
        let environment = ort::init_from(runtime)
            .with_context(|| {
                format!(
                    "Kitten couldn't load ONNX Runtime at {}.",
                    runtime.display()
                )
            })?
            .build()?;
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
        let session = open_session(&environment, &folder.join(MODEL_FILE), threads)?;
        Ok(Self {
            session,
            vocab,
            packs,
        })
    }

    pub(super) fn has_voice(&self, voice: &str) -> bool {
        self.packs.contains_key(voice)
    }

    pub(super) fn speak(
        &mut self,
        phonemes: &str,
        voice: &str,
        keep_start: bool,
    ) -> Result<Vec<f32>> {
        let mut ids = vec![0];
        ids.extend(phonemes.chars().filter_map(|c| {
            self.vocab
                .get(&match c {
                    '(' | ')' => ',',
                    _ => c,
                })
                .copied()
        }));
        if ids.len() == 1 {
            return Ok(Vec::new());
        }
        ids.extend([END_TOKEN, 0]);
        let n = ids.len();
        let pack = self
            .packs
            .get(voice)
            .with_context(|| format!("No Kitten voice named {voice}."))?;
        let style = (n - 1).min(pack.len() / STYLE_WIDTH - 1) * STYLE_WIDTH;
        let outputs = self.session.run(ort::inputs![
            "input_ids" => Tensor::from_array(([1, n], ids))?,
            "style" => Tensor::from_array(([1, STYLE_WIDTH], pack[style..style + STYLE_WIDTH].to_vec()))?,
            "speed" => Tensor::from_array(([1usize], vec![1.0f32]))?,
        ])?;
        let (_, audio) = outputs[0].try_extract_tensor::<f32>()?;
        let (_, durations) = outputs[1].try_extract_tensor::<i64>()?;
        ensure!(
            durations.len() == n && durations.iter().all(|&d| d >= 0),
            "Kitten returned invalid durations."
        );
        Ok(trim_and_fade(audio, durations, keep_start))
    }
}

fn open_session(
    environment: &ort::environment::Environment,
    path: &Path,
    threads: usize,
) -> ort::Result<Session> {
    Session::builder(environment)?
        .with_intra_threads(threads)?
        .with_intra_op_spinning(false)?
        .with_inter_threads(1)?
        .commit_from_file(path)
}

fn trim_and_fade(audio: &[f32], durations: &[i64], keep_start: bool) -> Vec<f32> {
    let frames = durations.iter().map(|&d| d as f64).sum::<f64>().max(1.0);
    let per_frame = ((audio.len() as f64 / frames).round() as usize).max(1);
    let lead = if keep_start {
        0
    } else {
        (durations[0] - 1).max(0) as usize
    };
    let trail = (durations[durations.len() - 1] - 1).max(0) as usize;
    let start = lead.saturating_mul(per_frame);
    let end = audio.len().saturating_sub(trail.saturating_mul(per_frame));
    let audio = if start.saturating_add(per_frame) < end {
        &audio[start..end]
    } else {
        audio
    };
    let mut wave: Vec<_> = audio.iter().map(|s| s.clamp(-1.0, 1.0)).collect();
    let fade = 120.min(wave.len() / 8);
    let end = wave.len();
    for i in 0..fade {
        let gain = i as f32 / (fade - 1).max(1) as f32;
        wave[i] *= gain;
        wave[end - 1 - i] *= gain;
    }
    wave
}

fn read_packs(path: &Path) -> Result<HashMap<String, Vec<f32>>> {
    let mut zip = zip::ZipArchive::new(File::open(path)?)?;
    let mut packs = HashMap::new();
    for i in 0..zip.len() {
        let mut file = zip.by_index(i)?;
        let Some(name) = file.name()?.strip_suffix(".npy").map(str::to_owned) else {
            continue;
        };
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        packs.insert(name, read_npy(&bytes)?);
    }
    Ok(packs)
}

fn read_npy(bytes: &[u8]) -> Result<Vec<f32>> {
    ensure!(
        bytes.starts_with(b"\x93NUMPY") && bytes.len() >= 12,
        "Invalid NumPy voice pack."
    );
    let (header_len, start): (usize, usize) = match bytes[6] {
        1 => (u16::from_le_bytes(bytes[8..10].try_into()?) as usize, 10),
        2 | 3 => (u32::from_le_bytes(bytes[8..12].try_into()?) as usize, 12),
        _ => return Err(anyhow!("Unsupported NumPy voice pack version.")),
    };
    let end = start
        .checked_add(header_len)
        .context("Invalid NumPy header length.")?;
    let header = std::str::from_utf8(bytes.get(start..end).context("Truncated NumPy header.")?)?;
    ensure!(
        header.contains("'<f4'") && !header.contains("True"),
        "Expected little-endian float32 voice styles in C order."
    );
    let shape = header
        .split_once("'shape': (")
        .and_then(|(_, tail)| tail.split_once(')'))
        .map(|(shape, _)| shape)
        .context("Missing NumPy voice pack shape.")?;
    let dims = shape
        .trim_end_matches(',')
        .split(',')
        .map(|dim| dim.trim().parse::<usize>())
        .collect::<Result<Vec<_>, _>>()?;
    let &[rows, STYLE_WIDTH] = dims.as_slice() else {
        return Err(anyhow!("Invalid NumPy voice pack shape."));
    };
    let data = &bytes[end..];
    ensure!(
        rows > 0 && rows.checked_mul(STYLE_WIDTH * 4) == Some(data.len()),
        "Invalid NumPy voice pack length."
    );
    Ok(data
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect())
}
