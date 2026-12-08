//! GPUI services for the shared session. The session owns playback, staging, and request order.

use std::path::Path;
use std::time::Instant;

use berang_session::{Command, Event, Failure, Options, Page, Session, Source};
use berang_voice::audio::Gate;
use gpui::App;

use crate::{data::Data, files, voices};

pub(crate) enum Reply {
    Session(Box<Event>),
    Captured(u64, Result<Option<Page>, Failure>),
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    Recognizing(u64),
    #[cfg(target_os = "macos")]
    AskedScreenRecording,
    Parsed(u64, Result<Page, String>),
    ClipFinished(u64, bool),
    /// A read needs a permission Berang lacks: open its pane and show the guide.
    #[cfg(target_os = "macos")]
    Allow(berang_session::Permission),
}

#[cfg(target_os = "linux")]
pub type Target = crate::platform::linux::grab::Target;
#[cfg(target_os = "linux")]
use crate::platform::linux::geometry::Track;
#[cfg(target_os = "windows")]
pub type Target = crate::platform::windows::grab::Target;
#[cfg(target_os = "macos")]
pub type Target = crate::platform::macos::frontmost::Target;

pub struct Capture {
    /// Linux and the Mac read only the app in front, so a read without one says why.
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    pub target: Result<Target, String>,
    #[cfg(target_os = "windows")]
    pub target: Option<Target>,
    #[cfg(target_os = "windows")]
    pub clipboard: String,
    pub requested: Instant,
}

pub struct Reader {
    pub session: Session,
    replies: async_channel::Sender<Reply>,
    captures: std::sync::mpsc::Sender<(u64, Capture, Gate)>,
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    areas: std::sync::mpsc::Sender<(u64, Gate)>,
    #[cfg(target_os = "linux")]
    ocr_root: std::path::PathBuf,
    capture_gate: Gate,
    parse_gate: Gate,
    clip: Option<(u64, Gate)>,
    pending: Option<(u64, Capture)>,
    authorized: Option<(u64, Capture)>,
    next_tag: u64,
    /// Where the spoken word is on screen, for the highlight.
    #[cfg(target_os = "linux")]
    pub track: Track,
}

impl Reader {
    pub fn start(data: &Data) -> (Self, async_channel::Receiver<Reply>) {
        let (replies, events) = async_channel::unbounded();
        let session = Session::new(
            Options {
                voice: data.voice(),
                speed: data.preferences.speed,
                keep_seconds: data.preferences.keep_seconds,
                has_read: data.preferences.has_read,
                paths: data.paths.clone(),
                positions: data.positions(),
            },
            {
                let replies = replies.clone();
                move |event| {
                    let _ = replies.try_send(Reply::Session(Box::new(event)));
                }
            },
        );
        #[cfg(target_os = "linux")]
        berang_voice::phonon::Phonon::use_physical_cores();

        #[cfg(target_os = "linux")]
        let track = Track::default();
        let captures = spawn_grabber(
            replies.clone(),
            #[cfg(target_os = "linux")]
            track.clone(),
            #[cfg(target_os = "macos")]
            data.preferences.asked_screen_recording,
        );
        #[cfg(target_os = "linux")]
        let ocr_root = data.paths.ocr.clone().expect("OCR path");
        #[cfg(target_os = "linux")]
        let areas = spawn_area_picker(ocr_root.clone(), replies.clone());
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        let areas = spawn_area_picker(replies.clone());
        let reader = Self {
            session,
            replies,
            captures,
            #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
            areas,
            #[cfg(target_os = "linux")]
            ocr_root,
            capture_gate: Gate::default(),
            parse_gate: Gate::default(),
            clip: None,
            pending: None,
            authorized: None,
            next_tag: 0,
            #[cfg(target_os = "linux")]
            track,
        };
        (reader, events)
    }

