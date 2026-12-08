//! The transitions in model/Player.tla, model/Warm.tla, model/Preload.tla and model/Jump.tla.

use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use berang_text::files::typed_text_blocks;
use berang_text::positions::{DEFAULT_LIMIT, Positions, SavedPosition};

use crate::speech::Heard;
use crate::*;

#[derive(Clone)]
enum Request {
    Capture(Source),
    File {
        id: u64,
        page: Arc<Page>,
        from_start: bool,
    },
    Text(String),
    Continue,
    Audition {
        clip: Option<String>,
    },
    Install {
        engine: Engine,
        then: Option<VoiceChoice>,
    },
}

struct BackgroundLoad {
    id: u64,
    voice: Voice,
}

enum ParallelCapture {
    None,
    Running { recognizing: bool },
    Ready(Page),
}

enum Work {
    Authorizing(Source),
    Downloading(Request),
    Loading {
        request: Request,
        load_id: u64,
        requested_voice: String,
        capture: ParallelCapture,
    },
    Capturing(Source),
    WaitingForClip(u64),
    Playing {
        drained: bool,
    },
    Sampling,
}

struct ReadingPage {
    id: u64,
    page: Arc<Page>,
    block: u32,
    file: bool,
    typed: bool,
    resumed_at: Option<u32>,
    seen: Option<Selection>,
}

pub(crate) enum Effect {
    Ui(Box<Event>),
    Install {
        id: u64,
        engine: Engine,
    },
    Load {
        id: u64,
        voice: Voice,
    },
    CancelLoad,
    Release,
    Play {
        id: u64,
        page: Arc<Page>,
        first: u32,
        reading: bool,
    },
    Pause,
    Resume,
    StopSound,
    Rate(f32),
    Condition(String),
}

pub(crate) struct Machine {
    pub snapshot: Snapshot,
    pub effects: Vec<Effect>,
    pub warm: Option<(u64, Instant)>,
    pub failure_deadline: Option<Instant>,
    serial: u64,
    id: u64,
    warm_id: u64,
    work: Option<Work>,
    preloading: Option<BackgroundLoad>,
    pending: Option<Request>,
    loaded: Option<Engine>,
    reading: Option<ReadingPage>,
    stage_id: u64,
    staged_page: Option<Arc<Page>>,
    clip: Option<u64>,
    clip_played: Option<bool>,
    positions: Positions,
    heard: Option<Heard>,
    measured: Option<(Voice, usize, usize)>,
}

impl Machine {
    pub fn new(voice: Voice, speed: f32, keep: u32, has_read: bool, stored: Option<&[u8]>) -> Self {
        Self {
            snapshot: Snapshot {
                status: Status::Idle,
                failure: None,
                speed: speed_step(speed),
                keep_seconds: keep,
                voice,
                pace: None,
                has_read,
                downloading: None,
                downloading_voice: None,
                download: None,
                download_error: None,
                previewing: None,
                staging_title: None,
                staged: None,
                file_error: None,
                reading: None,
                working: false,
            },
            effects: Vec::new(),
            warm: None,
            failure_deadline: None,
            serial: 0,
            id: 0,
            warm_id: 0,
            work: None,
            preloading: None,
            pending: None,
            loaded: None,
            reading: None,
            stage_id: 0,
            staged_page: None,
            clip: None,
            clip_played: None,
            positions: Positions::from_json(stored, DEFAULT_LIMIT),
            heard: None,
            measured: None,
        }
    }

