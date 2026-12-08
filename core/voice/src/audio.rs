mod device;
mod signal;

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, Thread};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail, ensure};
use cpal::traits::{DeviceTrait, HostTrait};

use self::device::{DeviceQueue, Output};
use self::signal::Signal;

pub const VOICE_RATE: u32 = 24_000;

/// Queries the default audio host and output device ahead of the first read without opening a stream.
pub fn warm_device() {
    let _ = cpal::default_host().default_output_device();
}

const POLL: Duration = Duration::from_millis(5);
const LOOKAHEAD: u64 = 3 * VOICE_RATE as u64;

/// Holds playback still, or ends it, from any thread (model/Audio.tla).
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

    /// Silences subsequent device buffers and releases a sender waiting for queue space.
    pub fn stop(&self) {
        self.0.stopped.store(true, Ordering::Release);
    }

    pub fn stopped(&self) -> bool {
        self.0.stopped.load(Ordering::Acquire)
    }

    fn paused(&self) -> bool {
        self.0.paused.load(Ordering::Acquire)
    }
}

/// What a playback did, for checking that it was continuous.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Playback {
    /// Time from opening the output to the first sound reaching the device's buffer.
    pub first_sound: Option<Duration>,
    pub device_latency: Duration,
    pub underruns: u32,
    pub device_errors: u32,
    pub first_device_error: Option<Duration>,
    pub missed: Duration,
    pub played: Duration,
}

/// The blocking adapter used by the Rust reader. A Gate can interrupt enqueue or finish.
pub struct AudioOut(Session);

impl AudioOut {
    pub fn open() -> Result<Self> {
        Self::open_with(Gate::default())
    }

    pub fn open_with(gate: Gate) -> Result<Self> {
        let session = Session::start(gate, 1.0)?;
        loop {
            {
                let source = session.source.lock().unwrap();
                session.check_source(&source)?;
                if source.opened {
                    break;
                }
            }
            thread::sleep(POLL);
        }
        Ok(Self(session))
    }

    pub fn enqueue(&mut self, mut samples: &[f32]) -> Result<()> {
        while !samples.is_empty() {
            let available = LOOKAHEAD.saturating_sub(self.0.queued()?) as usize;
            if available == 0 {
                thread::sleep(POLL);
                continue;
            }
            let (part, rest) = samples.split_at(samples.len().min(available));
            self.0.enqueue(part.iter().copied())?;
            samples = rest;
        }
        Ok(())
    }

    /// Read the heard-sample clock while the blocking adapter is synthesizing or queuing audio.
    pub fn position_reader(&self) -> impl Fn() -> i64 + Send + Sync + 'static {
        let gate = self.0.gate.clone();
        let output = Arc::downgrade(&self.0.output);
        move || {
            output
                .upgrade()
                .map_or(-1, |output| heard_position(&gate, &output))
        }
    }

    pub fn finish(self) -> Result<Playback> {
        self.0.seal();
        while !self.0.gate.stopped() && !self.0.drained()? {
            thread::sleep(POLL);
        }
        Ok(self.0.output.lock().unwrap().stats)
    }
}

#[derive(Default)]
struct Source {
    samples: VecDeque<f32>,
    start: u64,
    opened: bool,
    sealed: bool,
    error: Option<String>,
}

impl Source {
    fn end(&self) -> u64 {
        self.start + self.samples.len() as u64
    }

    fn discard_before(&mut self, at: u64) {
        let count = at.saturating_sub(self.start).min(self.samples.len() as u64);
        self.samples.drain(..count as usize);
        self.start += count;
    }

    fn read(&self, from: u64, count: usize, buffer: &mut Vec<f32>) -> bool {
        debug_assert!(from >= self.start);
        let from = (from - self.start) as usize;
        if !self.sealed && from + count > self.samples.len() {
            return false;
        }
        let to = (from + count).min(self.samples.len());
        buffer.clear();
        buffer.extend(self.samples.range(from.min(to)..to).copied());
        buffer.resize(count, 0.0);
        true
    }
}

