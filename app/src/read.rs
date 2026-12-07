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
    #[cfg(not(target_os = "linux"))]
    pub text: String,
    pub gate: Gate,
    pub requested: Instant,
    #[cfg(target_os = "linux")]
    pub target: std::result::Result<crate::platform::linux::grab::Target, String>,
    #[cfg(target_os = "linux")]
    pub track: crate::platform::linux::geometry::Track,
    #[cfg(target_os = "windows")]
    pub target: Option<crate::platform::windows::grab::Target>,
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
        // Accessibility stays on while Berang runs, so an app started afterwards exposes its tree.
        #[cfg(target_os = "linux")]
        let linux_grabber = crate::platform::linux::grab::Grabber::connect()
            .map_err(|error| crate::log(&format!("AT-SPI unavailable at start: {error:#}")))
            .ok();
        let loading = Instant::now();
        #[cfg(target_os = "linux")]
        Phonon::use_physical_cores();
        let voice = Phonon::load(None).map_err(|e| format!("{e:#}"));
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        let _ = prepare("Ready.", UrlStyle::Domain);
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        let voice = voice.and_then(|voice| {
            voice
                .speak("Ready.", |_| Ok(()))
                .map_err(|error| format!("{error:#}"))?;
            Ok(voice)
        });
        crate::log(&format!(
            "voice ready in {:.2} s",
            loading.elapsed().as_secs_f64()
        ));
        #[cfg(target_os = "windows")]
        let mut grabber = None;
        #[cfg(target_os = "linux")]
        let mut grabber = linux_grabber;
        for job in queue {
            if job.gate.stopped() {
                continue;
            }
            #[cfg(target_os = "linux")]
            let page = {
                let grabbed = (|| -> Result<_> {
                    let target = job
                        .target
                        .as_ref()
                        .map_err(|s| anyhow::anyhow!(s.clone()))?;
                    if grabber.is_none() {
                        grabber = Some(crate::platform::linux::grab::Grabber::connect()?);
                    }
                    grabber
                        .as_ref()
                        .expect("connected")
                        .read(target, &job.gate, None)
                })();
                if job.gate.stopped() {
                    continue;
                }
                match grabbed {
                    Ok(page) => page,
                    Err(error) => {
                        unreadable(&error, &job, &mut grabber);
                        let _ = done.send_blocking(Finished {
                            session: job.session,
                            error: None,
                        });
                        continue;
                    }
                }
            };
            #[cfg(target_os = "windows")]
            let text = {
                let grabbed = (|| -> Result<String> {
                    let target = job.target.as_ref().ok_or_else(|| {
                        anyhow::anyhow!("No other app was in front before the tray menu opened")
                    })?;
                    if grabber.is_none() {
                        grabber = Some(crate::platform::windows::grab::Grabber::connect()?);
                    }
                    grabber
                        .as_ref()
                        .expect("connected")
                        .read(target, &job.gate, None)
                })();
                if job.gate.stopped() {
                    continue;
                }
                match grabbed {
                    Ok(text) => text,
                    Err(error) => {
                        crate::log(&format!(
                            "UI Automation unavailable, using clipboard: {error:#}"
                        ));
                        job.text.clone()
                    }
                }
            };
            #[cfg(not(any(target_os = "linux", target_os = "windows")))]
            let text = &job.text;
            #[cfg(target_os = "linux")]
            let paragraphs = page.paragraphs.iter().map(String::as_str);
            #[cfg(target_os = "windows")]
            let paragraphs = text.split("\n\n");
            #[cfg(not(any(target_os = "linux", target_os = "windows")))]
            let paragraphs = std::iter::once(text.as_str());
            if job.gate.stopped() {
                continue;
            }
            let result = match &voice {
                Ok(voice) => speak(
                    voice,
                    &job,
                    paragraphs,
                    #[cfg(target_os = "linux")]
                    page.geometry,
                )
                .map_err(|e| format!("{e:#}")),
                Err(error) => Err(error.clone()),
            };
            let error = result.err().filter(|_| !job.gate.stopped());
            let _ = done.send_blocking(Finished {
                session: job.session,
                error,
            });
        }
    });
    (jobs, finished)
}