    pub fn command(&mut self, command: Command, installed: impl Fn(Engine) -> bool) {
        let before = self.warm_key();
        match command {
            Command::PlayPause => self.play_pause(&installed),
            Command::ReadShortcut(selected) => {
                if !self.jump(selected, &installed) {
                    self.play_pause(&installed);
                }
            }
            // MainWindow.tla, ReadOriginalTarget: a later UI request cannot change this target.
            Command::ReadWindow(tag) => {
                self.open(Request::Capture(Source::WindowRequest(tag)), &installed);
            }
            // ReadShortcut.tla, StopOnSecondPress. Authorizing and picking also count as a read.
            Command::ReadWindowShortcut(tag) => {
                if self.work.is_some()
                    || matches!(self.snapshot.status, Status::Playing | Status::Paused)
                {
                    self.stop();
                } else {
                    self.open(Request::Capture(Source::WindowRequest(tag)), &installed);
                }
            }
            Command::OpenArea => self.open(Request::Capture(Source::Area), &installed),
            Command::ReadText(text) => self.open(Request::Text(text), &installed),
            Command::Stop => self.stop(),
            Command::Move(delta) => {
                if let Some(read) = self.reading.as_ref() {
                    let index = i64::from(read.block) + i64::from(delta);
                    let block = index.clamp(0, read.page.blocks.len() as i64 - 1) as u32;
                    self.move_to(block, &installed);
                }
            }
            Command::StartOver => {
                if let Some(read) = self.reading.as_ref() {
                    self.move_to(if read.file { read.page.start } else { 0 }, &installed);
                }
            }
            Command::Speed(speed) => self.set_speed(speed),
            Command::Nudge(delta) => self.set_speed(self.snapshot.speed + delta),
            Command::KeepReady(seconds) => self.snapshot.keep_seconds = seconds,
            Command::Choose { voice, clip } => {
                self.choose(VoiceChoice::Audition { voice, clip }, &installed);
            }
            Command::SelectVoice(voice) => self.choose(VoiceChoice::Silent(voice), &installed),
            Command::Preview { voice, clip } => {
                if !self.preparing() {
                    self.stop();
                }
                self.play_clip(voice, clip);
            }
            Command::StopPreview => {
                self.stop_clip();
                if matches!(self.work, Some(Work::Sampling | Work::WaitingForClip(_))) {
                    self.stop();
                }
            }
            Command::ClipFinished { id, played } if self.clip == Some(id) => {
                self.clip_played = Some(played);
                self.clip = None;
                self.snapshot.previewing = None;
                if matches!(self.work, Some(Work::WaitingForClip(waiting)) if waiting == id) {
                    self.work = None;
                    if !played {
                        self.sample();
                    }
                }
            }
            Command::Download { engine, then } => {
                if !installed(engine)
                    && matches!(self.snapshot.status, Status::Idle | Status::Failed)
                {
                    self.open(Request::Install { engine, then }, &installed);
                }
            }
            Command::Stage { path, title } => {
                self.clear_staged();
                self.snapshot.staging_title = Some(title);
                self.emit(Event::Parse {
                    id: self.stage_id,
                    path,
                });
            }
            Command::Staged { id, result }
                if id == self.stage_id && self.snapshot.staging_title.is_some() =>
            {
                self.staged(result)
            }
            Command::ReadStaged { from_start } => {
                if let Some(page) = self.staged_page.clone() {
                    self.open(
                        Request::File {
                            id: self.stage_id,
                            page,
                            from_start,
                        },
                        &installed,
                    );
                }
            }
            Command::ClearStaged => self.clear_staged(),
            Command::Authorized { id, result } if id == self.id => {
                if let Some(Work::Authorizing(source)) = self.work {
                    match result {
                        Ok(()) => self.prepare(Request::Capture(source), &installed),
                        Err(error) => self.fail(error),
                    }
                }
            }
            Command::Recognizing { id } if id == self.id => {
                if matches!(self.work, Some(Work::Capturing(_))) {
                    self.snapshot.status = Status::Recognizing;
                } else if let Some(Work::Loading {
                    capture: ParallelCapture::Running { recognizing },
                    ..
                }) = &mut self.work
                {
                    *recognizing = true;
                }
            }
            Command::Captured { id, result } if id == self.id => match &mut self.work {
                Some(Work::Capturing(source)) => {
                    let app = matches!(source, Source::Window);
                    match result {
                        Ok(Some(page)) => self.set_page(page.into(), false, false, false, app),
                        Ok(None) => self.stop(),
                        Err(error) => self.fail(error),
                    }
                }
                Some(Work::Loading {
                    capture: capture @ ParallelCapture::Running { .. },
                    ..
                }) => match result {
                    Ok(Some(page)) => *capture = ParallelCapture::Ready(page),
                    Ok(None) => self.stop(),
                    Err(error) => self.fail(error),
                },
                _ => {}
            },
            Command::AccessibilityGranted
                if self
                    .snapshot
                    .failure
                    .as_ref()
                    .and_then(|error| error.permission)
                    == Some(Permission::Accessibility) =>
            {
                self.stop();
            }
            // Preload.tla, StartPreload and PreloadKeepsIdle: load in the background without leaving Idle.
            Command::Preload => {
                let engine = self.snapshot.voice.engine;
                if self.snapshot.status == Status::Idle
                    && self.work.is_none()
                    && self.preloading.is_none()
                    && self.loaded != Some(engine)
                    && installed(engine)
                {
                    self.release();
                    let id = self.ticket();
                    let voice = self.snapshot.voice.clone();
                    self.preloading = Some(BackgroundLoad {
                        id,
                        voice: voice.clone(),
                    });
                    self.effects.push(Effect::Load { id, voice });
                }
            }
            _ => {}
        }
        self.update_warm(before);
    }