/// One queue of 24 kHz voice samples, with a device clock that follows what has reached the speaker
/// (model/Audio.tla). The owner can stop and replace the whole session without waiting for its worker.
pub struct Session {
    gate: Gate,
    source: Arc<Mutex<Source>>,
    output: Arc<Mutex<DeviceQueue>>,
    rate: Arc<AtomicU32>,
    worker: Thread,
}

impl Session {
    pub fn start(gate: Gate, rate: f32) -> Result<Self> {
        let source = Arc::<Mutex<Source>>::default();
        let output = Arc::<Mutex<DeviceQueue>>::default();
        let rate = Arc::new(AtomicU32::new(valid_rate(rate).to_bits()));
        let worker = {
            let (gate, source, output, rate) =
                (gate.clone(), source.clone(), output.clone(), rate.clone());
            thread::Builder::new()
                .name("berang-audio".into())
                .spawn(move || {
                    if let Err(error) = play(&gate, &source, &output, &rate) {
                        source.lock().unwrap().error = Some(format!("{error:#}"));
                    }
                })
                .context("Couldn't start audio playback")?
                .thread()
                .clone()
        };
        Ok(Self {
            gate,
            source,
            output,
            rate,
            worker,
        })
    }

    pub fn enqueue(&self, samples: impl ExactSizeIterator<Item = f32>) -> Result<u64> {
        let mut source = self.source.lock().unwrap();
        self.check_source(&source)?;
        ensure!(!source.sealed, "Playback is already finishing.");
        let start = source.end();
        source.samples.extend(samples);
        self.worker.unpark();
        Ok(start)
    }

    pub fn queued(&self) -> Result<u64> {
        let source = self.source.lock().unwrap();
        self.check_source(&source)?;
        Ok(source.end().saturating_sub(self.position().max(0) as u64))
    }

    pub fn position(&self) -> i64 {
        heard_position(&self.gate, &self.output)
    }

    pub fn set_rate(&self, rate: f32) {
        self.rate
            .store(valid_rate(rate).to_bits(), Ordering::Release);
        self.worker.unpark();
    }

    pub fn seal(&self) {
        self.source.lock().unwrap().sealed = true;
        self.output.lock().unwrap().sealed = true;
        self.worker.unpark();
    }

    pub fn drained(&self) -> Result<bool> {
        if self.gate.stopped() {
            return Ok(true);
        }
        let source = self.source.lock().unwrap();
        self.check_source(&source)?;
        Ok(source.sealed
            && !self.gate.paused()
            && (source.end() == 0 || self.position() >= source.end() as i64))
    }

    fn check_source(&self, source: &Source) -> Result<()> {
        ensure!(!self.gate.stopped(), "Playback was stopped.");
        if let Some(error) = &source.error {
            bail!("{error}");
        }
        Ok(())
    }
}

fn heard_position(gate: &Gate, output: &Mutex<DeviceQueue>) -> i64 {
    if gate.stopped() {
        return -1;
    }
    output.lock().unwrap().clock.position(Instant::now())
}

impl Drop for Session {
    fn drop(&mut self) {
        self.gate.stop();
        self.worker.unpark();
    }
}

fn valid_rate(rate: f32) -> f32 {
    if rate.is_finite() {
        rate.clamp(0.5, 3.0)
    } else {
        1.0
    }
}