/// An app Berang couldn't read through AT-SPI: tell the user, and read nothing.
/// The grabber stays connected unless its connection is gone, because dropping it turns accessibility off.
#[cfg(target_os = "linux")]
fn unreadable(
    error: &anyhow::Error,
    job: &Job,
    grabber: &mut Option<crate::platform::linux::grab::Grabber>,
) {
    use crate::platform::linux::fallback::{Notice, Why, notice};
    use crate::platform::linux::grab::{NoTree, connection_lost};

    if connection_lost(error) {
        *grabber = None;
    }
    let why = if error.downcast_ref::<NoTree>().is_some() {
        Why::NoTree
    } else {
        Why::Other
    };
    let app = job
        .target
        .as_ref()
        .map_or_else(|_| "that app".into(), |target| target.app_name());
    let Notice { summary, body } = notice(why, &app);
    crate::log(&format!("{summary}: {error:#}"));
    if let Err(error) =
        futures_lite::future::block_on(crate::platform::linux::notice::show(&summary, &body))
    {
        crate::log(&format!("Couldn't show the notice: {error:#}"));
    }
}

fn speak<'a>(
    voice: &Phonon,
    job: &Job,
    paragraphs: impl Iterator<Item = &'a str>,
    #[cfg(target_os = "linux")] geometry: Option<crate::platform::linux::geometry::PageGeometry>,
) -> Result<()> {
    ensure!(
        voice.sample_rate() == VOICE_RATE,
        "The voice makes {} Hz audio, not {VOICE_RATE} Hz.",
        voice.sample_rate()
    );
    let preparing = Instant::now();
    let chunks = paragraphs.enumerate().flat_map(|(block, paragraph)| {
        prepare(paragraph, UrlStyle::Domain)
            .into_iter()
            .map(move |chunk| (block, chunk))
    });
    let mut chunks = chunks.peekable();
    ensure!(chunks.peek().is_some(), "The text has nothing to read.");
    crate::log(&format!(
        "first paragraph prepared in {:.1} ms",
        preparing.elapsed().as_secs_f64() * 1000.0
    ));
    let opening = Instant::now();
    let mut out = AudioOut::open_with(job.gate.clone())?;
    #[cfg(target_os = "linux")]
    let tracking = geometry
        .map(|page| job.track.start(page, out.position_reader()))
        .is_some();
    let open_ms = opening.elapsed().as_secs_f64() * 1000.0;
    let mut first = true;
    for (_block, chunk) in chunks {
        if job.gate.stopped() {
            return Ok(());
        }
        let synthesizing = Instant::now();
        let mut enqueue = |pcm: &[f32]| {
            let synthesized = first.then(Instant::now);
            out.enqueue(pcm)?;
            if let Some(synthesized) = synthesized {
                first = false;
                let synth_ms = (synthesized - synthesizing).as_secs_f64() * 1000.0;
                let enqueue_ms = synthesized.elapsed().as_secs_f64() * 1000.0;
                let ms = job.requested.elapsed().as_secs_f64() * 1000.0;
                crate::log(&format!(
                    "first audio queued {ms:.0} ms after Read (open {open_ms:.1} ms, synth {synth_ms:.1} ms, enqueue {enqueue_ms:.2} ms)",
                ));
            }
            Ok(())
        };
        #[cfg(target_os = "linux")]
        if tracking {
            let mut samples = Vec::new();
            voice.speak(&chunk.text, |pcm| {
                ensure!(!job.gate.stopped(), "Playback was stopped.");
                samples.extend_from_slice(pcm);
                Ok(())
            })?;
            job.track.append(_block, &chunk, &samples);
            enqueue(&samples)?;
            continue;
        }
        voice.speak(&chunk.text, &mut enqueue)?;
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