    /// Whether the session is busy for the user. The frontend holds its App Nap opt-out only while this is true.
    pub fn working(&self) -> bool {
        match self.work {
            None => false,
            Some(Work::Playing { .. }) => self.snapshot.status == Status::Playing,
            Some(_) => true,
        }
    }

    fn emit(&mut self, event: Event) {
        self.effects.push(Effect::Ui(Box::new(event)));
    }

    fn ticket(&mut self) -> u64 {
        self.serial += 1;
        self.serial
    }

    fn preparing(&self) -> bool {
        matches!(self.snapshot.status, Status::Downloading | Status::Loading)
    }

    /// Player.tla, Live and Cancelled. Change the ticket before cancelling platform work or audio.
    fn cancel(&mut self, hide: bool) {
        self.id = self.ticket();
        let had_loading = matches!(self.work, Some(Work::Loading { .. }));
        self.work = None;
        if had_loading {
            self.effects.push(Effect::CancelLoad);
        }
        if self
            .preloading
            .as_ref()
            .is_some_and(|load| load.voice.engine != self.snapshot.voice.engine)
        {
            self.preloading = None;
            self.effects.push(Effect::CancelLoad);
        }
        self.failure_deadline = None;
        self.snapshot.download = None;
        self.snapshot.downloading = None;
        self.snapshot.downloading_voice = None;
        self.heard = None;
        self.stop_clip();
        self.effects.push(Effect::StopSound);
        self.emit(Event::CancelCapture);
        if hide {
            self.emit(Event::HideHighlight);
        }
    }

    fn stop(&mut self) {
        self.cancel(true);
        self.pending = None;
        self.reading = None;
        self.snapshot.reading = None;
        self.emit(Event::DiscardPage);
        self.snapshot.failure = None;
        self.snapshot.status = Status::Idle;
    }

    fn fail(&mut self, failure: Failure) {
        self.stop();
        if failure.transient {
            self.failure_deadline = Some(Instant::now() + Duration::from_secs(4));
        }
        self.snapshot.failure = Some(failure);
        self.snapshot.status = Status::Failed;
    }

    /// Player.tla, YouOpen. Preparation holds the latest request; reading and OCR are replaceable.
    fn open(&mut self, request: Request, installed: &impl Fn(Engine) -> bool) {
        if self.preparing() {
            self.pending = Some(request);
            self.supersede_capture();
        } else {
            self.stop();
            self.begin(request, installed);
        }
    }

    /// Preload.tla, QueuedGetsNewId. A request waiting for the load replaces the read whose capture runs beside it.
    /// Give it a new id so that capture, empty, failed or not, cannot stop or fail the waiting request.
    fn supersede_capture(&mut self) {
        let Some(Work::Loading { capture, .. }) = &mut self.work else {
            return;
        };
        let ready = match std::mem::replace(capture, ParallelCapture::None) {
            ParallelCapture::None => return,
            ParallelCapture::Running { .. } => false,
            ParallelCapture::Ready(_) => true,
        };
        self.id = self.ticket();
        self.emit(Event::CancelCapture);
        if ready {
            self.emit(Event::DiscardPage);
        }
    }