fn play(
    gate: &Gate,
    source: &Mutex<Source>,
    output: &Arc<Mutex<DeviceQueue>>,
    rate: &AtomicU32,
) -> Result<()> {
    let host = cpal::default_host();
    let opened = Instant::now();
    let mut resume_at = 0.0;
    let mut reconnecting: Option<Instant> = None;
    loop {
        if gate.stopped() {
            return Ok(());
        }
        let open = || {
            let device = host
                .default_output_device()
                .context("No audio output device is available.")?;
            let stream = Output::open(&device, output, gate, opened)?;
            Ok::<_, anyhow::Error>((device, stream))
        };
        let (device, stream) = match open() {
            Ok(opened) => opened,
            Err(_) if reconnecting.is_some_and(|at| at.elapsed() < Duration::from_secs(3)) => {
                thread::park_timeout(Duration::from_millis(100));
                continue;
            }
            Err(error) => return Err(error),
        };
        let mut speed = f32::from_bits(rate.load(Ordering::Acquire));
        let mut signal = Signal::new(stream.rate, speed, resume_at)?;
        source.lock().unwrap().opened = true;
        let mut check_device = Instant::now();
        let device_id = device.id().ok();
        while !gate.stopped() {
            if stream.disconnected() {
                break;
            }
            // Core Audio's default-output unit reroutes in place. Other hosts can bind to one device.
            if !cfg!(target_os = "macos") && check_device.elapsed() >= Duration::from_millis(250) {
                check_device = Instant::now();
                if host.default_output_device().and_then(|d| d.id().ok()) != device_id {
                    break;
                }
            }

            let now = Instant::now();
            let next_speed = f32::from_bits(rate.load(Ordering::Acquire));
            let (heard, waiting, new_start) = {
                let mut output = output.lock().unwrap();
                let new_start = (speed != next_speed).then(|| output.discard_ready());
                (output.clock.position(now), output.ready.len(), new_start)
            };
            if let Some(at) = new_start {
                speed = next_speed;
                signal = Signal::new(stream.rate, speed, at)?;
            }
            if heard > resume_at as i64 {
                reconnecting = None;
            }
            let (end, sealed) = {
                let mut source = source.lock().unwrap();
                source.discard_before(heard.max(0) as u64);
                (source.end(), source.sealed)
            };
            if sealed && (end == 0 || heard >= end as i64) {
                return Ok(());
            }

            let frames = if waiting < stream.rate as usize / 12 && !gate.paused() {
                signal.render(source)?
            } else {
                &[]
            };
            if frames.is_empty() {
                thread::park_timeout(POLL);
            } else {
                output.lock().unwrap().ready.extend(frames.iter().copied());
            }
        }

        // Freeze the old clock and drop the unsubmitted frames before closing the stream.
        // The retained source still contains the audio that hasn't reached the speaker.
        let disconnected_at = Instant::now();
        let since = reconnecting.get_or_insert(disconnected_at);
        ensure!(
            since.elapsed() < Duration::from_secs(3),
            "The audio device stopped responding."
        );
        resume_at = output.lock().unwrap().replace_device(disconnected_at);
        stream.close();
        if gate.stopped() {
            return Ok(());
        }
        // Error callbacks can arrive during teardown and before the host publishes a new default.
        thread::park_timeout(Duration::from_millis(100));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stopping_releases_a_sender_waiting_on_a_full_queue() {
        let gate = Gate::default();
        let session = Session {
            gate: gate.clone(),
            source: Arc::default(),
            output: Arc::default(),
            rate: Arc::default(),
            worker: thread::current(),
        };
        assert_eq!(
            session
                .enqueue(vec![0.0; LOOKAHEAD as usize].into_iter())
                .unwrap(),
            0
        );
        let mut out = AudioOut(session);
        let (done, receive) = std::sync::mpsc::channel();
        let (started, sender_started) = std::sync::mpsc::channel();
        let sender = thread::spawn(move || {
            started.send(()).unwrap();
            done.send(out.enqueue(&[1.0])).unwrap();
        });
        sender_started.recv().unwrap();
        assert!(receive.recv_timeout(Duration::from_millis(15)).is_err());
        gate.stop();
        assert!(
            receive
                .recv_timeout(Duration::from_secs(1))
                .unwrap()
                .is_err()
        );
        sender.join().unwrap();
    }
}
