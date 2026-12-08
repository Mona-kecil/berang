//! The reader shared by native frontends. The UI sends commands, fulfills platform requests, and renders events.
//! See model/Player.tla, model/Warm.tla, model/Preload.tla and model/Jump.tla.

mod machine;
mod runtime;
mod speech;

pub use runtime::{Options, Session};
pub use speech::VoicePaths;

use berang_text::speakable::SourceSpan;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    Phonon,
    Kitten,
    Pocket,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Voice {
    pub engine: Engine,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    Accessibility,
    ScreenRecording,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub message: String,
    pub permission: Option<Permission>,
    pub transient: bool,
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self {
            message,
            permission: None,
            transient: false,
        }
    }
}

/// A selection located in the frontend's copy of the page (model/Jump.tla, InCopy).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    pub page: u64,
    pub block: u32,
    pub text: String,
}

/// The portable part of a copied page. The frontend keeps the corresponding geometry, keyed by the request ID.
#[derive(Clone, Debug)]
pub struct Page {
    pub title: String,
    pub subtitle: Option<String>,
    pub key: Option<String>,
    pub blocks: Vec<String>,
    pub start: u32,
    pub resume: bool,
    pub selection: Option<Selection>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Idle,
    Downloading,
    Loading,
    Recognizing,
    Playing,
    Paused,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Staged {
    pub path: String,
    pub title: String,
    pub start: u32,
    pub total: u32,
    pub resumed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reading {
    pub page: u64,
    pub title: String,
    pub subtitle: Option<String>,
    pub file: bool,
    pub typed: bool,
    pub block: u32,
    pub total: u32,
    pub resumed_at: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadFailure {
    pub engine: Engine,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub status: Status,
    pub failure: Option<Failure>,
    pub speed: f32,
    pub keep_seconds: u32,
    pub voice: Voice,
    pub pace: Option<f64>,
    pub has_read: bool,
    pub downloading: Option<Engine>,
    pub downloading_voice: Option<String>,
    pub download: Option<f64>,
    pub download_error: Option<DownloadFailure>,
    pub previewing: Option<Voice>,
    pub staging_title: Option<String>,
    pub staged: Option<Staged>,
    pub file_error: Option<String>,
    pub reading: Option<Reading>,
    /// The session is authorizing, capturing, loading, installing, or speaking. A paused read, a failure, and a
    /// background preload are not work. The runtime refreshes this before each snapshot it publishes.
    pub working: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Window,
    Area,
    /// A frontend already recorded the target of this window read. The tag travels through preparation.
    WindowRequest(u64),
}

/// A voice selection can be silent, or can play a clip with a synthesized sample as fallback.
#[derive(Clone, Debug)]
pub enum VoiceChoice {
    Silent(Voice),
    Audition { voice: Voice, clip: Option<String> },
}

/// Requests and replies from the frontend. Reply IDs come from the matching event (model/Player.tla, Live).
#[derive(Debug)]
pub enum Command {
    PlayPause,
    ReadShortcut(Option<Selection>),
    ReadWindow(u64),
    ReadWindowShortcut(u64),
    OpenArea,
    ReadText(String),
    Stop,
    Move(i32),
    StartOver,
    Speed(f32),
    Nudge(f32),
    KeepReady(u32),
    Choose {
        voice: Voice,
        clip: Option<String>,
    },
    SelectVoice(Voice),
    Preview {
        voice: Voice,
        clip: String,
    },
    StopPreview,
    ClipFinished {
        id: u64,
        played: bool,
    },
    Download {
        engine: Engine,
        then: Option<VoiceChoice>,
    },
    Stage {
        path: String,
        title: String,
    },
    Staged {
        id: u64,
        result: Result<Page, String>,
    },
    ReadStaged {
        from_start: bool,
    },
    ClearStaged,
    Authorized {
        id: u64,
        result: Result<(), Failure>,
    },
    Recognizing {
        id: u64,
    },
    Captured {
        id: u64,
        result: Result<Option<Page>, Failure>,
    },
    AccessibilityGranted,
    /// Load the chosen engine in the background while idle (model/Preload.tla).
    Preload,
}

/// Events are delivered in order on the session thread. A frontend dispatches them to its UI executor.
#[derive(Clone, Debug)]
pub enum Event {
    Snapshot(Box<Snapshot>),
    Authorize {
        id: u64,
        source: Source,
    },
    Capture {
        id: u64,
        source: Source,
    },
    CancelCapture,
    Parse {
        id: u64,
        path: String,
    },
    CancelParse,
    PlayClip {
        id: u64,
        path: String,
    },
    StopClip {
        id: u64,
    },
    Began {
        app: bool,
    },
    Jumped,
    Scroll {
        page: u64,
        block: u32,
    },
    Highlight {
        page: u64,
        block: u32,
        sentence: SourceSpan,
        word: Option<SourceSpan>,
    },
    HideHighlight,
    DiscardPage,
    Positions(Vec<u8>),
}

pub fn speed_step(speed: f32) -> f32 {
    if speed.is_finite() {
        (speed * 10.0).round().clamp(5.0, 30.0) / 10.0
    } else {
        1.0
    }
}