    fn begin(&mut self, request: Request, installed: &impl Fn(Engine) -> bool) {
        if let Request::Capture(source) = request {
            self.work = Some(Work::Authorizing(source));
            self.snapshot.status = Status::Idle;
            self.emit(Event::Authorize {
                id: self.id,
                source,
            });
        } else {
            self.prepare(request, installed);
        }
    }

    fn prepare(&mut self, request: Request, installed: &impl Fn(Engine) -> bool) {
        let engine = match &request {
            Request::Install { engine, then } => {
                if self
                    .snapshot
                    .download_error
                    .as_ref()
                    .is_some_and(|error| error.engine == *engine)
                {
                    self.snapshot.download_error = None;
                }
                self.snapshot.downloading_voice = then.as_ref().map(|choice| match choice {
                    VoiceChoice::Silent(voice) | VoiceChoice::Audition { voice, .. } => {
                        voice.name.clone()
                    }
                });
                *engine
            }
            _ => self.snapshot.voice.engine,
        };
        if !installed(engine) {
            self.snapshot.status = Status::Downloading;
            self.snapshot.downloading = Some(engine);
            self.snapshot.download = Some(0.0);
            self.work = Some(Work::Downloading(request));
            self.effects.push(Effect::Install {
                id: self.id,
                engine,
            });
        } else if self.loaded != Some(engine) {
            self.snapshot.status = Status::Loading;
            // Preload.tla: adopt an in-flight preload for the same engine instead of restarting it.
            let (load_id, requested_voice) = if let Some(preload) =
                self.preloading.take_if(|load| load.voice.engine == engine)
            {
                (preload.id, preload.voice.name)
            } else {
                if self.preloading.take().is_some() {
                    self.effects.push(Effect::CancelLoad);
                }
                self.release();
                let voice = self.snapshot.voice.clone();
                let name = voice.name.clone();
                self.effects.push(Effect::Load { id: self.id, voice });
                (self.id, name)
            };
            // Preload.tla: capture window text in parallel with voice loading.
            let capture = if let Some(source) = window_capture_source(&request) {
                self.stop_clip();
                self.emit(Event::Capture {
                    id: self.id,
                    source,
                });
                ParallelCapture::Running { recognizing: false }
            } else {
                ParallelCapture::None
            };
            self.work = Some(Work::Loading {
                request,
                load_id,
                requested_voice,
                capture,
            });
        } else {
            self.ready(request);
        }
    }

    pub fn progress(&mut self, id: u64, fraction: f64) {
        if id == self.id && matches!(self.work, Some(Work::Downloading(_))) {
            self.snapshot.download = Some(fraction);
        }
    }

    /// Player.tla, DownloadFinishesOf and DownloadFailsOf.
    pub fn installed(
        &mut self,
        id: u64,
        engine: Engine,
        result: Result<(), String>,
        installed: &impl Fn(Engine) -> bool,
    ) {
        if id != self.id {
            return;
        }
        let Some(Work::Downloading(request)) = self.work.take() else {
            return;
        };
        let before = self.warm_key();
        self.snapshot.downloading = None;
        self.snapshot.downloading_voice = None;
        self.snapshot.download = None;
        let pending = self.pending.take();
        match result {
            Ok(()) => {
                if let Some(latest) = pending {
                    self.begin(latest, installed);
                } else if let Request::Install { then, .. } = request {
                    self.snapshot.status = Status::Idle;
                    if let Some(choice) = then {
                        self.choose(choice, installed);
                    }
                } else {
                    self.prepare(request, installed);
                }
            }
            Err(message) => {
                if pending.is_none() && matches!(request, Request::Install { .. }) {
                    self.snapshot.download_error = Some(DownloadFailure { engine, message });
                    self.snapshot.status = Status::Idle;
                } else {
                    self.fail(message.into());
                }
            }
        }
        self.update_warm(before);
    }