    pub fn observe(events: async_channel::Receiver<Reply>, cx: &mut App) {
        cx.spawn(async move |cx| {
            while let Ok(reply) = events.recv().await {
                cx.update(|cx| match reply {
                    Reply::Session(event) => crate::session_event(*event, cx),
                    Reply::Captured(id, result) => {
                        crate::send(Command::Captured { id, result }, cx);
                    }
                    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
                    Reply::Recognizing(id) => crate::send(Command::Recognizing { id }, cx),
                    #[cfg(target_os = "macos")]
                    Reply::AskedScreenRecording => {
                        let shell = cx.global_mut::<crate::Shell>();
                        shell.data.preferences.asked_screen_recording = true;
                        shell.data.store_preferences();
                    }
                    Reply::Parsed(id, result) => crate::send(Command::Staged { id, result }, cx),
                    #[cfg(target_os = "macos")]
                    Reply::Allow(permission) => crate::guide::show(permission, cx),
                    Reply::ClipFinished(id, played) => {
                        let reader = &mut cx.global_mut::<crate::Shell>().reader;
                        if reader
                            .clip
                            .as_ref()
                            .is_some_and(|(active, _)| *active == id)
                        {
                            reader.clip = None;
                        }
                        reader.session.send(Command::ClipFinished { id, played });
                    }
                });
            }
        })
        .detach();
    }

    /// ReadApp.tla and MainWindow.tla. Associate the target with this request before voice preparation.
    pub fn read(&mut self, capture: Capture, shortcut: bool) {
        self.next_tag += 1;
        let tag = self.next_tag;
        self.pending = Some((tag, capture));
        self.session.send(if shortcut {
            Command::ReadWindowShortcut(tag)
        } else {
            Command::ReadWindow(tag)
        });
    }

    pub fn platform_event(&mut self, event: Event) {
        match event {
            Event::Authorize {
                id,
                source: Source::WindowRequest(tag),
            } => {
                // Permission.tla, Ask: reading before Berang may opens the guide beside System Settings and fails the
                // reading, which the guide clears when it sees Accessibility on.
                #[cfg(target_os = "macos")]
                let untrusted = (!crate::platform::macos::grab::trusted()).then(|| {
                    let _ = self
                        .replies
                        .try_send(Reply::Allow(berang_session::Permission::Accessibility));
                    Failure {
                        message: crate::platform::macos::grab::NOT_TRUSTED.to_owned(),
                        permission: Some(berang_session::Permission::Accessibility),
                        transient: false,
                    }
                });
                #[cfg(not(target_os = "macos"))]
                let untrusted: Option<Failure> = None;
                let result = if let Some(failure) = untrusted {
                    Err(failure)
                } else if self
                    .pending
                    .as_ref()
                    .is_some_and(|(pending, _)| *pending == tag)
                {
                    self.authorized = self.pending.take();
                    Ok(())
                } else {
                    Err("Press Read again in the app you want to hear."
                        .to_owned()
                        .into())
                };
                self.session.send(Command::Authorized { id, result });
            }
            // Windows has no switch for recording the screen, so an area needs no permission.
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            Event::Authorize {
                id,
                source: Source::Area,
            } => {
                self.session
                    .send(Command::Authorized { id, result: Ok(()) });
            }
            Event::Authorize { id, .. } => self.session.send(Command::Authorized {
                id,
                result: Err("Open text or a file to read.".to_owned().into()),
            }),
            Event::Capture {
                id,
                source: Source::WindowRequest(tag),
            } => {
                if let Some((_, capture)) = self
                    .authorized
                    .take_if(|(authorized, _)| *authorized == tag)
                {
                    let _ = self.captures.send((id, capture, self.capture_gate.clone()));
                } else {
                    self.session.send(Command::Captured {
                        id,
                        result: Err("Press Read again in the app you want to hear."
                            .to_owned()
                            .into()),
                    });
                }
            }
            #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
            Event::Capture {
                id,
                source: Source::Area,
            } => {
                let _ = self.areas.send((id, self.capture_gate.clone()));
            }
            Event::CancelCapture => std::mem::take(&mut self.capture_gate).stop(),
            Event::Parse { id, path } => {
                let replies = self.replies.clone();
                let gate = self.parse_gate.clone();
                #[cfg(target_os = "linux")]
                let ocr_root = self.ocr_root.clone();
                std::thread::spawn(move || {
                    if gate.stopped() {
                        return;
                    }
                    let path = Path::new(&path);
                    #[cfg(target_os = "linux")]
                    let parsed = if berang_ocr::supports(path) {
                        crate::platform::linux::ocr::read(path, &ocr_root, &gate)
                            .and_then(|blocks| files::file_page(path, blocks, 0))
                    } else {
                        files::parse(path)
                    };
                    #[cfg(target_os = "macos")]
                    let parsed = if crate::platform::macos::ocr::supports(path) {
                        crate::platform::macos::ocr::blocks(path)
                            .and_then(|blocks| files::file_page(path, blocks, 0))
                    } else {
                        files::parse(path)
                    };
                    #[cfg(target_os = "windows")]
                    let parsed = if crate::platform::windows::ocr::supports(path) {
                        crate::platform::windows::ocr::blocks(path)
                            .and_then(|blocks| files::file_page(path, blocks, 0))
                    } else {
                        files::parse(path)
                    };
                    #[cfg(not(any(
                        target_os = "linux",
                        target_os = "macos",
                        target_os = "windows"
                    )))]
                    let parsed = files::parse(path);
                    let result = parsed.map_err(|error| {
                        crate::log(&format!("file open failed: {error:#}"));
                        error.to_string()
                    });
                    if !gate.stopped() {
                        let _ = replies.try_send(Reply::Parsed(id, result));
                    }
                });
            }
            Event::CancelParse => std::mem::take(&mut self.parse_gate).stop(),
            Event::PlayClip { id, path } => {
                if let Some((_, old)) = self.clip.take() {
                    old.stop();
                }
                let gate = Gate::default();
                self.clip = Some((id, gate.clone()));
                let replies = self.replies.clone();
                std::thread::spawn(move || {
                    let result = voices::play_clip(&path, gate.clone());
                    let played = result.is_ok() || gate.stopped();
                    if !played && let Err(error) = result {
                        crate::log(&format!("voice preview failed: {error:#}"));
                    }
                    let _ = replies.try_send(Reply::ClipFinished(id, played));
                });
            }
            Event::StopClip { id } => {
                if let Some((_, gate)) = self.clip.take_if(|(active, _)| *active == id) {
                    gate.stop();
                }
            }
            _ => {}
        }
    }
}

