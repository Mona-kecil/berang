use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, anyhow, ensure};
use ort::session::Session;
use ort::value::Tensor;
use serde::Deserialize;

use super::checkpoint;
use super::dq_fold;

const STYLE_WIDTH: usize = 256;
const END_TOKEN: i64 = 10;
const MODEL_FILE: &str = "kitten_tts_2_nano_en.onnx";
const CACHED_MODEL_PREFIX: &str = ".kitten_tts_2_nano_en.f32.opt.";
const DEFAULT_VOICE: &str = "eleanor";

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
    voices_path: PathBuf,
    voice_names: HashSet<String>,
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

        let voices_path = folder.join("voices_en.npz");
        let (voice_names, default_pack) = read_voice_index_and_one(&voices_path, DEFAULT_VOICE)?;
        let default_pack = default_pack.context("Kitten's Eleanor voice is missing.")?;
        let mut packs = HashMap::with_capacity(1);
        packs.insert(DEFAULT_VOICE.to_owned(), default_pack);

        let environment = crate::onnx::environment(runtime, "Kitten")?;
        // Four intra-op threads match Apple Silicon's performance cores and avoid barrier drag on efficiency cores.
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
        let session = open_session(&environment, folder, threads)?;
        Ok(Self {
            session,
            vocab,
            voices_path,
            voice_names,
            packs,
        })
    }

    pub(super) fn has_voice(&self, voice: &str) -> bool {
        self.voice_names.contains(voice)
    }

    fn pack(&mut self, voice: &str) -> Result<&[f32]> {
        if !self.packs.contains_key(voice) {
            ensure!(
                self.voice_names.contains(voice),
                "No Kitten voice named {voice}."
            );
            let pack = read_single_pack(&self.voices_path, voice)?
                .with_context(|| format!("No Kitten voice named {voice}."))?;
            self.packs.insert(voice.to_owned(), pack);
        }
        Ok(&self.packs[voice])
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
        let style_vec = {
            let pack = self.pack(voice)?;
            let style = (n - 1).min(pack.len() / STYLE_WIDTH - 1) * STYLE_WIDTH;
            pack[style..style + STYLE_WIDTH].to_vec()
        };
        let outputs = self.session.run(ort::inputs![
            "input_ids" => Tensor::from_array(([1, n], ids))?,
            "style" => Tensor::from_array(([1, STYLE_WIDTH], style_vec))?,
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
    folder: &Path,
    threads: usize,
) -> Result<Session> {
    let source = folder.join(MODEL_FILE);
    let cached_name = format!(
        "{CACHED_MODEL_PREFIX}v2-{}.onnx",
        crate::onnx::graph_cache_key()
    );
    let cached = folder.join(&cached_name);
    if cached.is_file()
        && let Ok(session) = crate::onnx::open_preoptimized(environment, &cached, threads)
    {
        return Ok(session);
    }

    // Fold constant INT8 DequantizeLinear weights once into FP32 and cache the Level3-optimized graph atomically.
    if let Ok(raw) = fs::read(&source)
        && let Ok(Some(folded)) = dq_fold::fold_dequantize_linear(&raw)
    {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let tmp = folder.join(format!("{cached_name}.{}.{stamp}.tmp", std::process::id()));
        if let Ok(session) = crate::onnx::optimize_from_memory(environment, &folded, &tmp, threads)
        {
            if fs::rename(&tmp, &cached).is_err() {
                let _ = fs::remove_file(&tmp);
            } else {
                remove_other_cached_models(folder, &cached_name);
            }
            return Ok(session);
        }
        let _ = fs::remove_file(&tmp);
    }

    Ok(crate::onnx::open(environment, &source, threads)?)
}

/// Deletes optimized graphs saved for an earlier ONNX Runtime, CPU, or fold.
fn remove_other_cached_models(folder: &Path, keep: &str) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if name != keep && name.starts_with(CACHED_MODEL_PREFIX) && name.ends_with(".onnx") {
            let _ = fs::remove_file(entry.path());
        }
    }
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

fn read_voice_index_and_one(
    path: &Path,
    voice: &str,
) -> Result<(HashSet<String>, Option<Vec<f32>>)> {
    let mut zip = zip::ZipArchive::new(File::open(path)?)?;
    let mut names = HashSet::with_capacity(zip.len());
    for i in 0..zip.len() {
        if let Some(Ok(entry)) = zip.name_for_index(i)
            && let Some(name) = entry.strip_suffix(".npy")
        {
            names.insert(name.to_owned());
        }
    }
    let pack = read_pack_from_zip(&mut zip, voice)?;
    Ok((names, pack))
}

fn read_single_pack(path: &Path, voice: &str) -> Result<Option<Vec<f32>>> {
    let mut zip = zip::ZipArchive::new(File::open(path)?)?;
    read_pack_from_zip(&mut zip, voice)
}

fn read_pack_from_zip(zip: &mut zip::ZipArchive<File>, voice: &str) -> Result<Option<Vec<f32>>> {
    let entry_name = format!("{voice}.npy");
    let mut file = match zip.by_name(&entry_name) {
        Ok(file) => file,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(err) => return Err(err.into()),
    };
    let mut bytes = Vec::with_capacity(file.size() as usize);
    file.read_to_end(&mut bytes)?;
    Ok(Some(read_npy(&bytes)?))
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
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_cached_graph_replaces_the_ones_for_another_runtime_or_cpu() {
        let dir = tempfile::tempdir().unwrap();
        let keep = format!("{CACHED_MODEL_PREFIX}v2-aaaa.onnx");
        for name in [
            keep.as_str(),
            &format!("{CACHED_MODEL_PREFIX}v2-bbbb.onnx"),
            &format!("{CACHED_MODEL_PREFIX}v1.onnx"),
            &format!("{keep}.1.2.tmp"),
            MODEL_FILE,
        ] {
            fs::write(dir.path().join(name), b"x").unwrap();
        }
        remove_other_cached_models(dir.path(), &keep);
        let mut left: Vec<String> = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        let mut expected = vec![
            keep.clone(),
            format!("{keep}.1.2.tmp"),
            MODEL_FILE.to_owned(),
        ];
        expected.sort();
        assert_eq!(left, expected);
    }
}