    /// Player.tla, LoadFinishesOf; Preload.tla, LoadFinishes. A replaced load cannot publish its voice or resume a request.
    pub fn loaded(
        &mut self,
        id: u64,
        voice: Result<Voice, String>,
        installed: &impl Fn(Engine) -> bool,
    ) -> bool {
        if self.preloading.as_ref().is_some_and(|load| load.id == id) {
            let preload = self.preloading.take().unwrap();
            let before = self.warm_key();
            let accepted = match voice {
                Ok(voice)
                    if voice.engine == self.snapshot.voice.engine
                        && voice.engine == preload.voice.engine =>
                {
                    self.loaded = Some(voice.engine);
                    if self.snapshot.voice.name == preload.voice.name {
                        self.snapshot.voice = voice;
                    }
                    true
                }
                _ => false,
            };
            self.update_warm(before);
            return accepted;
        }
        if !matches!(self.work, Some(Work::Loading { load_id, .. }) if load_id == id) {
            return false;
        }
        let Some(Work::Loading {
            request,
            requested_voice,
            capture,
            ..
        }) = self.work.take()
        else {
            return false;
        };
        let before = self.warm_key();
        let accepted = match voice {
            Ok(voice) if voice.engine == self.snapshot.voice.engine => {
                self.loaded = Some(voice.engine);
                if self.snapshot.voice.name == requested_voice {
                    self.snapshot.voice = voice;
                }
                if let Some(latest) = self.pending.take() {
                    self.stop_clip();
                    self.begin(latest, installed);
                } else {
                    match (request, capture) {
                        (Request::Capture(source), ParallelCapture::Ready(page)) => {
                            let app = matches!(source, Source::Window);
                            self.set_page(page.into(), false, false, false, app);
                        }
                        (Request::Capture(source), ParallelCapture::Running { recognizing }) => {
                            self.stop_clip();
                            self.snapshot.status = if recognizing {
                                Status::Recognizing
                            } else {
                                Status::Idle
                            };
                            self.work = Some(Work::Capturing(source));
                        }
                        (request, _) => self.ready(request),
                    }
                }
                true
            }
            Ok(_) => {
                self.fail(
                    "The chosen voice changed while its engine was loading."
                        .to_string()
                        .into(),
                );
                false
            }
            Err(message) => {
                self.fail(message.into());
                false
            }
        };
        self.update_warm(before);
        accepted
    }

    fn ready(&mut self, request: Request) {
        match request {
            Request::Capture(source) => {
                self.stop_clip();
                self.snapshot.status = Status::Idle;
                self.work = Some(Work::Capturing(source));
                self.emit(Event::Capture {
                    id: self.id,
                    source,
                });
            }
            Request::File {
                id,
                page,
                from_start,
            } => {
                self.set_page(page, true, false, from_start, false);
                if self.stage_id == id && self.snapshot.status == Status::Playing {
                    self.clear_staged();
                }
            }
            Request::Text(text) => {
                let blocks = typed_text_blocks(&text)
                    .into_iter()
                    .map(|block| block.text)
                    .collect();
                self.set_page(
                    Page {
                        title: "Sample text".into(),
                        subtitle: None,
                        key: None,
                        blocks,
                        start: 0,
                        resume: false,
                        selection: None,
                    }
                    .into(),
                    false,
                    true,
                    false,
                    false,
                );
            }
            Request::Continue => self.play(),
            Request::Audition { clip } => {
                self.snapshot.status = Status::Idle;
                if clip.is_none() || self.clip_played == Some(false) {
                    self.sample();
                } else if let Some(clip) = self.clip {
                    self.work = Some(Work::WaitingForClip(clip));
                }
            }
            Request::Install { .. } => self.snapshot.status = Status::Idle,
        }
    }

