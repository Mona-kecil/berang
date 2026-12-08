//! Swift's bindings for the cross-platform player.

use berang_session::{Command, Options, Session, VoiceChoice, VoicePaths, speed_step};
use berang_session::{
    DownloadFailure as SessionDownloadFailure, Engine as SessionEngine, Event as SessionEvent,
    Failure as SessionFailure, Page as SessionPage, Permission as SessionPermission,
    Reading as SessionReading, Selection as SessionSelection, Snapshot as SessionSnapshot,
    Source as SessionSource, Staged as SessionStaged, Status as SessionStatus,
    Voice as SessionVoice,
};
use berang_text::speakable::SourceSpan;

#[uniffi::remote(Enum)]
pub enum SessionEngine {
    Phonon,
    Kitten,
    Pocket,
}

#[uniffi::remote(Record)]
pub struct SessionVoice {
    pub engine: SessionEngine,
    pub name: String,
}

#[uniffi::remote(Enum)]
pub enum SessionPermission {
    Accessibility,
    ScreenRecording,
}

#[uniffi::remote(Record)]
pub struct SessionFailure {
    pub message: String,
    pub permission: Option<SessionPermission>,
    pub transient: bool,
}

#[uniffi::remote(Record)]
pub struct SessionSelection {
    pub page: u64,
    pub block: u32,
    pub text: String,
}

#[uniffi::remote(Record)]
pub struct SessionPage {
    pub title: String,
    pub subtitle: Option<String>,
    pub key: Option<String>,
    pub blocks: Vec<String>,
    pub start: u32,
    pub resume: bool,
    pub selection: Option<SessionSelection>,
}

#[uniffi::remote(Enum)]
pub enum SessionStatus {
    Idle,
    Downloading,
    Loading,
    Recognizing,
    Playing,
    Paused,
    Failed,
}

#[uniffi::remote(Record)]
pub struct SessionStaged {
    pub path: String,
    pub title: String,
    pub start: u32,
    pub total: u32,
    pub resumed: bool,
}

#[uniffi::remote(Record)]
pub struct SessionReading {
    pub page: u64,
    pub title: String,
    pub subtitle: Option<String>,
    pub file: bool,
    pub typed: bool,
    pub block: u32,
    pub total: u32,
    pub resumed_at: Option<u32>,
}

#[uniffi::remote(Record)]
pub struct SessionDownloadFailure {
    pub engine: SessionEngine,
    pub message: String,
}

#[uniffi::remote(Record)]
pub struct SessionSnapshot {
    pub status: SessionStatus,
    pub failure: Option<SessionFailure>,
    pub speed: f32,
    pub keep_seconds: u32,
    pub voice: SessionVoice,
    pub pace: Option<f64>,
    pub has_read: bool,
    pub downloading: Option<SessionEngine>,
    pub downloading_voice: Option<String>,
    pub download: Option<f64>,
    pub download_error: Option<SessionDownloadFailure>,
    pub previewing: Option<SessionVoice>,
    pub staging_title: Option<String>,
    pub staged: Option<SessionStaged>,
    pub file_error: Option<String>,
    pub reading: Option<SessionReading>,
    pub working: bool,
}

#[uniffi::remote(Enum)]
pub enum SessionSource {
    Window,
    Area,
    WindowRequest(u64),
}

