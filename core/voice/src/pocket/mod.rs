//! Kyutai's Pocket TTS 100M (CC BY 4.0), using the INT8 ONNX export and the original voice prompts.
//! The autoregressive loop follows PocketTTS.cpp: condition FlowLM on the voice and text, then
//! sample one latent frame at a time and feed batches of frames through the streaming Mimi decoder.

mod install;
mod state;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::sync_channel;
use std::thread;

use anyhow::{Context, Result, ensure};
use ort::session::Session;
use ort::value::{DynValue, Tensor, TensorRef};
use rand_distr::{Distribution, StandardNormal};
use safetensors::{Dtype, SafeTensors};
use sentencepiece_rs::SentencePieceProcessor;

use crate::onnx;
use state::StatefulSession;

pub use install::{download_size, install, is_installed, voices};

pub const SAMPLE_RATE: usize = 24_000;
const LATENT: usize = 32;
const EMBEDDING: usize = 1024;
const SAMPLES_PER_FRAME: usize = SAMPLE_RATE * 8 / 100;
const CONTEXT: usize = 1000;
const TEXT_TOKENS: usize = 64;
const FIRST_FRAMES: usize = 3;
const DECODE_FRAMES: usize = 8;

pub struct Pocket {
    folder: PathBuf,
    tokenizer: SentencePieceProcessor,
    flow_lm: FlowLm,
    decoder: StatefulSession,
}

struct FlowLm {
    text: Session,
    main: StatefulSession,
    flow: Session,
    voice: String,
    voice_frames: usize,
    voice_state: Vec<DynValue>,
    empty_sequence: Tensor<f32>,
    empty_text: Tensor<f32>,
    flow_start: Tensor<f32>,
    flow_end: Tensor<f32>,
}

impl Pocket {
    pub fn load(root: &Path, runtime: Option<&Path>) -> Result<Self> {
        ensure!(is_installed(root), "Download Pocket before reading.");
        let folder = install::folder(root);
        let environment = onnx::environment(runtime, "Pocket")?;
        let threads = thread::available_parallelism().map_or(1, |n| n.get());
        let open = |name, threads| {
            onnx::open(&environment, &folder.join(name), threads)
                .with_context(|| format!("Pocket couldn't open {name}."))
        };
        let mut model = Self {
            tokenizer: SentencePieceProcessor::open(folder.join("tokenizer.model"))?,
            flow_lm: FlowLm {
                text: open("text_conditioner.onnx", 1)?,
                main: StatefulSession::new(open("flow_lm_main_int8.onnx", threads.min(3))?, 2, 2)?,
                flow: open("flow_lm_flow_int8.onnx", 1)?,
                voice: String::new(),
                voice_frames: 0,
                voice_state: Vec::new(),
                empty_sequence: Tensor::from_array(([1, 0, LATENT], Vec::new()))?,
                empty_text: Tensor::from_array(([1, 0, EMBEDDING], Vec::new()))?,
                flow_start: Tensor::from_array(([1, 1], vec![0.0]))?,
                flow_end: Tensor::from_array(([1, 1], vec![1.0]))?,
            },
            decoder: StatefulSession::new(open("mimi_decoder_int8.onnx", threads.min(2))?, 1, 1)?,
            folder,
        };
        model.set_voice("alba")?;
        Ok(model)
    }

    pub fn set_voice(&mut self, name: &str) -> Result<()> {
        if name == self.flow_lm.voice {
            return Ok(());
        }
        ensure!(
            install::voice_names().any(|voice| voice == name),
            "Pocket doesn't have a voice named {name}."
        );
        let file = self
            .folder
            .join("embeddings")
            .join(format!("{name}.safetensors"));
        let (frames, embedding) = read_embedding(&fs::read(file)?)?;
        let (_, state) = self.flow_lm.main.run(
            [(&self.flow_lm.empty_sequence).into(), (&embedding).into()],
            None,
        )?;
        self.flow_lm.voice_frames = frames;
        self.flow_lm.voice_state = state;
        name.clone_into(&mut self.flow_lm.voice);
        Ok(())
    }

    /// Streams mono 24 kHz PCM. Returning false from the sink ends this utterance.
    pub fn speak(&mut self, text: &str, mut sink: impl FnMut(Vec<f32>) -> bool) -> Result<()> {
        let (text, tail) = prepare_text(text);
        if text.is_empty() {
            return Ok(());
        }
        let tokens = self.tokenizer.encode_to_ids(&text)?;
        let mut rest = tokens.as_slice();
        while !rest.is_empty() {
            let end = if rest.len() <= TEXT_TOKENS {
                rest.len()
            } else {
                // SentencePiece puts a space marker on the first piece of a word.
                (1..=TEXT_TOKENS)
                    .rev()
                    .find(|&i| {
                        self.tokenizer
                            .id_to_piece(rest[i])
                            .is_ok_and(|piece| piece.starts_with('▁'))
                    })
                    .unwrap_or(TEXT_TOKENS)
            };
            if !self.speak_segment(&rest[..end], tail, &mut sink)? {
                break;
            }
            rest = &rest[end..];
        }
        Ok(())
    }