    /// Player.tla, YouChooseVoiceNow. Same-engine voice changes affect the next synthesized sentence.
    fn choose(&mut self, choice: VoiceChoice, installed: &impl Fn(Engine) -> bool) {
        let (voice, audition) = match choice {
            VoiceChoice::Silent(voice) => (voice, None),
            VoiceChoice::Audition { voice, clip } => (voice, Some(Request::Audition { clip })),
        };
        if !installed(voice.engine) {
            return;
        }
        let switching = voice.engine != self.snapshot.voice.engine;
        self.snapshot.voice = voice.clone();
        self.snapshot.pace = None;
        self.measured = None;
        match self.snapshot.status {
            Status::Playing | Status::Paused if !switching => {
                self.effects.push(Effect::Condition(voice.name));
            }
            Status::Downloading => {
                if let Some(Request::Audition { clip: Some(clip) }) = audition {
                    self.play_clip(voice, clip);
                }
            }
            _ => {
                let waiting = if let Some(Work::Loading {
                    request: active, ..
                }) = &self.work
                {
                    self.pending.take().or_else(|| {
                        (!matches!(active, Request::Audition { .. })).then(|| active.clone())
                    })
                } else {
                    None
                };
                // Continue needs the current page and position after the new engine is ready.
                self.cancel(!matches!(waiting, Some(Request::Continue)));
                if !matches!(waiting, Some(Request::Continue)) {
                    self.reading = None;
                    self.snapshot.reading = None;
                    self.emit(Event::DiscardPage);
                }
                self.pending = waiting;
                self.snapshot.failure = None;
                self.snapshot.status = Status::Idle;
                if let Some(Request::Audition { clip: Some(path) }) = audition.as_ref() {
                    self.play_clip(voice, path.clone());
                }
                if let Some(audition) = audition {
                    self.prepare(audition, installed);
                } else if switching {
                    self.release();
                }
                if !self.preparing()
                    && let Some(latest) = self.pending.take()
                {
                    self.cancel(false);
                    self.begin(latest, installed);
                }
            }
        }
    }

    fn play_clip(&mut self, voice: Voice, path: String) {
        self.stop_clip();
        let id = self.ticket();
        self.clip = Some(id);
        self.clip_played = None;
        self.snapshot.previewing = Some(voice);
        self.emit(Event::PlayClip { id, path });
    }

    fn stop_clip(&mut self) {
        if let Some(id) = self.clip.take() {
            self.emit(Event::StopClip { id });
        }
        self.snapshot.previewing = None;
    }

    fn sample(&mut self) {
        let page = Page {
            title: String::new(),
            subtitle: None,
            key: None,
            blocks: vec![berang_text::VOICE_SAMPLE_TEXT.into()],
            start: 0,
            resume: false,
            selection: None,
        };
        self.work = Some(Work::Sampling);
        self.effects.push(Effect::Play {
            id: self.id,
            page: page.into(),
            first: 0,
            reading: false,
        });
    }

    /// Player.tla, YouDropFile and YouClearStaged. Staging has a ticket independent of playback.
    fn clear_staged(&mut self) {
        self.stage_id = self.ticket();
        self.emit(Event::CancelParse);
        self.snapshot.staging_title = None;
        self.snapshot.staged = None;
        self.snapshot.file_error = None;
        self.staged_page = None;
    }

    fn staged(&mut self, result: Result<Page, String>) {
        self.snapshot.staging_title = None;
        match result {
            Ok(page) if !page.blocks.is_empty() => {
                let start = self.saved_start(&page);
                self.snapshot.staged = Some(Staged {
                    path: page.key.clone().unwrap_or_default(),
                    title: page.title.clone(),
                    start,
                    total: page.blocks.len() as u32,
                    resumed: start != page.start,
                });
                self.staged_page = Some(page.into());
            }
            Ok(_) => self.snapshot.file_error = Some("The file has no text to read.".into()),
            Err(error) => self.snapshot.file_error = Some(error),
        }
    }

    fn saved_start(&self, page: &Page) -> u32 {
        page.key
            .as_ref()
            .and_then(|key| self.positions.resume(key, &page.blocks))
            .map_or(
                page.start.min(page.blocks.len().saturating_sub(1) as u32),
                |at| at as u32,
            )
    }

