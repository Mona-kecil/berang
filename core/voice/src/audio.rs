use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, anyhow};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, OutputCallbackInfo, SampleFormat, SizedSample, Stream};
use ringbuf::traits::{Consumer, Producer, Split};
use ringbuf::{HeapCons, HeapProd, HeapRb};
use rubato::{FftFixedIn, Resampler};

pub const VOICE_RATE: u32 = 24_000;

const STEP: usize = 480;

const LOOKAHEAD: f64 = 3.0;

/// Holds playback still, or ends it, from any thread. Queued audio stays queued while paused.
#[derive(Clone, Default)]
pub struct Gate(Arc<GateState>);

#[derive(Default)]
struct GateState {
    paused: AtomicBool,
    stopped: AtomicBool,
}

impl Gate {
    pub fn pause(&self) {
        self.0.paused.store(true, Ordering::Release);
    }

    pub fn resume(&self) {
        self.0.paused.store(false, Ordering::Release);
    }

    /// Silences the device at once and makes `enqueue` fail, so a sender waiting on a full queue is released.
    pub fn stop(&self) {
        self.0.stopped.store(true, Ordering::Release);
    }

    fn holds(&self) -> bool {
        self.0.paused.load(Ordering::Acquire) || self.0.stopped.load(Ordering::Acquire)
    }

    pub fn stopped(&self) -> bool {
        self.0.stopped.load(Ordering::Acquire)
    }
}

#[derive(Default)]
struct Shared {
    played: AtomicU64,
    first_sound: AtomicU64,
    missed: AtomicU64,
    underruns: AtomicU32,
    done: AtomicBool,
    device_errors: AtomicU32,
    first_device_error: AtomicU64,
    latency: AtomicU64,
}

/// What a playback did, for checking that it was continuous.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Playback {
    /// Seconds from `open` to the first sound reaching the device's buffer.
    pub first_sound: Option<Duration>,
    /// The device's own buffer ahead of the speaker, which comes on top of `first_sound`.
    pub device_latency: Duration,
    pub underruns: u32,
    /// Errors the device reported itself, and when the first came, from `open`.
    pub device_errors: u32,
    pub first_device_error: Option<Duration>,
    /// Seconds of silence the device played, after the first sound, where the voice had not caught up.
    pub missed: Duration,
    /// Seconds of audio the device played.
    pub played: Duration,
}

pub struct AudioOut {
    stream: Stream,
    queue: HeapProd<f32>,
    resampler: Option<FftFixedIn<f32>>,
    waiting: Vec<f32>,
    rate: u32,
    queued: u64,
    shared: Arc<Shared>,
    gate: Gate,
}

impl AudioOut {
    /// Opens the default output device and starts its stream, which plays silence until audio is queued.
    pub fn open() -> Result<Self> {
        Self::open_with(Gate::default())
    }

    /// Like [`AudioOut::open`], with a `gate` the caller keeps to pause, resume, or stop playback.
    pub fn open_with(gate: Gate) -> Result<Self> {
        let device = cpal::default_host()
            .default_output_device()
            .context("No audio output device is available.")?;
        let config = device
            .default_output_config()
            .context("The audio output device has no usable setting.")?;
        let rate = config.sample_rate();
        let shared = Arc::new(Shared::default());
        let opened = Instant::now();
        let capacity = (f64::from(rate) * LOOKAHEAD) as usize;
        let (queue, reader) = HeapRb::<f32>::new(capacity).split();
        let channels = usize::from(config.channels());
        let stream_config = config.into();
        let reader = Reader {
            queue: reader,
            shared: shared.clone(),
            opened,
            scratch: vec![0.0; 8192],
            channels,
            gate: gate.clone(),
        };
        let stream = match config.sample_format() {
            SampleFormat::F32 => reader.build::<f32>(&device, stream_config),
            SampleFormat::I16 => reader.build::<i16>(&device, stream_config),
            SampleFormat::U16 => reader.build::<u16>(&device, stream_config),
            SampleFormat::I32 => reader.build::<i32>(&device, stream_config),
            other => Err(anyhow!(
                "The audio output device wants {other} samples, which Berang can't play."
            )),
        }?;
        stream
            .play()
            .context("The audio output device wouldn't start.")?;
        let resampler = (rate != VOICE_RATE)
            .then(|| FftFixedIn::<f32>::new(VOICE_RATE as usize, rate as usize, STEP, 2, 1))
            .transpose()
            .context("The audio output device's rate can't be reached from the voice's.")?;
        Ok(Self {
            stream,
            queue,
            resampler,
            waiting: Vec::new(),
            rate,
            queued: 0,
            shared,
            gate,
        })
    }