fn spawn_grabber(
    replies: async_channel::Sender<Reply>,
    #[cfg(target_os = "linux")] track: Track,
    #[cfg(target_os = "macos")] asked_screen_recording: bool,
) -> std::sync::mpsc::Sender<(u64, Capture, Gate)> {
    let (sender, queue) = std::sync::mpsc::channel::<(u64, Capture, Gate)>();
    std::thread::spawn(move || {
        #[cfg(target_os = "macos")]
        {
            // QOS_CLASS_USER_INITIATED from <sys/qos.h>: run Accessibility capture on performance cores.
            unsafe extern "C" {
                fn pthread_set_qos_class_self_np(qos_class: u32, relative_priority: i32) -> i32;
            }
            // SAFETY: Setting the current thread's QoS class has no pointer preconditions.
            unsafe {
                pthread_set_qos_class_self_np(0x19, 0);
            }
        }
        #[cfg(target_os = "macos")]
        let mut asked_screen = asked_screen_recording;
        // Accessibility stays on while Berang runs, so an app started afterwards exposes its tree.
        #[cfg(target_os = "linux")]
        let mut grabber = crate::platform::linux::grab::Grabber::connect()
            .map_err(|error| crate::log(&format!("AT-SPI unavailable at start: {error:#}")))
            .ok();
        #[cfg(target_os = "windows")]
        let mut grabber = None;

        for (id, capture, gate) in queue {
            if gate.stopped() {
                continue;
            }
            #[cfg(target_os = "linux")]
            let result = linux_page(&mut grabber, id, capture, &gate, &track);
            #[cfg(target_os = "macos")]
            let result = mac_page(id, capture, &gate, &replies, &mut asked_screen);
            #[cfg(target_os = "windows")]
            let result = text_page(id, &mut grabber, capture, &gate);
            if !gate.stopped() {
                let _ = replies.try_send(Reply::Captured(id, result));
            }
        }
    });
    sender
}