    fn set_page(&mut self, page: Arc<Page>, file: bool, typed: bool, from_start: bool, app: bool) {
        if page.blocks.is_empty() {
            let message = if typed {
                "Type something to read."
            } else {
                "The page has no text to read."
            };
            self.fail(message.to_string().into());
            return;
        }
        let start = page.start.min(page.blocks.len() as u32 - 1);
        let block = if page.resume && !from_start {
            self.saved_start(&page)
        } else {
            start
        };
        let seen = page
            .selection
            .clone()
            .filter(|selection| selection.page == self.id);
        self.reading = Some(ReadingPage {
            id: self.id,
            page,
            block,
            file,
            typed,
            seen,
            resumed_at: (block != start).then_some(block),
        });
        self.emit(Event::Began { app });
        self.play();
    }

    /// Jump.tla, Remember and AskReadPage. The supplied selection must belong to the page being read.
    fn jump(&mut self, selected: Option<Selection>, installed: &impl Fn(Engine) -> bool) -> bool {
        if !matches!(self.snapshot.status, Status::Playing | Status::Paused) {
            return false;
        }
        let Some(read) = self.reading.as_mut() else {
            return false;
        };
        let Some(selection) = selected.filter(|s| {
            s.page == read.id
                && (s.block as usize) < read.page.blocks.len()
                && !s.text.is_empty()
                && Some(s) != read.seen.as_ref()
        }) else {
            return false;
        };
        let block = selection.block;
        read.seen = Some(selection);
        self.move_to(block, installed);
        self.emit(Event::Jumped);
        true
    }

    /// Warm.tla, Reload. An evicted pause goes through preparation with the same page and block.
    fn play_pause(&mut self, installed: &impl Fn(Engine) -> bool) {
        match self.snapshot.status {
            Status::Playing => {
                self.effects.push(Effect::Pause);
                self.snapshot.status = Status::Paused;
            }
            Status::Paused if self.loaded == Some(self.snapshot.voice.engine) => {
                self.effects.push(Effect::Resume);
                self.snapshot.status = Status::Playing;
                if matches!(self.work, Some(Work::Playing { drained: true })) {
                    self.finished(self.id, Ok(()));
                }
            }
            Status::Paused => self.prepare(Request::Continue, installed),
            _ => self.open(Request::Capture(Source::Window), installed),
        }
    }

    fn move_to(&mut self, block: u32, installed: &impl Fn(Engine) -> bool) {
        if !matches!(self.snapshot.status, Status::Playing | Status::Paused) {
            return;
        }
        if let Some(read) = &mut self.reading {
            read.block = block.min(read.page.blocks.len() as u32 - 1);
            read.resumed_at = None;
        }
        self.cancel(true);
        self.prepare(Request::Continue, installed);
    }

    fn play(&mut self) {
        self.stop_clip();
        let Some(read) = &self.reading else {
            return;
        };
        self.effects.push(Effect::Play {
            id: self.id,
            page: Arc::clone(&read.page),
            first: read.block,
            reading: true,
        });
        self.snapshot.status = Status::Playing;
        self.snapshot.has_read = true;
        self.work = Some(Work::Playing { drained: false });
        self.block_started();
    }

    fn set_speed(&mut self, speed: f32) {
        self.snapshot.speed = speed_step(speed);
        self.effects.push(Effect::Rate(self.snapshot.speed));
    }

    /// Warm.tla, Arm and Recheck. A new request, sample, or setting invalidates an already-woken timer.
    fn warm_key(&self) -> (Status, Option<Engine>, bool, u32, u64) {
        (
            self.snapshot.status,
            self.loaded,
            matches!(self.work, Some(Work::Sampling)),
            self.snapshot.keep_seconds,
            self.id,
        )
    }

    fn can_release(&self) -> bool {
        self.loaded.is_some()
            && self.snapshot.keep_seconds != 0
            && matches!(self.snapshot.status, Status::Idle | Status::Paused)
            && !matches!(
                self.work,
                Some(
                    Work::Authorizing(_)
                        | Work::Capturing(_)
                        | Work::Sampling
                        | Work::WaitingForClip(_)
                )
            )
    }

    fn update_warm(&mut self, before: (Status, Option<Engine>, bool, u32, u64)) {
        if before != self.warm_key() || (!self.can_release() && self.warm.is_some()) {
            self.warm_id += 1;
            self.warm = self.can_release().then(|| {
                (
                    self.warm_id,
                    Instant::now() + Duration::from_secs(self.snapshot.keep_seconds.into()),
                )
            });
        } else if self.warm.is_none() && self.can_release() {
            self.warm_id += 1;
            self.warm = Some((
                self.warm_id,
                Instant::now() + Duration::from_secs(self.snapshot.keep_seconds.into()),
            ));
        }
    }