    /// Queues voice audio at [`VOICE_RATE`], and waits if the device has `LOOKAHEAD` seconds of it already.
    pub fn enqueue(&mut self, samples: &[f32]) -> Result<()> {
        if self.resampler.is_none() {
            return self.push(samples);
        }
        self.waiting.extend_from_slice(samples);
        loop {
            let resampler = self.resampler.as_mut().context("a resampler")?;
            let step = resampler.input_frames_next();
            if self.waiting.len() < step {
                return Ok(());
            }
            let input: Vec<f32> = self.waiting.drain(..step).collect();
            let out = resampler
                .process(&[input], None)
                .context("Resampling failed.")?;
            self.push(&out[0])?;
        }
    }

    fn push(&mut self, mut frames: &[f32]) -> Result<()> {
        while !frames.is_empty() {
            if self.gate.stopped() {
                return Err(anyhow!("Playback was stopped."));
            }
            let n = self.queue.push_slice(frames);
            self.queued += n as u64;
            frames = &frames[n..];
            if !frames.is_empty() {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        Ok(())
    }

    /// Plays what is queued to its end, then stops the device.
    pub fn finish(mut self) -> Result<Playback> {
        if let Some(resampler) = self.resampler.as_mut() {
            let mut tail = std::mem::take(&mut self.waiting);
            tail.resize(resampler.input_frames_next(), 0.0);
            let out = resampler
                .process(&[tail], None)
                .context("Resampling failed.")?;
            self.push(&out[0])?;
        }
        self.shared.done.store(true, Ordering::Release);
        while self.shared.played.load(Ordering::Acquire) < self.queued && !self.gate.stopped() {
            std::thread::sleep(Duration::from_millis(10));
        }
        std::thread::sleep(Duration::from_nanos(
            self.shared.latency.load(Ordering::Relaxed),
        ));
        drop(self.stream);
        let s = &self.shared;
        let first = s.first_sound.load(Ordering::Relaxed);
        let seconds = |frames: u64| Duration::from_secs_f64(frames as f64 / f64::from(self.rate));
        Ok(Playback {
            first_sound: first.checked_sub(1).map(Duration::from_nanos),
            device_latency: Duration::from_nanos(s.latency.load(Ordering::Relaxed)),
            underruns: s.underruns.load(Ordering::Relaxed),
            device_errors: s.device_errors.load(Ordering::Relaxed),
            first_device_error: s
                .first_device_error
                .load(Ordering::Relaxed)
                .checked_sub(1)
                .map(Duration::from_nanos),
            missed: seconds(s.missed.load(Ordering::Relaxed)),
            played: seconds(s.played.load(Ordering::Relaxed)),
        })
    }
}

struct Reader {
    queue: HeapCons<f32>,
    shared: Arc<Shared>,
    opened: Instant,
    scratch: Vec<f32>,
    channels: usize,
    gate: Gate,
}

impl Reader {
    fn build<T>(mut self, device: &cpal::Device, config: cpal::StreamConfig) -> Result<Stream>
    where
        T: SizedSample + FromSample<f32>,
    {
        let (shared, opened) = (self.shared.clone(), self.opened);
        let report = move |e: cpal::Error| {
            shared.device_errors.fetch_add(1, Ordering::Relaxed);
            let _ = shared.first_device_error.compare_exchange(
                0,
                opened.elapsed().as_nanos() as u64 + 1,
                Ordering::Relaxed,
                Ordering::Relaxed,
            );
            eprintln!("Audio output: {e}");
        };
        let stream = device.build_output_stream(
            config,
            move |data: &mut [T], info: &OutputCallbackInfo| self.fill(data, info),
            report,
            None,
        );
        stream.context("The audio output device wouldn't open.")
    }

    fn pull<T: SizedSample + FromSample<f32>>(&mut self, data: &mut [T]) -> (usize, usize) {
        if self.gate.holds() {
            data.fill(T::from_sample(0.0));
            return (0, 0);
        }
        let mut written = 0;
        let mut missed = 0;
        for frames in data.chunks_mut(self.scratch.len() * self.channels) {
            let want = frames.len() / self.channels;
            let got = self.queue.pop_slice(&mut self.scratch[..want]);
            for (i, frame) in frames.chunks_mut(self.channels).enumerate() {
                let v = if i < got { self.scratch[i] } else { 0.0 };
                frame.fill(T::from_sample(v.clamp(-1.0, 1.0)));
            }
            written += got;
            missed += want - got;
        }
        (written, missed)
    }

    fn fill<T: SizedSample + FromSample<f32>>(
        &mut self,
        data: &mut [T],
        info: &OutputCallbackInfo,
    ) {
        let (written, missed) = self.pull(data);
        let s = &self.shared;
        if written > 0 && s.first_sound.load(Ordering::Relaxed) == 0 {
            let at = self.opened.elapsed().as_nanos() as u64 + 1;
            s.first_sound.store(at, Ordering::Relaxed);
            let ahead = info
                .timestamp()
                .playback
                .duration_since(info.timestamp().callback);
            s.latency.store(ahead.as_nanos() as u64, Ordering::Relaxed);
        }
        s.played.fetch_add(written as u64, Ordering::Release);
        if missed > 0
            && s.first_sound.load(Ordering::Relaxed) != 0
            && !s.done.load(Ordering::Acquire)
        {
            s.missed.fetch_add(missed as u64, Ordering::Relaxed);
            s.underruns.fetch_add(1, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reader(channels: usize, frames: &[f32]) -> Reader {
        let (mut queue, cons) = HeapRb::<f32>::new(64).split();
        queue.push_slice(frames);
        Reader {
            queue: cons,
            shared: Arc::default(),
            opened: Instant::now(),
            scratch: vec![0.0; 4],
            channels,
            gate: Gate::default(),
        }
    }

    #[test]
    fn writes_each_queued_frame_to_every_channel() {
        let mut reader = reader(2, &[0.5, -0.5, 0.25]);
        let mut data = [0f32; 6];
        assert_eq!(reader.pull(&mut data), (3, 0));
        assert_eq!(data, [0.5, 0.5, -0.5, -0.5, 0.25, 0.25]);
    }

    #[test]
    fn plays_silence_for_frames_the_voice_has_not_made() {
        let mut reader = reader(1, &[1.0, 1.0]);
        let mut data = [9i16; 5];
        assert_eq!(reader.pull(&mut data), (2, 3));
        assert_eq!(data, [i16::MAX, i16::MAX, 0, 0, 0]);
    }

    #[test]
    fn reads_a_buffer_longer_than_its_scratch_in_steps() {
        let frames: Vec<f32> = (0..10).map(|i| i as f32 / 10.0).collect();
        let mut reader = reader(1, &frames);
        let mut data = [0f32; 10];
        assert_eq!(reader.pull(&mut data), (10, 0));
        assert_eq!(data.to_vec(), frames);
    }

    #[test]
    fn a_pause_plays_silence_and_keeps_the_queue_for_the_resume() {
        let mut reader = reader(1, &[0.5, 0.25, 0.75]);
        let gate = reader.gate.clone();
        gate.pause();
        let mut data = [9f32; 4];
        assert_eq!(reader.pull(&mut data), (0, 0));
        assert_eq!(data, [0.0; 4]);
        gate.resume();
        let mut data = [0f32; 4];
        assert_eq!(reader.pull(&mut data), (3, 1));
        assert_eq!(data, [0.5, 0.25, 0.75, 0.0]);
    }

    #[test]
    fn a_stop_is_silent_even_after_a_resume() {
        let mut reader = reader(1, &[0.5, 0.5]);
        let gate = reader.gate.clone();
        gate.stop();
        gate.resume();
        let mut data = [9f32; 2];
        assert_eq!(reader.pull(&mut data), (0, 0));
        assert_eq!(data, [0.0; 2]);
        assert!(gate.stopped());
    }

    #[test]
    fn keeps_a_loud_sample_in_range() {
        let mut reader = reader(1, &[3.0, -3.0]);
        let mut data = [0f32; 2];
        reader.pull(&mut data);
        assert_eq!(data, [1.0, -1.0]);
    }
}
