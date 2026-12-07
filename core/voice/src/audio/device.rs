use std::collections::VecDeque;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail};
use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, SampleFormat, SizedSample, Stream, StreamConfig};

use super::{Gate, Playback, signal::Frame};

/// When a device callback runs, how far ahead it plays, and when the stream opened.
#[derive(Clone, Copy)]
struct Timing {
    now: Instant,
    latency: Duration,
    opened: Instant,
}

struct Span {
    starts: Instant,
    duration: Duration,
    from: f64,
    to: f64,
}

/// Each submitted buffer retains its original voice coordinates until it reaches the speaker.
pub(super) struct Clock {
    heard: Option<f64>,
    pending: VecDeque<Span>,
}

impl Default for Clock {
    fn default() -> Self {
        Self {
            heard: None,
            pending: VecDeque::with_capacity(256),
        }
    }
}

impl Clock {
    fn refresh(&mut self, now: Instant) {
        while self
            .pending
            .front()
            .is_some_and(|span| span.starts + span.duration <= now)
        {
            self.heard = self.pending.pop_front().map(|span| span.to);
        }
    }

    fn at(&mut self, now: Instant) -> Option<f64> {
        self.refresh(now);
        match self.pending.front() {
            Some(span) if now >= span.starts => {
                let fraction = (now - span.starts).as_secs_f64() / span.duration.as_secs_f64();
                Some(span.from + fraction * (span.to - span.from))
            }
            _ => self.heard,
        }
    }

    pub(super) fn position(&mut self, now: Instant) -> i64 {
        self.at(now).map_or(-1, |heard| heard.floor() as i64)
    }
}

#[derive(Default)]
pub(super) struct DeviceQueue {
    pub(super) ready: VecDeque<Frame>,
    pub(super) clock: Clock,
    pub(super) stats: Playback,
    pub(super) sealed: bool,
    submitted: f64,
}

impl DeviceQueue {
    pub(super) fn discard_ready(&mut self) -> f64 {
        self.ready.clear();
        self.submitted
    }

    pub(super) fn replace_device(&mut self, now: Instant) -> f64 {
        let heard = self.clock.at(now);
        self.clock.pending.clear();
        self.clock.heard = heard;
        self.submitted = heard.unwrap_or_default();
        self.discard_ready()
    }

    fn fill<T: SizedSample + FromSample<f32>>(
        &mut self,
        data: &mut [T],
        channels: usize,
        rate: u32,
        gate: &Gate,
        timing: Timing,
    ) {
        let Timing {
            now,
            latency,
            opened,
        } = timing;
        if gate.stopped() || gate.paused() {
            data.fill(T::from_sample(0.0));
            return;
        }
        self.clock.refresh(now);
        if self.clock.pending.len() == self.clock.pending.capacity() {
            data.fill(T::from_sample(0.0));
            return;
        }
        let want = data.len() / channels;
        let written = want.min(self.ready.len());
        let seconds = |frames| Duration::from_secs_f64(frames as f64 / f64::from(rate));
        if written > 0 {
            let from = self.submitted;
            for (frame, entry) in data
                .chunks_exact_mut(channels)
                .zip(self.ready.drain(..written))
            {
                frame.fill(T::from_sample(entry.sample.clamp(-1.0, 1.0)));
                self.submitted = entry.voice_end;
            }
            let starts = self.clock.pending.back().map_or(now + latency, |last| {
                (now + latency).max(last.starts + last.duration)
            });
            let duration = seconds(written);
            self.clock.pending.push_back(Span {
                starts,
                duration,
                from,
                to: self.submitted,
            });
            if self.stats.first_sound.is_none() {
                self.stats.first_sound = Some(now - opened);
                self.stats.device_latency = latency;
            }
            self.stats.played += duration;
        }
        data[written * channels..].fill(T::from_sample(0.0));
        if written < want && self.stats.first_sound.is_some() && !self.sealed {
            self.stats.underruns += 1;
            self.stats.missed += seconds(want - written);
        }
    }
}

pub(super) struct Output {
    stream: Stream,
    disconnected: Arc<AtomicBool>,
    pub(super) rate: u32,
}

impl Output {
    pub(super) fn open(
        device: &cpal::Device,
        output: &Arc<Mutex<DeviceQueue>>,
        gate: &Gate,
        opened: Instant,
    ) -> Result<Self> {
        let config = device
            .default_output_config()
            .context("The audio device has no usable format")?;
        let rate = config.sample_rate();
        let disconnected = Arc::new(AtomicBool::new(false));
        let callbacks = StreamCallbacks {
            output: output.clone(),
            gate: gate.clone(),
            disconnected: disconnected.clone(),
            opened,
        };
        let stream = match config.sample_format() {
            SampleFormat::F32 => callbacks.build::<f32>(device, config.into()),
            SampleFormat::F64 => callbacks.build::<f64>(device, config.into()),
            SampleFormat::I16 => callbacks.build::<i16>(device, config.into()),
            SampleFormat::U16 => callbacks.build::<u16>(device, config.into()),
            SampleFormat::I24 => callbacks.build::<cpal::I24>(device, config.into()),
            SampleFormat::I32 => callbacks.build::<i32>(device, config.into()),
            other => bail!("The audio device requests an unsupported format ({other})."),
        }?;
        stream.play().context("Couldn't start the audio device")?;
        Ok(Self {
            stream,
            disconnected,
            rate,
        })
    }