    pub fn dismiss_failure(&mut self, now: Instant) {
        if self
            .failure_deadline
            .is_some_and(|deadline| deadline <= now)
        {
            let before = self.warm_key();
            self.stop();
            self.update_warm(before);
        }
    }

    pub fn warm_expired(&mut self, id: u64) {
        if !self.can_release() || self.warm.map(|(id, _)| id) != Some(id) {
            return;
        }
        self.warm = None;
        if self.snapshot.status == Status::Paused {
            self.cancel(false);
        }
        self.release();
    }

    fn release(&mut self) {
        if self.loaded.take().is_some() {
            self.effects.push(Effect::Release);
        }
    }

    /// Player.tla, FollowsWhatYouHear. Progress and highlight advance on the playback clock.
    pub fn heard(&mut self, heard: Heard) {
        if self.heard == Some(heard) || !matches!(self.work, Some(Work::Playing { .. })) {
            return;
        }
        self.heard = Some(heard);
        let Some(read) = &mut self.reading else {
            return;
        };
        let page = read.id;
        if read.block != heard.block {
            read.block = heard.block;
            self.block_started();
        }
        self.emit(Event::Highlight {
            page,
            block: heard.block,
            sentence: heard.sentence,
            word: heard.word,
        });
    }

    fn block_started(&mut self) {
        let Some(read) = &mut self.reading else {
            return;
        };
        let block = read.block;
        let page = read.id;
        if read
            .resumed_at
            .is_some_and(|from| block >= from.saturating_add(2))
        {
            read.resumed_at = None;
        }
        self.snapshot.reading = Some(Reading {
            page,
            title: read.page.title.clone(),
            subtitle: read.page.subtitle.clone(),
            file: read.file,
            typed: read.typed,
            block,
            total: read.page.blocks.len() as u32,
            resumed_at: read.resumed_at,
        });
        if let Some(key) = &read.page.key {
            let date = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs_f64()
                - 978_307_200.0;
            self.positions.remember(
                key,
                SavedPosition::new(block, &read.page.blocks[block as usize], date),
            );
            self.emit(Event::Positions(self.positions.to_json()));
        }
        self.emit(Event::Scroll { page, block });
    }

    pub fn measured(&mut self, id: u64, voice: Voice, words: usize, samples: usize) {
        if id != self.id || voice != self.snapshot.voice {
            return;
        }
        let (_, total_words, total_samples) = self.measured.get_or_insert((voice, 0, 0));
        *total_words += words;
        *total_samples += samples;
        if *total_words >= 8 {
            self.snapshot.pace = Some(
                *total_words as f64 * f64::from(berang_voice::audio::VOICE_RATE) * 60.0
                    / *total_samples as f64,
            );
        }
    }

    /// Player.tla, PageEndsOf and StaleWorkEndsOf.
    pub fn finished(&mut self, id: u64, result: Result<(), String>) {
        if id != self.id {
            return;
        }
        let before = self.warm_key();
        match result {
            Err(error) => self.fail(error.into()),
            Ok(()) if matches!(self.work, Some(Work::Sampling)) => self.stop(),
            Ok(()) if self.snapshot.status == Status::Paused => {
                self.work = Some(Work::Playing { drained: true });
            }
            Ok(()) if matches!(self.work, Some(Work::Playing { .. })) => {
                if let Some(key) = self
                    .reading
                    .as_ref()
                    .and_then(|read| read.page.key.as_ref())
                {
                    self.positions.forget(key);
                    self.emit(Event::Positions(self.positions.to_json()));
                }
                self.stop();
            }
            Ok(()) => {}
        }
        self.update_warm(before);
    }
}

fn window_capture_source(request: &Request) -> Option<Source> {
    match *request {
        Request::Capture(source @ (Source::Window | Source::WindowRequest(_))) => Some(source),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