/// ReadApp.tla: the app in front is read through AT-SPI. Nothing is read when that fails, because the clipboard
/// and the highlighted text outlive what the user was looking at.
#[cfg(target_os = "linux")]
fn linux_page(
    grabber: &mut Option<crate::platform::linux::grab::Grabber>,
    id: u64,
    capture: Capture,
    gate: &Gate,
    track: &Track,
) -> Result<Option<Page>, Failure> {
    use crate::platform::linux::grab::Grabber;

    let read = (|| {
        let target = capture
            .target
            .as_ref()
            .map_err(|error| anyhow::anyhow!(error.clone()))?;
        if grabber.is_none() {
            *grabber = Some(Grabber::connect()?);
        }
        grabber
            .as_ref()
            .expect("connected")
            .read(target, gate, None)
    })();
    if gate.stopped() {
        return Ok(None);
    }
    match read {
        Ok(page) => {
            crate::log(&format!(
                "captured {} blocks in {:.0} ms",
                page.paragraphs.len(),
                capture.requested.elapsed().as_secs_f64() * 1000.0
            ));
            if let Some(geometry) = page.geometry {
                track.begin(id, geometry);
            }
            Ok(Some(Page {
                title: "Current app".into(),
                subtitle: None,
                key: None,
                blocks: page.paragraphs,
                start: 0,
                resume: false,
                selection: None,
            }))
        }
        Err(error) => {
            unreadable(&error, &capture, grabber);
            Ok(None)
        }
    }
}