#[uniffi::remote(Enum)]
pub enum SessionEvent {
    Snapshot(Box<SessionSnapshot>),
    Authorize {
        id: u64,
        source: SessionSource,
    },
    Capture {
        id: u64,
        source: SessionSource,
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

#[derive(uniffi::Record)]
pub struct SessionOptions {
    pub voice: SessionVoice,
    pub speed: f32,
    pub keep_seconds: u32,
    pub has_read: bool,
    pub positions: Option<Vec<u8>>,
    pub phonon_root: String,
    pub kitten_root: String,
    pub pocket_root: String,
    pub onnx_runtime: Option<String>,
}

#[uniffi::export(callback_interface)]
pub trait SessionObserver: Send + Sync {
    fn receive(&self, event: SessionEvent);
}

#[uniffi::export]
pub fn session_speed_step(speed: f32) -> f32 {
    speed_step(speed)
}

#[derive(uniffi::Object)]
pub struct PlayerSession(Session);

#[uniffi::export]
impl PlayerSession {
    #[uniffi::constructor]
    pub fn new(options: SessionOptions, observer: Box<dyn SessionObserver>) -> Self {
        Self(Session::new(
            Options {
                voice: options.voice,
                speed: options.speed,
                keep_seconds: options.keep_seconds,
                has_read: options.has_read,
                positions: options.positions,
                paths: VoicePaths {
                    phonon: options.phonon_root.into(),
                    kitten: options.kitten_root.into(),
                    pocket: options.pocket_root.into(),
                    runtime: options.onnx_runtime.map(Into::into),
                    ocr: None,
                },
            },
            move |event| observer.receive(event),
        ))
    }

    pub fn play_pause(&self) {
        self.0.send(Command::PlayPause);
    }

    pub fn read_shortcut(&self, selection: Option<SessionSelection>) {
        self.0.send(Command::ReadShortcut(selection));
    }

    pub fn open_area(&self) {
        self.0.send(Command::OpenArea);
    }

    pub fn read_text(&self, text: String) {
        self.0.send(Command::ReadText(text));
    }

    pub fn stop(&self) {
        self.0.send(Command::Stop);
    }

    pub fn skip(&self, delta: i32) {
        self.0.send(Command::Move(delta));
    }

    pub fn start_over(&self) {
        self.0.send(Command::StartOver);
    }

    pub fn set_speed(&self, speed: f32) {
        self.0.send(Command::Speed(speed));
    }

    pub fn nudge(&self, delta: f32) {
        self.0.send(Command::Nudge(delta));
    }

    pub fn keep_ready(&self, seconds: u32) {
        self.0.send(Command::KeepReady(seconds));
    }

    pub fn choose(&self, voice: SessionVoice, clip: Option<String>) {
        self.0.send(Command::Choose { voice, clip });
    }

    pub fn preview(&self, voice: SessionVoice, clip: String) {
        self.0.send(Command::Preview { voice, clip });
    }

    pub fn stop_preview(&self) {
        self.0.send(Command::StopPreview);
    }

    pub fn clip_finished(&self, id: u64, played: bool) {
        self.0.send(Command::ClipFinished { id, played });
    }

    pub fn download(
        &self,
        engine: SessionEngine,
        then: Option<SessionVoice>,
        clip: Option<String>,
    ) {
        self.0.send(Command::Download {
            engine,
            then: then.map(|voice| VoiceChoice::Audition { voice, clip }),
        });
    }

    pub fn stage(&self, path: String, title: String) {
        self.0.send(Command::Stage { path, title });
    }

    pub fn staged(&self, id: u64, page: Option<SessionPage>, error: String) {
        self.0.send(Command::Staged {
            id,
            result: page.ok_or(error),
        });
    }

    pub fn read_staged(&self, from_start: bool) {
        self.0.send(Command::ReadStaged { from_start });
    }

    pub fn clear_staged(&self) {
        self.0.send(Command::ClearStaged);
    }

    pub fn authorized(&self, id: u64, error: Option<SessionFailure>) {
        self.0.send(Command::Authorized {
            id,
            result: error.map_or(Ok(()), Err),
        });
    }

    pub fn recognizing(&self, id: u64) {
        self.0.send(Command::Recognizing { id });
    }

    pub fn captured(&self, id: u64, page: Option<SessionPage>, error: Option<SessionFailure>) {
        self.0.send(Command::Captured {
            id,
            result: error.map_or(Ok(page), Err),
        });
    }

    pub fn accessibility_granted(&self) {
        self.0.send(Command::AccessibilityGranted);
    }
}
