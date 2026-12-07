use std::sync::Mutex;

use anyhow::{Context as _, Result};
use audio_stretch::Stretch;
use rubato::{FftFixedIn, Resampler};

use super::{Source, VOICE_RATE};

const STEP: usize = 480;

#[derive(Clone, Copy)]
pub(super) struct Frame {
    pub(super) sample: f32,
    pub(super) voice_end: f64,
}

pub(super) struct Signal {
    stretch: Option<Stretch>,
    resampler: Option<FftFixedIn<f32>>,
    input: Vec<f32>,
    mono: [f32; STEP],
    frames: Vec<Frame>,
    speed: f64,
    start: f64,
    seek: usize,
    input_offset: usize,
    output_offset: usize,
    resample_delay: usize,
    submitted: u64,
    voice_per_frame: f64,
}

impl Signal {
    pub(super) fn new(device_rate: u32, speed: f32, start: f64) -> Result<Self> {
        let stretch = (speed != 1.0).then(|| {
            let mut stretch = Stretch::with_seed(1);
            stretch.preset_default(1, VOICE_RATE as f32, false);
            stretch
        });
        let seek = stretch
            .as_ref()
            .map_or(0, |stretch| stretch.output_seek_length(speed));
        let resampler = (device_rate != VOICE_RATE)
            .then(|| FftFixedIn::<f32>::new(VOICE_RATE as usize, device_rate as usize, STEP, 2, 1))
            .transpose()
            .context("The audio device's sample rate isn't supported")?;
        let resample_delay = resampler.as_ref().map_or(0, Resampler::output_delay);
        Ok(Self {
            stretch,
            resampler,
            input: Vec::new(),
            mono: [0.0; STEP],
            frames: Vec::new(),
            speed: f64::from(speed),
            start,
            seek,
            input_offset: 0,
            output_offset: 0,
            resample_delay,
            submitted: 0,
            voice_per_frame: f64::from(VOICE_RATE) * f64::from(speed) / f64::from(device_rate),
        })
    }

    pub(super) fn render(&mut self, source: &Mutex<Source>) -> Result<&[Frame]> {
        self.frames.clear();
        let mut end = source.lock().unwrap().end() as f64;
        let mut voice = self.start + self.submitted as f64 * self.voice_per_frame;
        while self.frames.is_empty() && voice < end {
            if self.seek != 0 {
                if !source
                    .lock()
                    .unwrap()
                    .read(self.start as u64, self.seek, &mut self.input)
                {
                    break;
                }
                self.stretch
                    .as_mut()
                    .unwrap()
                    .output_seek(&[&self.input][..], self.seek);
                self.input_offset = self.seek;
                self.seek = 0;
            }

            let next = self.output_offset + STEP;
            // Subtract rounded absolute positions so rounding at fractional speeds can't accumulate.
            let count = (next as f64 * self.speed).round() as usize
                - (self.output_offset as f64 * self.speed).round() as usize;
            let from = self.start as u64 + self.input_offset as u64;
            {
                let source = source.lock().unwrap();
                if !source.read(from, count, &mut self.input) {
                    break;
                }
                end = source.end() as f64;
            }
            if let Some(stretch) = self.stretch.as_mut() {
                stretch.process_interleaved(&self.input, count, &mut self.mono, STEP);
            } else {
                self.mono.copy_from_slice(&self.input);
            }
            self.input_offset += count;
            self.output_offset = next;

            let resampled;
            let block = if let Some(resampler) = self.resampler.as_mut() {
                resampled = resampler
                    .process(&[self.mono], None)
                    .context("Couldn't resample audio")?;
                &resampled[0][..]
            } else {
                &self.mono
            };
            let skip = self.resample_delay.min(block.len());
            self.resample_delay -= skip;
            for &sample in &block[skip..] {
                if voice >= end {
                    break;
                }
                self.submitted += 1;
                voice = self.start + self.submitted as f64 * self.voice_per_frame;
                self.frames.push(Frame {
                    sample,
                    voice_end: voice.min(end),
                });
            }
        }
        Ok(&self.frames)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_clocks_a_partial_tail_in_voice_samples() {
        for device_rate in [24_000, 44_100, 48_000] {
            for speed in [0.5, 1.0, 1.1, 2.0, 3.0] {
                let source = Mutex::new(Source {
                    samples: (0..24127).map(|i| (i as f32 * 0.035).sin() * 0.2).collect(),
                    sealed: true,
                    ..Source::default()
                });
                let mut signal = Signal::new(device_rate, speed, 0.0).unwrap();
                let mut frames = Vec::new();
                loop {
                    let block = signal.render(&source).unwrap();
                    if block.is_empty() {
                        break;
                    }
                    frames.extend_from_slice(block);
                }
                let expected = (24127.0 / signal.voice_per_frame).ceil();
                assert!((frames.len() as f64 - expected).abs() <= 1.0);
                assert_eq!(frames.last().unwrap().voice_end, 24127.0);
                assert!(frames.windows(2).all(|f| f[0].voice_end < f[1].voice_end));
                assert!(frames.iter().all(|f| f.sample.is_finite()));
            }
        }
    }
}