/// An app Berang couldn't read through AT-SPI: tell the user, and read nothing.
/// The grabber stays connected unless its connection is gone, because dropping it turns accessibility off.
#[cfg(target_os = "linux")]
fn unreadable(
    error: &anyhow::Error,
    capture: &Capture,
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
    let app = capture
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

/// ReadApp.tla: the app in front when Read was pressed is read through the Accessibility API. Nothing is read when
/// that fails, because the clipboard and the highlighted text outlive what the user was looking at. An app that shows
/// no text, because it draws it, is read by recognizing the screen.
#[cfg(target_os = "macos")]
fn mac_page(
    id: u64,
    capture: Capture,
    gate: &Gate,
    replies: &async_channel::Sender<Reply>,
    asked_screen: &mut bool,
) -> Result<Option<Page>, Failure> {
    use berang_text::page::start::{Start, StartPoint};

    use crate::platform::macos::{geometry, grab};

    let target = capture.target.map_err(Failure::from)?;
    let started = std::time::Instant::now();
    let read = grab::grab(&target, gate);
    crate::log(&format!(
        "Accessibility read of {} took {:.0} ms",
        target.name,
        started.elapsed().as_secs_f64() * 1000.0
    ));
    if gate.stopped() {
        return Ok(None);
    }
    let grabbed = match read {
        Ok(grabbed) => grabbed,
        Err(grab::GrabError::Cancelled) => return Ok(None),
        Err(error) => {
            crate::log(&format!("couldn't read {}: {error}", target.name));
            return Err(Failure {
                permission: matches!(error, grab::GrabError::NotTrusted)
                    .then_some(berang_session::Permission::Accessibility),
                message: error.to_string(),
                transient: false,
            });
        }
    };
    let recognized = grabbed.blocks.is_empty();
    let (blocks, start) = if recognized {
        let frame = grabbed.geometry.viewport_frame();
        let blocks = recognize(&grabbed.app, frame, id, replies, asked_screen)?;
        if gate.stopped() {
            return Ok(None);
        }
        // Recognized text has no highlight, so nothing keeps the window.
        (
            blocks,
            Start {
                block: 0,
                point: StartPoint::Screen,
            },
        )
    } else {
        (grabbed.blocks, grabbed.start)
    };
    crate::log(&format!(
        "captured {} blocks in {:.0} ms, starting at {} ({:?}): {:?}",
        blocks.len(),
        capture.requested.elapsed().as_secs_f64() * 1000.0,
        start.block,
        start.point,
        blocks[start.block as usize]
            .chars()
            .take(80)
            .collect::<String>(),
    ));
    let key = grabbed.address.clone().or_else(|| {
        target
            .bundle
            .as_ref()
            .map(|bundle| format!("{bundle} {}", grabbed.window))
    });
    let titled = !grabbed.window.is_empty();
    if !recognized {
        geometry::begin(id, grabbed.geometry);
    }
    // Jump.tla, Remember: the selection there when reading starts is the one the first press must not jump to.
    let selection = (!recognized)
        .then_some(grabbed.selection)
        .flatten()
        .map(|(block, text)| berang_session::Selection {
            page: id,
            block,
            text,
        });
    Ok(Some(Page {
        title: if titled {
            grabbed.window
        } else {
            grabbed.app.clone()
        },
        subtitle: titled.then_some(grabbed.app),
        key,
        blocks,
        start: start.block,
        resume: start.point == StartPoint::Screen && start.block == 0,
        selection,
    }))
}

/// The text of an app that draws it, read from the screen where its window is. Screen Recording is asked for once;
/// after that the failure says where to turn it on.
#[cfg(target_os = "macos")]
fn recognize(
    app: &str,
    frame: Option<berang_text::page::start::Rect>,
    id: u64,
    replies: &async_channel::Sender<Reply>,
    asked_screen: &mut bool,
) -> Result<Vec<String>, Failure> {
    use crate::platform::macos::screen;

    let nothing = || Failure::from(format!("{app} shows no text to read."));
    let frame = frame.ok_or_else(nothing)?;
    if !screen::allowed() {
        if !std::mem::replace(asked_screen, true) {
            screen::request();
            let _ = replies.try_send(Reply::AskedScreenRecording);
        }
        return Err(screen::drawn_text_failure(app));
    }
    let _ = replies.try_send(Reply::Recognizing(id));
    let blocks: Vec<String> = screen::read(frame)
        .map_err(|error| {
            crate::log(&format!("screen recognition failed: {error:#}"));
            Failure::from(error.to_string())
        })?
        .into_iter()
        .map(|paragraph| paragraph.text)
        .collect();
    if blocks.is_empty() {
        Err(nothing())
    } else {
        Ok(blocks)
    }
}

/// The app in front, read through UI Automation, or else the clipboard. The page of an app keeps where its blocks are
/// drawn, for the highlight.
#[cfg(target_os = "windows")]
fn text_page(
    id: u64,
    grabber: &mut Option<crate::platform::windows::grab::Grabber>,
    capture: Capture,
    gate: &Gate,
) -> Result<Option<Page>, Failure> {
    use crate::platform::windows::{geometry, grab::Grabbed};

    let clipboard = capture.clipboard;
    let grabbed = capture.target.and_then(|target| {
        let result = (|| {
            if grabber.is_none() {
                *grabber = Some(crate::platform::windows::grab::Grabber::connect()?);
            }
            grabber.as_ref().unwrap().read(&target, gate)
        })();
        match result {
            Ok(grabbed) if grabbed.blocks.iter().any(|block| !block.trim().is_empty()) => {
                Some(grabbed)
            }
            Ok(_) => None,
            Err(error) => {
                *grabber = None;
                crate::log(&format!("couldn't read the current app: {error:#}"));
                None
            }
        }
    });
    if gate.stopped() {
        return Ok(None);
    }
    let (title, blocks, start, held) = match grabbed {
        Some(Grabbed {
            blocks,
            start,
            geometry,
        }) => ("Current app", blocks, start, geometry),
        None => (
            "Clipboard",
            berang_text::files::plain_text_blocks(&clipboard)
                .into_iter()
                .map(|block| block.text)
                .collect(),
            0,
            None,
        ),
    };
    if blocks.is_empty() {
        return Err("Select text in an app or copy it, then press Read again."
            .to_owned()
            .into());
    }
    crate::log(&format!(
        "captured {} blocks in {:.0} ms",
        blocks.len(),
        capture.requested.elapsed().as_secs_f64() * 1000.0
    ));
    // The worker holds the page before the session hears of it, so its first word finds it there.
    if let Some(held) = held {
        geometry::begin(id, held);
    }
    Ok(Some(Page {
        title: title.into(),
        subtitle: None,
        key: None,
        blocks,
        start,
        resume: false,
        selection: None,
    }))
}

/// ScreenArea.tla, OnlyCurrentSpeaks. Serialize portal picks while the session rejects
/// replies from an earlier request. A stopped request also skips any remaining OCR work.
#[cfg(target_os = "linux")]
fn spawn_area_picker(
    root: std::path::PathBuf,
    replies: async_channel::Sender<Reply>,
) -> std::sync::mpsc::Sender<(u64, Gate)> {
    use crate::platform::linux::{capture, ocr};

    let (send, queue) = std::sync::mpsc::channel::<(u64, Gate)>();
    std::thread::spawn(move || {
        for (id, gate) in queue {
            if gate.stopped() {
                continue;
            }
            let result = (|| -> anyhow::Result<Option<Page>> {
                let Some(image) = capture::pick()? else {
                    return Ok(None);
                };
                if gate.stopped() {
                    return Ok(None);
                }
                let _ = replies.try_send(Reply::Recognizing(id));
                let blocks = ocr::read(image.path(), &root, &gate)?;
                anyhow::ensure!(!blocks.is_empty(), "No text found in that area.");
                Ok(Some(Page {
                    title: "Screen area".into(),
                    subtitle: None,
                    key: None,
                    blocks,
                    start: 0,
                    resume: false,
                    selection: None,
                }))
            })();
            if !gate.stopped() {
                let result = result.map_err(|error| {
                    crate::log(&format!("screen area failed: {error:#}"));
                    error.to_string().into()
                });
                let _ = replies.try_send(Reply::Captured(id, result));
            }
        }
    });
    send
}

/// ScreenArea.tla, OnlyCurrentSpeaks. Picks run one at a time while the session rejects replies from an earlier
/// request. A stopped request closes the crosshair (the Mac) or the picker (Windows) and skips recognition.
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn spawn_area_picker(
    replies: async_channel::Sender<Reply>,
) -> std::sync::mpsc::Sender<(u64, Gate)> {
    #[cfg(target_os = "macos")]
    use crate::platform::macos::{capture, ocr};
    #[cfg(target_os = "windows")]
    use crate::platform::windows::{capture, ocr};

    let (send, queue) = std::sync::mpsc::channel::<(u64, Gate)>();
    std::thread::spawn(move || {
        for (id, gate) in queue {
            if gate.stopped() {
                continue;
            }
            let result = (|| -> Result<Option<Page>, Failure> {
                let Some(image) = capture::pick(&gate).map_err(|error| error.to_string())? else {
                    return Ok(None);
                };
                if gate.stopped() {
                    return Ok(None);
                }
                let _ = replies.try_send(Reply::Recognizing(id));
                #[cfg(target_os = "macos")]
                let paragraphs = ocr::read(image.path());
                #[cfg(target_os = "windows")]
                let paragraphs = {
                    let started = std::time::Instant::now();
                    let paragraphs = ocr::read_pixels(image.width, image.height, &image.bgra);
                    crate::log(&format!(
                        "area of {} by {} read in {:.0} ms",
                        image.width,
                        image.height,
                        started.elapsed().as_secs_f64() * 1000.0
                    ));
                    paragraphs
                };
                let blocks: Vec<String> = paragraphs
                    .map_err(|error| error.to_string())?
                    .into_iter()
                    .map(|paragraph| paragraph.text)
                    .collect();
                if blocks.is_empty() {
                    return Err(Failure {
                        message: "No text found in that area.".to_owned(),
                        permission: None,
                        transient: true,
                    });
                }
                Ok(Some(Page {
                    title: "Screen area".into(),
                    subtitle: None,
                    key: None,
                    blocks,
                    start: 0,
                    resume: false,
                    selection: None,
                }))
            })();
            if !gate.stopped() {
                if let Err(error) = &result {
                    crate::log(&format!("screen area failed: {}", error.message));
                }
                let _ = replies.try_send(Reply::Captured(id, result));
            }
        }
    });
    send
}
