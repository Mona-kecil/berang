//! The small BART that spells out words Misaki's lexicons lack, as `mlx-audio-swift`'s `EnglishFallbackNetwork` does.
//!
//! One encoder layer and one decoder layer at 128 dimensions, run greedily on the CPU with plain `f32` loops. A word
//! takes well under a millisecond, and the weights are 3 MB.

use anyhow::{Context, Result, anyhow};
use misaki_rs::Fallback;
use misaki_rs::fallback::FallbackError;
use safetensors::SafeTensors;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;
use unicode_normalization::UnicodeNormalization;

const UNKNOWN: usize = 3;
const MAX_LENGTH: usize = 50;

#[derive(Deserialize)]
struct Config {
    d_model: usize,
    encoder_layers: usize,
    decoder_layers: usize,
    encoder_attention_heads: usize,
    decoder_attention_heads: usize,
    bos_token_id: usize,
    eos_token_id: usize,
    grapheme_chars: String,
    phoneme_chars: String,
}

/// A row-major matrix.
struct Matrix {
    rows: usize,
    cols: usize,
    data: Vec<f32>,
}

impl Matrix {
    fn row(&self, i: usize) -> &[f32] {
        &self.data[i * self.cols..(i + 1) * self.cols]
    }
}

struct Linear {
    weight: Matrix,
    bias: Option<Vec<f32>>,
}

impl Linear {
    /// `x` is `[n, in]`; the result is `[n, out]`.
    fn apply(&self, x: &Matrix) -> Matrix {
        let (out, inn) = (self.weight.rows, self.weight.cols);
        let mut data = vec![0.0; x.rows * out];
        for r in 0..x.rows {
            let xr = x.row(r);
            for o in 0..out {
                let w = self.weight.row(o);
                let mut sum = self.bias.as_ref().map_or(0.0, |b| b[o]);
                for k in 0..inn {
                    sum += xr[k] * w[k];
                }
                data[r * out + o] = sum;
            }
        }
        Matrix {
            rows: x.rows,
            cols: out,
            data,
        }
    }
}

struct LayerNorm {
    weight: Vec<f32>,
    bias: Vec<f32>,
}

impl LayerNorm {
    fn apply(&self, x: &Matrix) -> Matrix {
        let mut data = Vec::with_capacity(x.data.len());
        for r in 0..x.rows {
            let row = x.row(r);
            let mean = row.iter().sum::<f32>() / row.len() as f32;
            let var = row.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / row.len() as f32;
            let inv = 1.0 / (var + 1e-5).sqrt();
            data.extend(
                row.iter()
                    .enumerate()
                    .map(|(i, v)| (v - mean) * inv * self.weight[i] + self.bias[i]),
            );
        }
        Matrix {
            rows: x.rows,
            cols: x.cols,
            data,
        }
    }
}

struct Attention {
    heads: usize,
    q: Linear,
    k: Linear,
    v: Linear,
    out: Linear,
}

impl Attention {
    /// `query` is `[n, d]` and `memory` is `[m, d]`. No mask: the decoder only reads its last position, which sees every
    /// earlier one either way.
    fn apply(&self, query: &Matrix, memory: &Matrix) -> Matrix {
        let d = query.cols;
        let head = d / self.heads;
        let (q, k, v) = (
            self.q.apply(query),
            self.k.apply(memory),
            self.v.apply(memory),
        );
        let scale = 1.0 / (head as f32).sqrt();
        let mut context = vec![0.0; query.rows * d];
        for h in 0..self.heads {
            let span = h * head..(h + 1) * head;
            for i in 0..query.rows {
                let qi = &q.row(i)[span.clone()];
                let mut scores: Vec<f32> = (0..memory.rows)
                    .map(|j| {
                        qi.iter()
                            .zip(&k.row(j)[span.clone()])
                            .map(|(a, b)| a * b)
                            .sum::<f32>()
                            * scale
                    })
                    .collect();
                let top = scores.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
                let mut total = 0.0;
                for s in scores.iter_mut() {
                    *s = (*s - top).exp();
                    total += *s;
                }
                for (j, s) in scores.iter().enumerate() {
                    let weight = s / total;
                    for (c, vj) in v.row(j)[span.clone()].iter().enumerate() {
                        context[i * d + h * head + c] += weight * vj;
                    }
                }
            }
        }
        self.out.apply(&Matrix {
            rows: query.rows,
            cols: d,
            data: context,
        })
    }
}

fn add(a: &Matrix, b: &Matrix) -> Matrix {
    Matrix {
        rows: a.rows,
        cols: a.cols,
        data: a.data.iter().zip(&b.data).map(|(x, y)| x + y).collect(),
    }
}

fn gelu(x: &mut Matrix) {
    for v in x.data.iter_mut() {
        *v = *v * 0.5 * (1.0 + libm::erff(*v / std::f32::consts::SQRT_2));
    }
}

struct Feed {
    fc1: Linear,
    fc2: Linear,
}

impl Feed {
    fn apply(&self, x: &Matrix) -> Matrix {
        let mut hidden = self.fc1.apply(x);
        gelu(&mut hidden);
        self.fc2.apply(&hidden)
    }
}

