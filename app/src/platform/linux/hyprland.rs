//! What Hyprland says about monitors and the active window, learned from its event socket.
//! Follows model/PlaceEvents.tla: nothing here runs on a timer. One connection stays open, and the
//! two query replies are fetched only when an event says something changed.

use std::io::{ErrorKind, Read as _, Write as _};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde::de::DeserializeOwned;

use super::geometry::Monitor;
use super::grab::Target;

/// Events that arrive together are answered by one pair of queries.
const QUIET: Duration = Duration::from_millis(25);
/// Windows animate into place after a layout change, so ask once more when they have settled.
const SETTLE: Duration = Duration::from_millis(350);
/// Even a stream of events never costs more than ten rounds of queries a second.
const MIN_GAP: Duration = Duration::from_millis(100);
const REQUEST_TIMEOUT: Duration = Duration::from_millis(500);
const REPLY_LIMIT: u64 = 1 << 20;
const LINE_LIMIT: usize = 64 * 1024;

#[derive(Clone, Debug, Default)]
pub struct Desktop {
    pub monitors: Vec<Monitor>,
    pub active: Option<Target>,
    /// Grows each time a query returns something different from before.
    pub version: u64,
}

impl Desktop {
    pub fn focused(&self) -> Option<&Monitor> {
        self.monitors.iter().find(|monitor| monitor.focused)
    }
}