    /// Implements PocketStream.tla. Closing this utterance's receiver drops queued frames
    /// and releases the producer before either session can be used for the next utterance.
    fn speak_segment(
        &mut self,
        tokens: &[usize],
        tail_frames: usize,
        sink: &mut impl FnMut(Vec<f32>) -> bool,
    ) -> Result<bool> {
        let flow = &mut self.flow_lm;
        let decoder = &mut self.decoder;
        thread::scope(|scope| {
            let (send, receive) = sync_channel(1);
            let generate = scope.spawn(move || {
                flow.generate(tokens, tail_frames, |frames| send.send(frames).is_ok())
            });
            let decoded = decode(decoder, receive, sink);
            let generated = generate
                .join()
                .map_err(|_| anyhow::anyhow!("Pocket's audio generation stopped."))?;
            let complete = decoded?;
            generated?;
            Ok(complete)
        })
    }
}

impl FlowLm {
    fn generate(
        &mut self,
        tokens: &[usize],
        tail_frames: usize,
        mut send: impl FnMut(Vec<f32>) -> bool,
    ) -> Result<()> {
        let ids: Vec<_> = tokens.iter().map(|&id| id as i64).collect();
        let ids = Tensor::from_array(([1, ids.len()], ids))?;
        let text = self
            .text
            .run(ort::inputs![ids])?
            .remove("embeddings")
            .context("Missing Pocket text embedding.")?;
        let (_, mut state) = self.main.run(
            [(&self.empty_sequence).into(), (&text).into()],
            Some(&self.voice_state),
        )?;

        let mut rng = rand::rng();
        let mut previous = [f32::NAN; LATENT];
        let mut frames = Vec::with_capacity(DECODE_FRAMES * LATENT);
        let mut chunk = FIRST_FRAMES * LATENT;
        let limit = CONTEXT - self.voice_frames - tokens.len();
        let mut stop = limit;
        for index in 0..limit {
            let latent = TensorRef::from_array_view(([1, 1, LATENT], previous.as_slice()))?;
            let (output, next) = self
                .main
                .run([latent.into(), (&self.empty_text).into()], Some(&state))?;
            state = next;
            let (_, eos) = output[1].try_extract_tensor::<f32>()?;
            if eos[0] > -4.0 {
                stop = stop.min(index + tail_frames);
            }
            if index >= stop {
                break;
            }
            // One Euler step from t=0 to t=1, with Pocket's default temperature.
            for value in &mut previous {
                let noise: f32 = StandardNormal.sample(&mut rng);
                *value = noise * 0.7_f32.sqrt();
            }
            let noise = TensorRef::from_array_view(([1, LATENT], previous.as_slice()))?;
            let output = self.flow.run(ort::inputs![
                &output[0],
                &self.flow_start,
                &self.flow_end,
                noise
            ])?;
            let (_, delta) = output[0].try_extract_tensor::<f32>()?;
            for (value, step) in previous.iter_mut().zip(delta) {
                *value += step;
            }
            frames.extend_from_slice(&previous);
            if frames.len() == chunk {
                if !send(std::mem::replace(
                    &mut frames,
                    Vec::with_capacity(DECODE_FRAMES * LATENT),
                )) {
                    return Ok(());
                }
                chunk = DECODE_FRAMES * LATENT;
            }
        }
        if !frames.is_empty() {
            send(frames);
        }
        Ok(())
    }
}

fn decode(
    decoder: &mut StatefulSession,
    receive: impl IntoIterator<Item = Vec<f32>>,
    sink: &mut impl FnMut(Vec<f32>) -> bool,
) -> Result<bool> {
    let mut state = None;
    for frames in receive {
        let count = frames.len() / LATENT;
        let input = TensorRef::from_array_view(([1, count, LATENT], frames.as_slice()))?;
        let (output, next) = decoder.run([input.into()], state.as_deref())?;
        state = Some(next);
        let (_, audio) = output[0].try_extract_tensor::<f32>()?;
        ensure!(
            audio.len() == count * SAMPLES_PER_FRAME && audio.iter().all(|x| x.is_finite()),
            "Pocket produced invalid audio."
        );
        if !sink(audio.to_vec()) {
            return Ok(false);
        }
    }
    Ok(true)
}

fn read_embedding(bytes: &[u8]) -> Result<(usize, Tensor<f32>)> {
    let tensors = SafeTensors::deserialize(bytes)?;
    let prompt = tensors.tensor("audio_prompt")?;
    let [1, frames, EMBEDDING] = prompt.shape() else {
        anyhow::bail!("Pocket's voice embedding has the wrong shape.");
    };
    ensure!(
        prompt.dtype() == Dtype::F32 && (1..CONTEXT - TEXT_TOKENS).contains(frames),
        "Pocket's voice embedding is invalid."
    );
    let data: Vec<_> = prompt
        .data()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|bytes| f32::from_le_bytes(*bytes))
        .collect();
    ensure!(
        data.iter().all(|x| x.is_finite()),
        "Pocket's voice embedding contains invalid values."
    );
    Ok((
        *frames,
        Tensor::from_array(([1, *frames, EMBEDDING], data))?,
    ))
}

fn prepare_text(text: &str) -> (String, usize) {
    let cleaned = text.replace(['"', '“', '”', '`'], "");
    let text = cleaned.trim_matches(|c: char| c.is_whitespace() || matches!(c, '\'' | '‘' | '’'));
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return (String::new(), 0);
    };
    let mut prepared: String = first.to_uppercase().collect();
    prepared.push_str(chars.as_str());
    if text.ends_with(char::is_alphanumeric) {
        prepared.push('.');
    }
    if text.split_whitespace().count() < 5 {
        (format!("        {prepared}"), 5)
    } else {
        (prepared, 3)
    }
}