struct EncoderLayer {
    attn: Attention,
    attn_norm: LayerNorm,
    feed: Feed,
    feed_norm: LayerNorm,
}

struct DecoderLayer {
    attn: Attention,
    attn_norm: LayerNorm,
    cross: Attention,
    cross_norm: LayerNorm,
    feed: Feed,
    feed_norm: LayerNorm,
}

pub struct Bart {
    config: Config,
    shared: Matrix,
    encoder_positions: Matrix,
    decoder_positions: Matrix,
    encoder_embedding_norm: LayerNorm,
    decoder_embedding_norm: LayerNorm,
    encoder: Vec<EncoderLayer>,
    decoder: Vec<DecoderLayer>,
    logit_bias: Vec<f32>,
    grapheme_to_token: HashMap<char, usize>,
    phonemes: Vec<char>,
}

struct Weights<'a>(SafeTensors<'a>);

impl Weights<'_> {
    fn vec(&self, name: &str) -> Result<Vec<f32>> {
        let t = self
            .0
            .tensor(name)
            .with_context(|| format!("BART weight {name}"))?;
        Ok(t.data()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect())
    }
    fn matrix(&self, name: &str) -> Result<Matrix> {
        let t = self
            .0
            .tensor(name)
            .with_context(|| format!("BART weight {name}"))?;
        let shape = t.shape();
        let data = self.vec(name)?;
        match shape {
            [rows, cols] => Ok(Matrix {
                rows: *rows,
                cols: *cols,
                data,
            }),
            [cols] => Ok(Matrix {
                rows: 1,
                cols: *cols,
                data,
            }),
            other => Err(anyhow!("BART weight {name} has shape {other:?}")),
        }
    }
    fn linear(&self, prefix: &str) -> Result<Linear> {
        Ok(Linear {
            weight: self.matrix(&format!("{prefix}.weight"))?,
            bias: Some(self.vec(&format!("{prefix}.bias"))?),
        })
    }
    fn norm(&self, prefix: &str) -> Result<LayerNorm> {
        Ok(LayerNorm {
            weight: self.vec(&format!("{prefix}.weight"))?,
            bias: self.vec(&format!("{prefix}.bias"))?,
        })
    }
    fn attention(&self, prefix: &str, heads: usize) -> Result<Attention> {
        Ok(Attention {
            heads,
            q: self.linear(&format!("{prefix}.q_proj"))?,
            k: self.linear(&format!("{prefix}.k_proj"))?,
            v: self.linear(&format!("{prefix}.v_proj"))?,
            out: self.linear(&format!("{prefix}.out_proj"))?,
        })
    }
    fn feed(&self, prefix: &str) -> Result<Feed> {
        Ok(Feed {
            fc1: self.linear(&format!("{prefix}.fc1"))?,
            fc2: self.linear(&format!("{prefix}.fc2"))?,
        })
    }
}

