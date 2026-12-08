//! Where the word being heard is on screen, asked of UI Automation's text pattern. Implements model/Highlight.tla.
//!
//! Asking an app can take longer than a word lasts, so a worker thread does it. The grabber hands it the page it
//! read (`begin`), the session's words tell it what to follow (`follow`), and it sends back where the sentence and
//! word are (`Found`), on each new word and when the page moves, which it checks every tick while a word is heard.
//! The worker answers only for the page it holds (MatchPage) and marks nothing while the page's window isn't in
//! front (InFront); `highlight` draws an answer only for the word heard now (DropStale).

use std::sync::OnceLock;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

use berang_text::page::start::Rect;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, IsIconic};

use super::uia::{Apartment, Element, Piece};
use crate::highlight::{Marks, Spot};
use crate::platform::ax::layout::{Layout, Measure as _, Tracker, visible};

/// How often the worker asks again where the sentence is, so the highlight follows the page while it scrolls.
const TICK: Duration = Duration::from_millis(100);

/// The page Berang read: where each of its blocks is drawn, and the part of it on screen.
pub struct PageGeometry {
    hwnd: isize,
    layout: Layout<Piece>,
    viewport: Element,
    /// What the viewport is shown inside.
    window: Element,
}

impl PageGeometry {
    pub fn new(hwnd: isize, layout: Layout<Piece>, viewport: Element, window: Element) -> Self {
        Self {
            hwnd,
            layout,
            viewport,
            window,
        }
    }

    /// The highlight floats above every app, so it shows only while the page's window is in front. Over another
    /// window it would mark text that isn't there.
    fn in_front(&self) -> bool {
        let hwnd = HWND(self.hwnd as _);
        unsafe { GetForegroundWindow() == hwnd && !IsIconic(hwnd).as_bool() }
    }

    /// The part of the viewport on screen.
    fn viewport_frame(&self) -> Option<Rect> {
        visible(self.viewport.bounds(), self.window.bounds())
    }

    fn locate(&self, tracker: &mut Tracker, spot: &Spot) -> Option<Marks> {
        if !self.in_front() {
            tracker.reset();
            return None;
        }
        tracker.locate(&self.layout, spot, || self.viewport_frame())
    }

    /// Asks the app to scroll the block's first run to the top, unless it is in view already. A text range scrolls
    /// to the top or bottom even when it is visible, so a block read in view must not be scrolled.
    fn scroll(&self, block: u32) {
        let Some(run) = self.layout.runs(block as usize).first() else {
            return;
        };
        let (start, viewport) = (
            run.element.bounds_for_range(run.offset, 1),
            self.viewport_frame(),
        );
        let in_view = matches!((start, viewport), (Some(start), Some(view))
            if start.y >= view.y && start.y + start.height <= view.y + view.height);
        if !in_view {
            run.element.scroll_to(run.offset);
        }
    }
}

/// Where the sentence and word of `spot` are, as of one question to the worker.
#[derive(Debug)]
pub struct Found {
    pub spot: Spot,
    pub marks: Option<Marks>,
}

enum Command {
    Begin(u64, Handoff),
    Clear,
    Follow(Option<Spot>),
    Scroll(u64, u32),
}

/// A page read on the grabber's thread, on its way to the worker.
struct Handoff(PageGeometry);

// SAFETY: every UI Automation object in the page was made in the multithreaded apartment, which the grabber and
// the worker both enter, so any thread in it can use them. The grabber keeps none of them after the handoff.
unsafe impl Send for Handoff {}

/// The worker's command queue and where its answers come from. There is one worker per process, so every
/// `init`, such as one per view test, listens to the same worker.
static WORKER: OnceLock<(Sender<Command>, async_channel::Receiver<Found>)> = OnceLock::new();

fn send(command: Command) {
    if let Some((worker, _)) = WORKER.get() {
        let _ = worker.send(command);
    }
}

/// Starts the worker the first time, and returns where its answers come from.
pub fn start() -> async_channel::Receiver<Found> {
    let (_, found) = WORKER.get_or_init(|| {
        let (answers, found) = async_channel::unbounded();
        let (commands, queue) = mpsc::channel();
        if let Err(error) = std::thread::Builder::new()
            .name("highlight".into())
            .spawn(move || work(&queue, &answers))
        {
            crate::log(&format!("couldn't start the highlight worker: {error}"));
        }
        (commands, found)
    });
    found.clone()
}

/// The grabber hands over the page it read for the session's request `id`. Called before the session hears of the
/// page, so its first word finds it held.
pub fn begin(id: u64, page: PageGeometry) {
    send(Command::Begin(id, Handoff(page)));
}

/// The session dropped the page it copied.
pub fn clear() {
    send(Command::Clear);
}

/// Follows the word heard, until told of another or of none.
pub fn follow(spot: Option<Spot>) {
    send(Command::Follow(spot));
}

/// Asks the app to scroll the block into view.
pub fn scroll(page: u64, block: u32) {
    send(Command::Scroll(page, block));
}

#[derive(Default)]
struct Worker {
    held: Option<(u64, PageGeometry)>,
    spot: Option<Spot>,
    tracker: Tracker,
    /// What the last answer said, so that a tick says nothing when nothing moved.
    sent: Option<(Spot, Option<Marks>)>,
}

impl Worker {
    fn apply(&mut self, command: Command) {
        match command {
            Command::Begin(id, Handoff(page)) => {
                self.held = Some((id, page));
                self.tracker.reset();
            }
            Command::Clear => {
                self.held = None;
                self.tracker.reset();
            }
            Command::Follow(spot) => {
                self.spot = spot;
                if spot.is_none() {
                    self.sent = None;
                    self.tracker.reset();
                }
            }
            Command::Scroll(page, block) => {
                if let Some((id, held)) = &self.held
                    && *id == page
                {
                    held.scroll(block);
                }
            }
        }
    }

    /// Where the word followed is, if that is news.
    fn answer(&mut self) -> Option<Found> {
        let spot = self.spot?;
        let marks = match &self.held {
            Some((id, page)) if *id == spot.page => page.locate(&mut self.tracker, &spot),
            _ => None,
        };
        let now = (spot, marks);
        if self.sent.as_ref() == Some(&now) {
            return None;
        }
        self.sent = Some(now.clone());
        Some(Found { spot, marks: now.1 })
    }
}

fn work(queue: &Receiver<Command>, answers: &async_channel::Sender<Found>) {
    let _apartment = match Apartment::enter() {
        Ok(apartment) => apartment,
        Err(error) => {
            crate::log(&format!("the highlight can't use UI Automation: {error:#}"));
            return;
        }
    };
    let mut worker = Worker::default();
    loop {
        let next = if worker.spot.is_some() {
            queue.recv_timeout(TICK)
        } else {
            queue.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        match next {
            Ok(command) => worker.apply(command),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        // Words that came while the last was measured go together, and only the newest is measured.
        while let Ok(command) = queue.try_recv() {
            worker.apply(command);
        }
        if let Some(found) = worker.answer()
            && answers.try_send(found).is_err()
        {
            return;
        }
    }
}
