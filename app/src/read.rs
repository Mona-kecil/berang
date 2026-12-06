//! The read loop: idle, reading, paused. It stands in for the player state machine of C10.

use std::sync::mpsc;
use std::time::Instant;

use anyhow::{Result, ensure};
use berang_text::speakable::{UrlStyle, prepare};
use berang_voice::audio::{AudioOut, Gate, VOICE_RATE};
use berang_voice::phonon::Phonon;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Idle,
    Reading,
    Paused,
}

/// The state, and which reading it belongs to, so that a reading replaced by a newer one can't end it.
#[derive(Default)]
pub struct ReadLoop {
    state: State,
    session: u64,
}

impl ReadLoop {
    pub fn state(&self) -> State {
        self.state
    }

    /// Starts a reading, replacing any in progress, and returns its id.
    pub fn start(&mut self) -> u64 {
        self.session += 1;
        self.state = State::Reading;
        self.session
    }

    /// Pauses a reading, or resumes a paused one. Idle stays idle.
    pub fn toggle(&mut self) -> State {
        self.state = match self.state {
            State::Reading => State::Paused,
            State::Paused => State::Reading,
            State::Idle => State::Idle,
        };
        self.state
    }

    /// Ends the reading `session` if it is the current one. Returns whether it was.
    pub fn finished(&mut self, session: u64) -> bool {
        let current = session == self.session && self.state != State::Idle;
        if current {
            self.state = State::Idle;
        }
        current
    }

    pub fn stop(&mut self) {
        self.session += 1;
        self.state = State::Idle;
    }
}

pub struct Job {
    pub session: u64,
    pub text: String,
    pub gate: Gate,
    pub requested: Instant,
}

pub struct Finished {
    pub session: u64,
    pub error: Option<String>,
}

/// Runs readings one after another on a thread of their own, so the voice and the speaker never
/// block the window. The voice loads once, at start, so the first Read doesn't wait for it.
pub fn spawn() -> (mpsc::Sender<Job>, async_channel::Receiver<Finished>) {
    let (jobs, queue) = mpsc::channel::<Job>();
    let (done, finished) = async_channel::unbounded();
    std::thread::spawn(move || {
        let loading = Instant::now();
        let voice = Phonon::load(None).map_err(|e| format!("{e:#}"));
        crate::log(&format!("voice ready in {:.2} s", loading.elapsed().as_secs_f64()));
        for job in queue {
            let result = match &voice {
                Ok(voice) => speak(voice, &job).map_err(|e| format!("{e:#}")),
                Err(error) => Err(error.clone()),
            };
            let error = result.err().filter(|_| !job.gate.stopped());
            let _ = done.send_blocking(Finished { session: job.session, error });
        }
    });
    (jobs, finished)
}

fn speak(voice: &Phonon, job: &Job) -> Result<()> {
    ensure!(
        voice.sample_rate() == VOICE_RATE,
        "The voice makes {} Hz audio, not {VOICE_RATE} Hz.",
        voice.sample_rate()
    );
    let chunks = prepare(&job.text, UrlStyle::Domain);
    ensure!(!chunks.is_empty(), "The text has nothing to read.");
    let mut out = AudioOut::open_with(job.gate.clone())?;
    let mut first = true;
    for chunk in &chunks {
        if job.gate.stopped() {
            return Ok(());
        }
        voice.speak(&chunk.text, |pcm| {
            if std::mem::take(&mut first) {
                let ms = job.requested.elapsed().as_secs_f64() * 1e3;
                crate::log(&format!("first audio queued {ms:.0} ms after Read"));
            }
            out.enqueue(pcm)
        })?;
    }
    let played = out.finish()?;
    crate::log(&format!(
        "played {:.1} s, {} underruns, {} device errors",
        played.played.as_secs_f64(),
        played.underruns,
        played.device_errors
    ));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_idle_and_a_read_makes_it_reading() {
        let mut reads = ReadLoop::default();
        assert_eq!(reads.state(), State::Idle);
        reads.start();
        assert_eq!(reads.state(), State::Reading);
    }

    #[test]
    fn the_button_pauses_and_resumes() {
        let mut reads = ReadLoop::default();
        reads.start();
        assert_eq!(reads.toggle(), State::Paused);
        assert_eq!(reads.toggle(), State::Reading);
    }

    #[test]
    fn the_button_does_nothing_when_idle() {
        let mut reads = ReadLoop::default();
        assert_eq!(reads.toggle(), State::Idle);
    }

    #[test]
    fn the_end_of_the_text_goes_back_to_idle() {
        let mut reads = ReadLoop::default();
        let id = reads.start();
        reads.toggle();
        assert!(reads.finished(id));
        assert_eq!(reads.state(), State::Idle);
    }

    #[test]
    fn a_read_replaces_the_one_in_progress_and_the_old_one_ending_changes_nothing() {
        let mut reads = ReadLoop::default();
        let old = reads.start();
        reads.toggle();
        let new = reads.start();
        assert_eq!(reads.state(), State::Reading);
        assert!(!reads.finished(old));
        assert_eq!(reads.state(), State::Reading);
        assert!(reads.finished(new));
    }

    #[test]
    fn close_stops_and_the_stopped_reading_ending_changes_nothing() {
        let mut reads = ReadLoop::default();
        let id = reads.start();
        reads.stop();
        assert_eq!(reads.state(), State::Idle);
        assert!(!reads.finished(id));
    }
}