impl Bart {
    /// Loads `us_bart_config.json` and `us_bart.safetensors` from `dir`.
    pub fn load(dir: &Path) -> Result<Self> {
        let config: Config = serde_json::from_slice(
            &std::fs::read(dir.join("us_bart_config.json")).context("us_bart_config.json")?,
        )?;
        let bytes =
            std::fs::read(dir.join("us_bart.safetensors")).context("us_bart.safetensors")?;
        let w = Weights(SafeTensors::deserialize(&bytes)?);
        let encoder = (0..config.encoder_layers)
            .map(|i| {
                let p = format!("model.encoder.layers.{i}");
                Ok(EncoderLayer {
                    attn: w.attention(&format!("{p}.self_attn"), config.encoder_attention_heads)?,
                    attn_norm: w.norm(&format!("{p}.self_attn_layer_norm"))?,
                    feed: w.feed(&p)?,
                    feed_norm: w.norm(&format!("{p}.final_layer_norm"))?,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let decoder = (0..config.decoder_layers)
            .map(|i| {
                let p = format!("model.decoder.layers.{i}");
                Ok(DecoderLayer {
                    attn: w.attention(&format!("{p}.self_attn"), config.decoder_attention_heads)?,
                    attn_norm: w.norm(&format!("{p}.self_attn_layer_norm"))?,
                    cross: w
                        .attention(&format!("{p}.encoder_attn"), config.decoder_attention_heads)?,
                    cross_norm: w.norm(&format!("{p}.encoder_attn_layer_norm"))?,
                    feed: w.feed(&p)?,
                    feed_norm: w.norm(&format!("{p}.final_layer_norm"))?,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        // The grapheme table starts with four placeholder underscores: the last one's index wins, as in the Swift port.
        let grapheme_to_token = config
            .grapheme_chars
            .chars()
            .enumerate()
            .map(|(i, c)| (c, i))
            .collect();
        let phonemes = config.phoneme_chars.chars().collect();
        Ok(Bart {
            shared: w.matrix("model.shared.weight")?,
            encoder_positions: w.matrix("model.encoder.embed_positions.weight")?,
            decoder_positions: w.matrix("model.decoder.embed_positions.weight")?,
            encoder_embedding_norm: w.norm("model.encoder.layernorm_embedding")?,
            decoder_embedding_norm: w.norm("model.decoder.layernorm_embedding")?,
            encoder,
            decoder,
            logit_bias: w.vec("final_logits_bias")?,
            grapheme_to_token,
            phonemes,
            config,
        })
    }

    fn embed(&self, ids: &[usize], positions: &Matrix, norm: &LayerNorm) -> Matrix {
        let d = self.config.d_model;
        let mut data = Vec::with_capacity(ids.len() * d);
        for (i, id) in ids.iter().enumerate() {
            // Positions start at 2, as BART's learned table does. A word long enough to run off the table reuses its
            // last row, which the Swift port would read out of range.
            let pos = positions.row((i + 2).min(positions.rows - 1));
            data.extend(self.shared.row(*id).iter().zip(pos).map(|(a, b)| a + b));
        }
        norm.apply(&Matrix {
            rows: ids.len(),
            cols: d,
            data,
        })
    }

    fn encode(&self, ids: &[usize]) -> Matrix {
        let mut x = self.embed(ids, &self.encoder_positions, &self.encoder_embedding_norm);
        for layer in &self.encoder {
            let attended = layer.attn.apply(&x, &x);
            x = layer.attn_norm.apply(&add(&x, &attended));
            let fed = layer.feed.apply(&x);
            x = layer.feed_norm.apply(&add(&x, &fed));
        }
        x
    }

    /// The scores for the token after `ids`.
    fn next_logits(&self, ids: &[usize], memory: &Matrix) -> Vec<f32> {
        let mut x = self.embed(ids, &self.decoder_positions, &self.decoder_embedding_norm);
        for layer in &self.decoder {
            let attended = layer.attn.apply(&x, &x);
            x = layer.attn_norm.apply(&add(&x, &attended));
            let crossed = layer.cross.apply(&x, memory);
            x = layer.cross_norm.apply(&add(&x, &crossed));
            let fed = layer.feed.apply(&x);
            x = layer.feed_norm.apply(&add(&x, &fed));
        }
        let last = x.row(x.rows - 1);
        (0..self.shared.rows)
            .map(|t| {
                last.iter()
                    .zip(self.shared.row(t))
                    .map(|(a, b)| a * b)
                    .sum::<f32>()
                    + self.logit_bias[t]
            })
            .collect()
    }

    /// The phonemes for one word, spelled out greedily.
    pub fn spell(&self, word: &str) -> String {
        let mut ids = vec![self.config.bos_token_id];
        let max_graphemes = self.encoder_positions.rows.saturating_sub(4);
        for c in word
            .nfd()
            .filter(|c| !is_combining_mark(*c))
            .take(max_graphemes)
        {
            ids.push(self.grapheme_to_token.get(&c).copied().unwrap_or(UNKNOWN));
        }
        ids.push(self.config.eos_token_id);
        let memory = self.encode(&ids);
        let mut decoded = vec![self.config.bos_token_id];
        let mut out = String::new();
        for _ in 0..MAX_LENGTH - 1 {
            let logits = self.next_logits(&decoded, &memory);
            let next = logits
                .iter()
                .enumerate()
                .fold((0, f32::NEG_INFINITY), |best, (i, v)| {
                    if *v > best.1 { (i, *v) } else { best }
                })
                .0;
            if next == self.config.eos_token_id {
                break;
            }
            if next > UNKNOWN
                && let Some(p) = self.phonemes.get(next)
            {
                out.push(*p);
            }
            decoded.push(next);
        }
        out
    }
}

/// Combining marks, which Foundation's diacritic-insensitive folding drops.
fn is_combining_mark(c: char) -> bool {
    matches!(c as u32, 0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F)
}

impl Fallback for Bart {
    fn phonemize(&self, word: &str) -> Result<String, FallbackError> {
        Ok(self.spell(word))
    }
}

/// Defers loading `us_bart.safetensors` until an out-of-vocabulary word actually needs the neural fallback.
pub struct LazyBart {
    dir: std::path::PathBuf,
    inner: std::sync::OnceLock<Result<Bart, String>>,
}

impl LazyBart {
    pub fn new(dir: &Path) -> Result<Self> {
        anyhow::ensure!(
            dir.join("us_bart_config.json").is_file() && dir.join("us_bart.safetensors").is_file(),
            "Kitten's BART fallback files are missing."
        );
        Ok(Self {
            dir: dir.to_path_buf(),
            inner: std::sync::OnceLock::new(),
        })
    }
}

impl Fallback for LazyBart {
    fn phonemize(&self, word: &str) -> Result<String, FallbackError> {
        let bart = self
            .inner
            .get_or_init(|| Bart::load(&self.dir).map_err(|e| format!("{e:#}")));
        match bart {
            Ok(bart) => Ok(bart.spell(word)),
            Err(err) => Err(FallbackError::Espeak {
                word: word.to_owned(),
                error: err.clone(),
            }),
        }
    }
}
