//! Serializes commands and asynchronous replies from model/Player.tla and keep-ready from model/Warm.tla.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use berang_voice::audio::Gate;

use crate::machine::{Effect, Machine};
use crate::speech::{Model, Playback};
use crate::*;

pub struct Options {
    pub voice: Voice,
    pub speed: f32,
    /// Zero keeps the voice ready until exit.
    pub keep_seconds: u32,
    pub has_read: bool,
    pub positions: Option<Vec<u8>>,
    pub paths: VoicePaths,
}

type LoadedVoice = (Voice, Box<Model>);
type Job = Box<dyn FnOnce() + Send>;

/// The same asynchronous command/event interface is used by Swift and can be used directly by GPUI.
pub struct Session(Sender<Message>);

enum Message {
    Command(Command),
    DownloadProgress(u64, f64),
    Installed(u64, Engine, Result<(), String>),
    Loaded(u64, Result<LoadedVoice, String>),
    Measured(u64, Voice, usize, usize),
    Finished(u64, Result<(), String>),
    Shutdown,
}

const CLOCK_INTERVAL: Duration = Duration::from_nanos(1_000_000_000 / 30);

impl Session {
    pub fn new(options: Options, observe: impl FnMut(Event) + Send + 'static) -> Self {
        let (send, queue) = mpsc::channel();
        let (jobs, work) = mpsc::channel::<Job>();
        thread::Builder::new()
            .name("berang-speech".into())
            .spawn(move || {
                #[cfg(target_os = "macos")]
                prefer_performance_cores();
                for job in work {
                    job();
                }
            })
            .expect("start speech worker");

        let mut runtime = Runtime {
            machine: Machine::new(
                options.voice,
                options.speed,
                options.keep_seconds,
                options.has_read,
                options.positions.as_deref(),
            ),
            paths: Arc::new(options.paths),
            send: send.clone(),
            jobs,
            observe,
            model: None,
            preparation: Gate::default(),
            load_gate: Gate::default(),
            playback: None,
            clip_active: None,
            delayed_play: None,
            painted: None,
        };
        thread::Builder::new()
            .name("berang-session".into())
            .spawn(move || {
                #[cfg(target_os = "macos")]
                prefer_performance_cores();
                runtime.run(queue);
            })
            .expect("start session worker");
        Self(send)
    }

    pub fn send(&self, command: Command) {
        let _ = self.0.send(Message::Command(command));
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.0.send(Message::Shutdown);
    }
}

struct Runtime<Observer> {
    machine: Machine,
    paths: Arc<VoicePaths>,
    send: Sender<Message>,
    jobs: Sender<Job>,
    observe: Observer,
    model: Option<Arc<Mutex<Box<Model>>>>,
    preparation: Gate,
    load_gate: Gate,
    playback: Option<Arc<Playback>>,
    clip_active: Option<u64>,
    delayed_play: Option<Effect>,
    painted: Option<Snapshot>,
}