    pub(super) fn disconnected(&self) -> bool {
        self.disconnected.load(Ordering::Acquire)
    }

    pub(super) fn close(self) {
        drop(self.stream);
    }
}

struct StreamCallbacks {
    output: Arc<Mutex<DeviceQueue>>,
    gate: Gate,
    disconnected: Arc<AtomicBool>,
    opened: Instant,
}

impl StreamCallbacks {
    fn build<T: SizedSample + FromSample<f32>>(
        self,
        device: &cpal::Device,
        config: StreamConfig,
    ) -> Result<Stream> {
        let channels = usize::from(config.channels);
        let rate = config.sample_rate;
        let errors = self.output.clone();
        let disconnected = self.disconnected.clone();
        let opened = self.opened;
        device
            .build_output_stream(
                config,
                move |data: &mut [T], info: &cpal::OutputCallbackInfo| {
                    let now = Instant::now();
                    let ts = info.timestamp();
                    let latency = ts.playback.duration_since(ts.callback);
                    // The callback never waits for the producer or the UI.
                    if let Ok(mut output) = self.output.try_lock() {
                        let timing = Timing {
                            now,
                            latency,
                            opened: self.opened,
                        };
                        output.fill(data, channels, rate, &self.gate, timing);
                    } else {
                        data.fill(T::from_sample(0.0));
                    }
                },
                move |error| {
                    if error.kind() == ErrorKind::DeviceChanged {
                        return;
                    }
                    if matches!(
                        error.kind(),
                        ErrorKind::DeviceNotAvailable | ErrorKind::StreamInvalidated
                    ) {
                        disconnected.store(true, Ordering::Release);
                    }
                    let mut output = errors.lock().unwrap();
                    output.stats.device_errors += 1;
                    output
                        .stats
                        .first_device_error
                        .get_or_insert_with(|| opened.elapsed());
                },
                None,
            )
            .context("Couldn't open the audio device")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 1_000;
    const LATENCY: Duration = Duration::from_millis(10);

    fn fill(queue: &mut DeviceQueue, gate: &Gate, now: Instant) -> [f32; 4] {
        let mut data = [-1.0; 4];
        let timing = Timing {
            now,
            latency: LATENCY,
            opened: now,
        };
        queue.fill(&mut data, 1, RATE, gate, timing);
        data
    }

    fn frame(voice_end: f64) -> Frame {
        Frame {
            sample: 0.5,
            voice_end,
        }
    }

    #[test]
    fn counts_the_voice_samples_that_have_reached_the_speaker_at_each_speed() {
        let mut queue = DeviceQueue::default();
        let gate = Gate::default();
        let start = Instant::now();
        let after = |ms| start + Duration::from_millis(ms);

        queue
            .ready
            .extend([frame(24.0), frame(48.0), frame(72.0), frame(96.0)]);
        assert_eq!(fill(&mut queue, &gate, start), [0.5; 4]);
        assert_eq!(queue.clock.position(after(9)), -1);
        assert_eq!(queue.clock.position(after(12)), 48);

        // The next callback is at 3×. The first callback reaches the speaker at 1×.
        assert_eq!(queue.discard_ready(), 96.0);
        queue
            .ready
            .extend([frame(168.0), frame(240.0), frame(312.0), frame(384.0)]);
        assert_eq!(fill(&mut queue, &gate, after(4)), [0.5; 4]);
        gate.pause();
        queue.ready.push_back(frame(456.0));
        assert_eq!(fill(&mut queue, &gate, after(8)), [0.0; 4]);
        assert_eq!(queue.clock.position(after(15)), 168);
        assert_eq!(queue.clock.position(after(30)), 384);
        assert_eq!(queue.ready.len(), 1);

        gate.resume();
        assert_eq!(fill(&mut queue, &gate, after(32)), [0.5, 0.0, 0.0, 0.0]);
        assert_eq!(queue.clock.position(after(41)), 384);
        assert_eq!(queue.clock.position(after(43)), 456);

        gate.stop();
        gate.resume();
        queue.ready.push_back(frame(528.0));
        assert_eq!(fill(&mut queue, &gate, after(44)), [0.0; 4]);
        assert_eq!(DeviceQueue::default().clock.position(after(100)), -1);
    }

    #[test]
    fn replacing_an_invalid_stream_replays_only_unheard_audio() {
        let mut queue = DeviceQueue::default();
        let gate = Gate::default();
        let start = Instant::now();
        queue.ready.extend([
            frame(24.0),
            frame(48.0),
            frame(72.0),
            frame(96.0),
            frame(120.0),
        ]);
        fill(&mut queue, &gate, start);
        let disconnected = start + Duration::from_micros(11_500);
        assert_eq!(queue.replace_device(disconnected), 36.0);
        assert!(queue.ready.is_empty());
        assert_eq!(queue.clock.position(start + Duration::from_secs(1)), 36);
    }
}
