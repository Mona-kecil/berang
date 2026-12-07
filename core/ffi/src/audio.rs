use std::sync::Mutex;

use berang_voice::audio::{Gate, Session};

#[derive(Debug, uniffi::Error)]
pub enum PlaybackError {
    Output { message: String },
}

impl std::fmt::Display for PlaybackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Output { message } => f.write_str(message),
        }
    }
}

impl std::error::Error for PlaybackError {}

impl PlaybackError {
    fn output(error: impl std::fmt::Display) -> Self {
        Self::Output {
            message: format!("{error:#}"),
        }
    }
}

struct State {
    rate: f32,
    gate: Gate,
    session: Option<Session>,
}

/// Audio from the Swift voice streams. The caller limits its lookahead using `queued`.
#[derive(uniffi::Object)]
pub struct AudioOutput(Mutex<State>);

#[uniffi::export]
impl AudioOutput {
    #[uniffi::constructor]
    pub fn new(rate: f32) -> Self {
        Self(Mutex::new(State {
            rate,
            gate: Gate::default(),
            session: None,
        }))
    }

    pub fn enqueue(&self, samples: Vec<f32>) -> Result<u64, PlaybackError> {
        let mut state = self.0.lock().unwrap();
        if state.session.is_none() && !samples.is_empty() {
            state.session = Some(
                Session::start(state.gate.clone(), state.rate).map_err(PlaybackError::output)?,
            );
        }
        match &state.session {
            Some(session) => session
                .enqueue(samples.into_iter())
                .map_err(PlaybackError::output),
            None => Ok(0),
        }
    }

    pub fn set_rate(&self, rate: f32) {
        let mut state = self.0.lock().unwrap();
        state.rate = rate;
        if let Some(session) = &state.session {
            session.set_rate(rate);
        }
    }

    pub fn position(&self) -> i64 {
        self.0
            .lock()
            .unwrap()
            .session
            .as_ref()
            .map_or(-1, Session::position)
    }

    pub fn queued(&self) -> Result<u64, PlaybackError> {
        self.0
            .lock()
            .unwrap()
            .session
            .as_ref()
            .map_or(Ok(0), |session| {
                session.queued().map_err(PlaybackError::output)
            })
    }

    pub fn pause(&self) {
        self.0.lock().unwrap().gate.pause();
    }

    pub fn resume(&self) {
        self.0.lock().unwrap().gate.resume();
    }

    pub fn stop(&self) {
        let mut state = self.0.lock().unwrap();
        state.session = None;
        state.gate = Gate::default();
    }

    pub fn seal(&self) {
        if let Some(session) = &self.0.lock().unwrap().session {
            session.seal();
        }
    }

    pub fn drained(&self) -> Result<bool, PlaybackError> {
        self.0
            .lock()
            .unwrap()
            .session
            .as_ref()
            .map_or(Ok(true), |session| {
                session.drained().map_err(PlaybackError::output)
            })
    }
}