impl<Observer: FnMut(Event)> Runtime<Observer> {
    fn run(&mut self, queue: Receiver<Message>) {
        self.flush();
        let mut tick = Instant::now();
        loop {
            let deadline = self
                .machine
                .warm
                .map(|(_, at)| at)
                .into_iter()
                .chain(self.machine.failure_deadline)
                .chain(self.playback.as_ref().map(|_| tick))
                .min();
            let next = match deadline {
                None => queue.recv().ok(),
                Some(at) => {
                    match queue.recv_timeout(at.saturating_duration_since(Instant::now())) {
                        Ok(message) => Some(message),
                        Err(RecvTimeoutError::Timeout) => None,
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                }
            };
            match next {
                Some(Message::Shutdown) => break,
                Some(message) => self.handle(message),
                None if deadline.is_none() => break,
                None => {}
            }
            // Run timers here, after any input that won the race with the deadline.
            let now = Instant::now();
            if let Some((id, at)) = self.machine.warm
                && at <= now
            {
                self.machine.warm_expired(id);
            }
            self.machine.dismiss_failure(now);
            if now >= tick {
                if let Some(heard) = self.playback.as_ref().and_then(|playback| playback.heard()) {
                    self.machine.heard(heard);
                }
                tick = now + CLOCK_INTERVAL;
            }
            self.flush();
        }
        self.stop_sound();
        std::mem::take(&mut self.load_gate).stop();
    }

    fn handle(&mut self, message: Message) {
        let paths = &self.paths;
        let installed = |engine| paths.installed(engine);
        match message {
            Message::Command(command) => {
                if let Command::ClipFinished { id, .. } = &command
                    && self.clip_active == Some(*id)
                {
                    self.clip_active = None;
                    self.machine.effects.extend(self.delayed_play.take());
                }
                self.machine.command(command, installed);
            }
            Message::DownloadProgress(id, fraction) => self.machine.progress(id, fraction),
            Message::Installed(id, engine, result) => {
                self.machine.installed(id, engine, result, &installed)
            }
            Message::Loaded(id, Ok((voice, model))) => {
                if self.machine.loaded(id, Ok(voice), &installed) {
                    self.model = Some(Arc::new(Mutex::new(model)));
                }
            }
            Message::Loaded(id, Err(error)) => {
                self.machine.loaded(id, Err(error), &installed);
            }
            Message::Measured(id, voice, words, samples) => {
                self.machine.measured(id, voice, words, samples)
            }
            Message::Finished(id, result) => self.machine.finished(id, result),
            Message::Shutdown => unreachable!(),
        }
        self.flush();
    }

    fn flush(&mut self) {
        while !self.machine.effects.is_empty() {
            for effect in std::mem::take(&mut self.machine.effects) {
                self.effect(effect);
            }
        }
        self.machine.snapshot.working = self.machine.working();
        if self.painted.as_ref() != Some(&self.machine.snapshot) {
            let snapshot = self.machine.snapshot.clone();
            self.painted = Some(snapshot.clone());
            (self.observe)(Event::Snapshot(Box::new(snapshot)));
        }
    }

    /// Executes the machine's effects without running blocking synthesis, installation or loading on the controller.
    fn effect(&mut self, effect: Effect) {
        match effect {
            Effect::Ui(event) => {
                if let Event::PlayClip { id, .. } = &*event {
                    self.clip_active = Some(*id);
                }
                (self.observe)(*event);
            }
            Effect::Install { id, engine } => {
                let paths = self.paths.clone();
                let gate = self.preparation.clone();
                self.run_job(move |send| {
                    if gate.stopped() {
                        return;
                    }
                    let result = paths.install(engine, |fraction| {
                        !gate.stopped()
                            && send.send(Message::DownloadProgress(id, fraction)).is_ok()
                    });
                    let _ = send.send(Message::Installed(id, engine, result.map_err(readable)));
                });
            }
            Effect::Load { id, voice } => {
                let paths = self.paths.clone();
                std::mem::take(&mut self.load_gate).stop();
                let gate = self.load_gate.clone();
                self.run_job(move |send| {
                    if gate.stopped() {
                        return;
                    }
                    let result = paths
                        .load(voice)
                        .map(|(voice, model)| (voice, Box::new(model)))
                        .map_err(readable);
                    if !gate.stopped() {
                        let _ = send.send(Message::Loaded(id, result));
                    }
                });
            }
            Effect::CancelLoad => std::mem::take(&mut self.load_gate).stop(),
            Effect::Release => {
                let model = self.model.take();
                self.run_job(move |_| {
                    drop(model);
                    #[cfg(target_os = "macos")]
                    // A null zone asks macOS to release free pages across all malloc zones.
                    unsafe {
                        malloc_zone_pressure_relief(std::ptr::null_mut(), 0)
                    };
                });
            }
            // Player.tla, OneThingAtATime. Wait for the frontend to silence its clip before starting speech.
            effect @ Effect::Play { .. } if self.clip_active.is_some() => {
                self.delayed_play = Some(effect);
            }
            Effect::Play {
                id,
                page,
                first,
                reading,
            } => {
                let voice = self.machine.snapshot.voice.clone();
                let speed = self.machine.snapshot.speed;
                let Some(model) = self.model.clone() else {
                    self.machine
                        .finished(id, Err("The voice is no longer loaded.".into()));
                    return;
                };
                match Playback::new(speed, voice.name.clone()) {
                    Ok(playback) => {
                        if self.machine.snapshot.status == Status::Paused {
                            playback.gate.pause();
                        }
                        let playback = Arc::new(playback);
                        self.playback = Some(playback.clone());
                        self.run_job(move |send| {
                            let result = playback.speak(
                                &model,
                                &page,
                                first,
                                reading,
                                |name, words, samples| {
                                    let voice = Voice {
                                        engine: voice.engine,
                                        name: name.to_string(),
                                    };
                                    let _ = send.send(Message::Measured(id, voice, words, samples));
                                },
                            );
                            let _ = send.send(Message::Finished(id, result.map_err(readable)));
                        });
                    }
                    Err(error) => self.machine.finished(id, Err(readable(error))),
                }
            }
            Effect::Pause => {
                if let Some(playback) = &self.playback {
                    playback.gate.pause();
                }
            }
            Effect::Resume => {
                if let Some(playback) = &self.playback {
                    playback.gate.resume();
                }
            }
            Effect::StopSound => self.stop_sound(),
            Effect::Rate(rate) => {
                if let Some(playback) = &self.playback {
                    playback.audio.set_rate(rate);
                }
            }
            Effect::Condition(name) => {
                if let Some(playback) = &self.playback {
                    *playback.voice.lock().unwrap() = name;
                }
            }
        }
    }

    fn run_job(&self, job: impl FnOnce(Sender<Message>) + Send + 'static) {
        let sender = self.send.clone();
        let _ = self.jobs.send(Box::new(move || job(sender)));
    }

    fn stop_sound(&mut self) {
        self.delayed_play = None;
        std::mem::take(&mut self.preparation).stop();
        if let Some(playback) = self.playback.take() {
            playback.gate.stop();
        }
    }
}

fn readable(error: anyhow::Error) -> String {
    format!("{error:#}")
}

#[cfg(target_os = "macos")]
fn prefer_performance_cores() {
    // QOS_CLASS_USER_INITIATED from <sys/qos.h>: keep shortcut-triggered speech on performance cores.
    const QOS_CLASS_USER_INITIATED: u32 = 0x19;
    // SAFETY: Setting the current thread's QoS class has no pointer preconditions.
    unsafe {
        pthread_set_qos_class_self_np(QOS_CLASS_USER_INITIATED, 0);
    }
}

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn malloc_zone_pressure_relief(zone: *mut std::ffi::c_void, goal: usize) -> usize;
    fn pthread_set_qos_class_self_np(qos_class: u32, relative_priority: i32) -> i32;
}