pub fn hyprland_dir() -> Option<PathBuf> {
    Some(
        PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?)
            .join("hypr")
            .join(std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")?),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// The title of a window changed. Nothing moved.
    Title,
    /// Focus, workspaces, monitors, or the windows on screen changed, so geometry may follow.
    Layout,
}

/// Reads one `name>>data` line of the event socket. Other events, such as layers opening, change nothing the
/// highlight depends on, and Berang's own highlight surface produces them.
fn kind(line: &str) -> Option<Kind> {
    let name = line.split_once(">>").map_or(line, |(name, _)| name);
    match name {
        "windowtitle" | "windowtitlev2" => Some(Kind::Title),
        "activewindow" | "activewindowv2" | "workspace" | "workspacev2" | "focusedmon"
        | "focusedmonv2" | "monitoradded" | "monitoraddedv2" | "monitorremoved"
        | "monitorremovedv2" | "openwindow" | "closewindow" | "movewindow" | "movewindowv2"
        | "moveworkspace" | "moveworkspacev2" | "activespecial" | "activespecialv2"
        | "fullscreen" | "changefloatingmode" | "pin" | "togglegroup" | "moveintogroup"
        | "moveoutofgroup" | "configreloaded" => Some(Kind::Layout),
        _ => None,
    }
}

/// Splits the byte stream into lines, holding at most `LINE_LIMIT` bytes of an unfinished one.
#[derive(Default)]
struct Lines(Vec<u8>);

impl Lines {
    fn push(&mut self, bytes: &[u8], mut line: impl FnMut(&str)) {
        for part in bytes.split_inclusive(|byte| *byte == b'\n') {
            self.0.extend_from_slice(part);
            if self.0.last() == Some(&b'\n') {
                self.0.pop();
                if let Ok(text) = std::str::from_utf8(&self.0) {
                    line(text);
                }
                self.0.clear();
            } else if self.0.len() > LINE_LIMIT {
                self.0.clear();
            }
        }
    }
}

/// When to ask Hyprland again. `wake` is `None` while nothing is pending, so an idle listener sleeps for good.
#[derive(Default)]
struct Schedule {
    due: Option<Instant>,
    settle: Option<Instant>,
    asked: Option<Instant>,
}

impl Schedule {
    fn event(&mut self, kind: Kind, now: Instant) {
        let earliest = self
            .asked
            .map_or(now, |asked| asked + MIN_GAP)
            .max(now + QUIET);
        self.due.get_or_insert(earliest);
        if kind == Kind::Layout {
            self.settle = Some(now + SETTLE);
        }
    }

    fn wake(&self) -> Option<Instant> {
        match (self.due, self.settle) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// True when the queries should run now.
    fn ask(&mut self, now: Instant) -> bool {
        let due = self.due.is_some_and(|at| now >= at);
        let settled = self.settle.is_some_and(|at| now >= at);
        if due || settled {
            self.due = None;
            self.settle = self.settle.filter(|_| !settled);
            self.asked = Some(now);
        }
        due || settled
    }
}

struct Shared {
    requests: PathBuf,
    state: Mutex<Desktop>,
    changed: async_channel::Sender<()>,
}

impl Shared {
    /// Two short queries. They happen on an event or when the highlight finds the cached window out of date.
    fn refresh(&self) {
        let monitors: Option<Vec<Monitor>> = query(&self.requests, b"j/monitors");
        // Hyprland answers `{}` when no window has focus.
        let active: Option<Target> = query(&self.requests, b"j/activewindow");
        let mut desktop = self.state.lock().unwrap();
        let monitors = monitors.unwrap_or_else(|| desktop.monitors.clone());
        if desktop.monitors != monitors || desktop.active != active {
            desktop.monitors = monitors;
            desktop.active = active;
            desktop.version += 1;
            let _ = self.changed.try_send(());
        }
    }
}

/// Holds the event connection. Dropping it closes the socket and ends the listener thread.
pub struct Feed {
    shared: Arc<Shared>,
    events: UnixStream,
    changes: async_channel::Receiver<()>,
}

#[derive(Clone)]
pub struct Refresh(Arc<Shared>);

impl Refresh {
    pub fn now(&self) {
        self.0.refresh();
    }
}

impl Feed {
    /// Blocks while it connects and asks once. Call it from a background thread.
    pub fn start(dir: &Path) -> Option<Self> {
        let events = UnixStream::connect(dir.join(".socket2.sock")).ok()?;
        let reader = events.try_clone().ok()?;
        let (changed, changes) = async_channel::bounded(1);
        let shared = Arc::new(Shared {
            requests: dir.join(".socket.sock"),
            state: Mutex::default(),
            changed,
        });
        // The connection is open first, so a change between these queries and the first event isn't missed.
        shared.refresh();
        let listener = shared.clone();
        thread::Builder::new()
            .name("hyprland-events".into())
            .spawn(move || listen(reader, &listener))
            .ok()?;
        Some(Self {
            shared,
            events,
            changes,
        })
    }

    pub fn desktop(&self) -> Desktop {
        self.shared.state.lock().unwrap().clone()
    }

    /// Ready when the cached state changed.
    pub fn changes(&self) -> async_channel::Receiver<()> {
        self.changes.clone()
    }

    pub fn refresher(&self) -> Refresh {
        Refresh(self.shared.clone())
    }
}

impl Drop for Feed {
    fn drop(&mut self) {
        let _ = self.events.shutdown(Shutdown::Both);
    }
}

fn listen(mut events: UnixStream, shared: &Shared) {
    let mut lines = Lines::default();
    let mut schedule = Schedule::default();
    let mut bytes = [0u8; 4096];
    loop {
        let timeout = schedule.wake().map(|at| {
            at.saturating_duration_since(Instant::now())
                .max(Duration::from_millis(1))
        });
        if events.set_read_timeout(timeout).is_err() {
            return;
        }
        match events.read(&mut bytes) {
            Ok(0) => return,
            Ok(count) => lines.push(&bytes[..count], |line| {
                if let Some(kind) = kind(line) {
                    schedule.event(kind, Instant::now());
                }
            }),
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(_) => return,
        }
        if schedule.ask(Instant::now()) {
            shared.refresh();
        }
    }
}

fn query<T: DeserializeOwned>(socket: &Path, request: &[u8]) -> Option<T> {
    let mut stream = UnixStream::connect(socket).ok()?;
    let timeout = Some(REQUEST_TIMEOUT);
    stream.set_read_timeout(timeout).ok()?;
    stream.set_write_timeout(timeout).ok()?;
    stream.write_all(request).ok()?;
    let mut reply = Vec::new();
    stream.take(REPLY_LIMIT).read_to_end(&mut reply).ok()?;
    serde_json::from_slice(&reply).ok()
}

#[cfg(test)]
mod tests {
    use std::os::unix::net::UnixListener;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    #[test]
    fn only_events_that_can_move_the_highlight_count() {
        assert_eq!(kind("activewindowv2>>55d6"), Some(Kind::Layout));
        assert_eq!(kind("workspace>>2"), Some(Kind::Layout));
        assert_eq!(kind("focusedmonv2>>DP-1,2"), Some(Kind::Layout));
        assert_eq!(kind("windowtitlev2>>55d6,Article"), Some(Kind::Title));
        assert_eq!(kind("openlayer>>berang-highlight"), None);
        assert_eq!(kind("closelayer>>berang-highlight"), None);
        assert_eq!(kind("submap>>"), None);
        assert_eq!(kind(""), None);
    }

    #[test]
    fn splits_lines_across_reads_and_drops_a_runaway_line() {
        let mut lines = Lines::default();
        let mut seen = Vec::new();
        for chunk in [&b"workspace>>1\nact"[..], b"ivewindow>>a,b\n\n"] {
            lines.push(chunk, |line| seen.push(line.to_owned()));
        }
        assert_eq!(seen, ["workspace>>1", "activewindow>>a,b", ""]);

        let mut seen = 0;
        lines.push(&vec![b'x'; LINE_LIMIT + 1], |_| seen += 1);
        assert!(lines.0.is_empty());
        lines.push(b"workspace>>2\n", |_| seen += 1);
        assert_eq!(seen, 1);
    }

    #[test]
    fn a_quiet_schedule_never_wakes() {
        let mut schedule = Schedule::default();
        assert_eq!(schedule.wake(), None);
        assert!(!schedule.ask(Instant::now() + Duration::from_secs(3600)));
    }

    #[test]
    fn a_burst_costs_one_round_and_a_layout_change_adds_one_settling_round() {
        let start = Instant::now();
        let mut schedule = Schedule::default();
        for step in 0..5 {
            schedule.event(Kind::Layout, start + Duration::from_millis(step));
        }
        assert!(!schedule.ask(start + Duration::from_millis(10)));
        assert!(schedule.ask(start + QUIET));
        assert!(!schedule.ask(start + QUIET + Duration::from_millis(1)));
        assert!(schedule.ask(start + SETTLE + Duration::from_millis(4)));
        assert_eq!(schedule.wake(), None);
    }

    #[test]
    fn a_title_change_is_asked_once_with_no_settling_round() {
        let start = Instant::now();
        let mut schedule = Schedule::default();
        schedule.event(Kind::Title, start);
        assert!(schedule.ask(start + QUIET));
        assert_eq!(schedule.wake(), None);
    }

    #[test]
    fn a_stream_of_events_is_held_to_the_minimum_gap() {
        let start = Instant::now();
        let mut schedule = Schedule::default();
        schedule.event(Kind::Title, start);
        assert!(schedule.ask(start + QUIET));
        schedule.event(Kind::Title, start + QUIET);
        assert!(!schedule.ask(start + QUIET * 2));
        assert!(schedule.ask(start + QUIET + MIN_GAP));
    }

    /// A stand-in for Hyprland. It counts connections to the request socket.
    struct Fake {
        dir: tempfile::TempDir,
        requests: Arc<AtomicUsize>,
        events: Arc<Mutex<Option<UnixStream>>>,
    }

    const MONITORS: &str = r#"[{"id":0,"name":"DP-1","x":0,"y":0,"width":1920,"height":1080,"scale":1.0,"transform":0,"focused":true}]"#;

    impl Fake {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let requests = Arc::new(AtomicUsize::new(0));
            let events = Arc::new(Mutex::new(None));
            let listener = UnixListener::bind(dir.path().join(".socket.sock")).unwrap();
            let count = requests.clone();
            thread::spawn(move || {
                for stream in listener.incoming() {
                    let mut stream = stream.unwrap();
                    let mut request = [0u8; 64];
                    let length = stream.read(&mut request).unwrap();
                    count.fetch_add(1, Ordering::SeqCst);
                    let reply = if request[..length] == *b"j/monitors" {
                        MONITORS
                    } else {
                        "{}"
                    };
                    stream.write_all(reply.as_bytes()).unwrap();
                }
            });
            let listener = UnixListener::bind(dir.path().join(".socket2.sock")).unwrap();
            let slot = events.clone();
            thread::spawn(move || {
                *slot.lock().unwrap() = Some(listener.accept().unwrap().0);
            });
            Self {
                dir,
                requests,
                events,
            }
        }

        fn send(&self, line: &str) {
            let mut guard = self.events.lock().unwrap();
            guard.as_mut().unwrap().write_all(line.as_bytes()).unwrap();
        }

        fn requests(&self) -> usize {
            self.requests.load(Ordering::SeqCst)
        }
    }

    fn settle(ms: u64) {
        thread::sleep(Duration::from_millis(ms));
    }

    #[test]
    fn listening_asks_once_at_the_start_and_then_only_when_an_event_arrives() {
        let fake = Fake::new();
        let feed = Feed::start(fake.dir.path()).unwrap();
        assert_eq!(fake.requests(), 2);
        assert_eq!(feed.desktop().monitors.len(), 1);
        assert_eq!(feed.desktop().version, 1);

        // A second of silence is sixty frames of the old loop.
        settle(1000);
        assert_eq!(fake.requests(), 2);

        fake.send("openlayer>>berang-highlight\nsubmap>>\n");
        settle(300);
        assert_eq!(fake.requests(), 2);

        fake.send("windowtitlev2>>1,Article\n");
        settle(300);
        assert_eq!(fake.requests(), 4);

        fake.send("workspace>>2\nactivewindowv2>>1\n");
        settle(150);
        assert_eq!(fake.requests(), 6);
        settle(500);
        assert_eq!(fake.requests(), 8);

        settle(1000);
        assert_eq!(fake.requests(), 8);
        // Nothing differed between the answers, so nothing was announced.
        assert_eq!(feed.desktop().version, 1);
    }

    #[test]
    fn dropping_the_feed_closes_the_event_connection() {
        let fake = Fake::new();
        let feed = Feed::start(fake.dir.path()).unwrap();
        settle(100);
        drop(feed);
        settle(200);
        let mut guard = fake.events.lock().unwrap();
        let stream = guard.as_mut().unwrap();
        stream
            .set_write_timeout(Some(Duration::from_millis(100)))
            .unwrap();
        let mut closed = false;
        for _ in 0..5 {
            if stream.write_all(b"workspace>>1\n").is_err() {
                closed = true;
                break;
            }
            settle(50);
        }
        assert!(closed);
    }
}
