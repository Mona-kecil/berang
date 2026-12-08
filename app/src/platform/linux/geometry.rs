//! Resolve the word the session reports to the original AT-SPI text.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use atspi::{CoordType, ObjectRefOwned};
use berang_text::page::{NodeId, PageBlock, PageRun, PageSource, start::Rect};
use berang_text::speakable::SourceSpan;
use futures_util::{future::try_join_all, try_join};
use serde::Deserialize;
use zbus::{Connection, Proxy, blocking, proxy::CacheProperties};

use super::{grab::Target, hyprland::Desktop, source::Source};

pub struct Page {
    pub paragraphs: Vec<String>,
    pub geometry: Option<PageGeometry>,
}

pub struct PageGeometry {
    bus: Connection,
    target: Target,
    frame: ObjectRefOwned,
    viewport: ObjectRefOwned,
    viewport_fills_frame: bool,
    runs: Vec<Vec<PageRun>>,
    nodes: HashMap<NodeId, TextNode>,
}

struct TextNode {
    object: ObjectRefOwned,
    text: String,
}

impl PageGeometry {
    pub(super) fn new(
        source: &Source<'_>,
        bus: blocking::Connection,
        target: Target,
        frame: NodeId,
        viewport: NodeId,
        viewport_bounds: Option<Rect>,
        blocks: &[PageBlock],
    ) -> Self {
        let mut nodes = HashMap::new();
        for run in blocks.iter().flat_map(|block| &block.runs) {
            nodes.entry(run.node).or_insert_with(|| TextNode {
                object: source.object(run.node),
                text: source.node(run.node).value.unwrap_or_default(),
            });
        }
        Self {
            bus: bus.into_inner(),
            frame: source.object(frame),
            viewport: source.object(viewport),
            viewport_fills_frame: viewport_bounds
                .is_some_and(|viewport| fills_frame_at_capture(viewport, &target)),
            target,
            runs: blocks.iter().map(|block| block.runs.clone()).collect(),
            nodes,
        }
    }

    async fn rects(
        &self,
        word: Word,
        active: &Target,
        monitor: &Monitor,
    ) -> Result<Vec<Rect>, Miss> {
        let runs = self.runs.get(word.block).ok_or(Miss::Hidden)?;
        let parts = runs.iter().filter_map(|run| {
            let start = word.span.start.max(run.start);
            let end = word.span.end.min(run.end);
            (start < end).then_some(async move {
                let node = self.nodes.get(&run.node)?;
                node.extent(
                    &self.bus,
                    run.offset + start - run.start,
                    run.offset + end - run.start,
                )
                .await
            })
        });
        let parts = async { try_join_all(parts.map(|part| async { part.await.ok_or(()) })).await };
        let (frame, viewport, parts) = try_join!(
            component(&self.bus, &self.frame),
            component(&self.bus, &self.viewport),
            parts
        )
        .map_err(|_| Miss::Hidden)?;
        // The app reports a frame that isn't the window Hyprland last described.
        let space = coordinate_space(
            frame,
            viewport,
            active,
            monitor.scale,
            self.viewport_fills_frame,
        )
        .ok_or(Miss::Stale)?;
        let window = active.rect();
        let viewport = space.screen(viewport);
        let output = monitor.rect();
        // The compositor draws this above other apps. Drop offscreen or partially clipped words.
        parts
            .into_iter()
            .map(|rect| {
                let rect = space.screen(rect);
                (contains(viewport, rect) && contains(window, rect) && contains(output, rect))
                    .then(|| translate(rect, [-output.x, -output.y]))
            })
            .collect::<Option<Vec<_>>>()
            .filter(|rects| !rects.is_empty())
            .ok_or(Miss::Hidden)
    }
}

/// Why a word has no rectangle to draw.
#[derive(Debug, PartialEq, Eq)]
enum Miss {
    /// Scrolled out of view, clipped, or not reported by the app.
    Hidden,
    /// The app's window and Hyprland's cached window disagree, so the cache may be out of date.
    Stale,
}

impl TextNode {
    async fn extent(&self, bus: &Connection, start: u32, end: u32) -> Option<Rect> {
        let (from, start_byte) = atspi_offset(&self.text, start)?;
        let (to, end_byte) = atspi_offset(&self.text, end)?;
        let expected = self.text.get(start_byte..end_byte)?;
        let text = proxy(bus, &self.object, "org.a11y.atspi.Text").await.ok()?;
        let offsets = (from, to);
        let range_offsets = (from, to, CoordType::Screen);
        let first_offset = (from, CoordType::Screen);
        let (actual, range, first) = try_join!(
            text.call::<_, _, String>("GetText", &offsets),
            text.call::<_, _, Extent>("GetRangeExtents", &range_offsets),
            text.call::<_, _, Extent>("GetCharacterExtents", &first_offset),
        )
        .ok()?;
        let range = rect(range)?;
        let first = rect(first)?;
        // A bounding box across lines would also cover unrelated words.
        (actual == expected && range.height <= first.height + 2.0).then_some(range)
    }
}

/// AT-SPI counts Unicode characters, while the shared text reader counts UTF-16 units.
fn atspi_offset(text: &str, utf16: u32) -> Option<(i32, usize)> {
    let mut remaining = utf16;
    for (index, (byte, ch)) in text.char_indices().enumerate() {
        if remaining == 0 {
            return Some((index as i32, byte));
        }
        remaining = remaining.checked_sub(ch.len_utf16() as u32)?;
    }
    (remaining == 0).then(|| (text.chars().count() as i32, text.len()))
}

async fn proxy<'a>(
    bus: &'a Connection,
    object: &'a ObjectRefOwned,
    interface: &'a str,
) -> zbus::Result<Proxy<'a>> {
    zbus::proxy::Builder::new(bus)
        .destination(object.name().expect("non-null object").clone())?
        .path(object.path().clone())?
        .interface(interface)?
        .cache_properties(CacheProperties::No)
        .build()
        .await
}

type Extent = (i32, i32, i32, i32);

async fn component(bus: &Connection, object: &ObjectRefOwned) -> Result<Rect, ()> {
    let component = proxy(bus, object, "org.a11y.atspi.Component")
        .await
        .map_err(|_| ())?;
    rect(
        component
            .call("GetExtents", &(CoordType::Screen,))
            .await
            .map_err(|_| ())?,
    )
    .ok_or(())
}

fn rect((x, y, w, h): Extent) -> Option<Rect> {
    (w > 0 && h > 0).then_some(Rect {
        x: x.into(),
        y: y.into(),
        width: w.into(),
        height: h.into(),
    })
}

fn translate(rect: Rect, [dx, dy]: [f64; 2]) -> Rect {
    Rect {
        x: rect.x + dx,
        y: rect.y + dy,
        ..rect
    }
}

fn contains(outer: Rect, inner: Rect) -> bool {
    inner.x >= outer.x
        && inner.y >= outer.y
        && inner.x + inner.width <= outer.x + outer.width
        && inner.y + inner.height <= outer.y + outer.height
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 2.0
}

fn fills_frame_at_capture(viewport: Rect, target: &Target) -> bool {
    let [width, height] = target.size;
    let scale = viewport.width / width;
    // The captured viewport is in Window coordinates and may already be scaled.
    close(viewport.x, 0.0) && scale >= 0.99 && close(viewport.y + viewport.height, height * scale)
}

#[derive(Debug, PartialEq)]
struct CoordinateSpace {
    origin: [f64; 2],
    scale: f64,
}

impl CoordinateSpace {
    fn screen(&self, rect: Rect) -> Rect {
        Rect {
            x: self.origin[0] + rect.x / self.scale,
            y: self.origin[1] + rect.y / self.scale,
            width: rect.width / self.scale,
            height: rect.height / self.scale,
        }
    }
}

/// Chromium's Screen extents can be relative to the window. At fractional scale its
/// frame is logical, while the document and text extents are in device pixels.
fn coordinate_space(
    frame: Rect,
    viewport: Rect,
    active: &Target,
    output_scale: f64,
    viewport_fills_frame: bool,
) -> Option<CoordinateSpace> {
    let window = active.rect();
    if !close(frame.width, window.width) || !close(frame.height, window.height) {
        return None;
    }
    let space = if close(frame.x, 0.0) && close(frame.y, 0.0) {
        let scaled_viewport = output_scale != 1.0
            && close(viewport.x, 0.0)
            && close(viewport.width, window.width * output_scale)
            && close(viewport.y + viewport.height, window.height * output_scale);
        CoordinateSpace {
            origin: [window.x - frame.x, window.y - frame.y],
            scale: if scaled_viewport { output_scale } else { 1.0 },
        }
    } else if close(frame.x, window.x) && close(frame.y, window.y) {
        CoordinateSpace {
            origin: [0.0, 0.0],
            scale: 1.0,
        }
    } else {
        return None;
    };
    let tolerance = Rect {
        x: window.x - 2.0,
        y: window.y - 2.0,
        width: window.width + 4.0,
        height: window.height + 4.0,
    };
    let viewport = space.screen(viewport);
    // Chrome can resize the frame before it refreshes the document and text extents.
    // If the viewport reached the frame edges at Read, wait for those edges to agree again.
    let agrees = !viewport_fills_frame
        || (close(viewport.width, window.width)
            && close(viewport.y + viewport.height, window.y + window.height));
    (agrees && contains(tolerance, viewport)).then_some(space)
}

impl Target {
    fn rect(&self) -> Rect {
        let [x, y] = self.at;
        let [width, height] = self.size;
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    fn same_window(&self, other: &Self) -> bool {
        self.address == other.address && self.pid == other.pid && self.title == other.title
    }

    fn showing(&self) -> bool {
        self.mapped && self.visible && !self.hidden
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Monitor {
    id: i32,
    pub name: String,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    scale: f64,
    transform: u8,
    pub(super) focused: bool,
}

impl Monitor {
    pub fn rect(&self) -> Rect {
        let (width, height) = if self.transform.is_multiple_of(2) {
            (self.width, self.height)
        } else {
            (self.height, self.width)
        };
        Rect {
            x: self.x.into(),
            y: self.y.into(),
            width: (f64::from(width) / self.scale).round(),
            height: (f64::from(height) / self.scale).round(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Word {
    block: usize,
    span: SourceSpan,
    /// Counts the words heard so far, so the same span read twice is still a new word.
    serial: u64,
    heard: Instant,
}

struct Reading {
    id: u64,
    page: Arc<PageGeometry>,
    word: Option<Word>,
    serial: u64,
}

/// The session reports each word as it is heard, keyed by the page it belongs to. The window worker resolves
/// that word against the app's geometry. It runs when the word, the playback state, or Hyprland's layout
/// changes, and while a word is on screen at the pace `Pace` gives. It never runs otherwise.
#[derive(Clone)]
pub struct Track {
    reading: Arc<Mutex<Option<Reading>>>,
    playing: Arc<AtomicBool>,
    wake: (async_channel::Sender<()>, async_channel::Receiver<()>),
}

impl Default for Track {
    fn default() -> Self {
        Self {
            reading: Arc::default(),
            playing: Arc::default(),
            wake: async_channel::bounded(1),
        }
    }
}

/// How often the worker looks at the app again while nothing else has changed. A word has to be found again
/// at its place because the page may have scrolled, and the app tells nothing about that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pace {
    /// No word is marked, so there is nothing to look at.
    Still,
    Paused,
    Playing,
}

impl Pace {
    pub fn recheck(self) -> Option<Duration> {
        match self {
            Pace::Still => None,
            Pace::Paused => Some(Duration::from_millis(250)),
            Pace::Playing => Some(Duration::from_millis(50)),
        }
    }
}

impl Track {
    /// Keeps the geometry of page `id` until the session discards it or another page replaces it.
    pub fn begin(&self, id: u64, page: PageGeometry) {
        *self.reading.lock().unwrap() = Some(Reading {
            id,
            page: Arc::new(page),
            word: None,
            serial: 0,
        });
        self.wake();
    }

    /// The word being heard on page `id`. A page that isn't the one held changes nothing.
    pub fn heard(&self, id: u64, block: u32, word: Option<SourceSpan>) {
        if let Some(reading) = self.reading.lock().unwrap().as_mut()
            && reading.id == id
        {
            reading.serial += 1;
            reading.word = word.map(|span| Word {
                block: block as usize,
                span,
                serial: reading.serial,
                heard: Instant::now(),
            });
            self.wake();
        }
    }

    pub fn hide(&self) {
        if let Some(reading) = self.reading.lock().unwrap().as_mut() {
            reading.word = None;
        }
        self.wake();
    }

    pub fn clear(&self) {
        *self.reading.lock().unwrap() = None;
        self.wake();
    }

    pub fn set_playing(&self, playing: bool) {
        if self.playing.swap(playing, Ordering::AcqRel) != playing {
            self.wake();
        }
    }

    pub fn pace(&self) -> Pace {
        let marked = self
            .reading
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|reading| reading.word.is_some());
        match (marked, self.playing.load(Ordering::Acquire)) {
            (false, _) => Pace::Still,
            (true, false) => Pace::Paused,
            (true, true) => Pace::Playing,
        }
    }

    /// Ready when something the worker looks at has changed.
    pub fn woken(&self) -> async_channel::Receiver<()> {
        self.wake.1.clone()
    }

    pub fn wake(&self) {
        let _ = self.wake.0.try_send(());
    }

    fn current(&self) -> Option<(Arc<PageGeometry>, Word)> {
        let lock = self.reading.lock().unwrap();
        let reading = lock.as_ref()?;
        Some((reading.page.clone(), reading.word?))
    }
}

#[derive(Default)]
pub struct Placement {
    pub player: Option<Monitor>,
    pub highlight: Option<Mark>,
    /// The serial of a word that couldn't be placed because the cached window looks out of date.
    pub stale: Option<u64>,
}

pub struct Mark {
    pub monitor: Monitor,
    pub rects: Vec<Rect>,
    pub serial: u64,
    pub heard: Instant,
    pub measured: Instant,
}

/// Placement updates follow model/PlaceEvents.tla and model/Place.tla. The window comes from the cached
/// Hyprland state, and the app's own extents are measured again every time, since the page may have scrolled.
pub async fn placement(desktop: &Desktop, track: &Track) -> Placement {
    let player = desktop.focused().cloned();
    let (highlight, stale) = match mark(desktop, track).await {
        Ok(mark) => (mark, None),
        Err(serial) => (None, Some(serial)),
    };
    Placement {
        player,
        highlight,
        stale,
    }
}

/// `Err` carries the serial of a word that the cached window state can't place.
async fn mark(desktop: &Desktop, track: &Track) -> Result<Option<Mark>, u64> {
    let Some((page, word)) = track.current() else {
        return Ok(None);
    };
    let Some(active) = &desktop.active else {
        return Ok(None);
    };
    if !active.same_window(&page.target) || !active.showing() {
        return Ok(None);
    }
    let Some(monitor) = desktop
        .monitors
        .iter()
        .find(|m| m.id == active.monitor && m.focused)
    else {
        return Ok(None);
    };
    let rects = match page.rects(word, active, monitor).await {
        Ok(rects) => rects,
        Err(Miss::Hidden) => return Ok(None),
        Err(Miss::Stale) => return Err(word.serial),
    };
    let Some((_, current)) = track.current() else {
        return Ok(None);
    };
    Ok((current == word).then(|| Mark {
        monitor: monitor.clone(),
        rects,
        serial: word.serial,
        heard: word.heard,
        measured: Instant::now(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target() -> Target {
        serde_json::from_value(serde_json::json!({
            "pid": 42, "title": "Article", "address": "0x42", "at": [2560, 720],
            "size": [1000, 600], "monitor": 0, "mapped": true, "hidden": false, "xwayland": false
        }))
        .unwrap()
    }

    #[test]
    fn aligns_local_extents_to_the_current_output_and_accepts_screen_extents() {
        let active = target();
        let frame = active.rect();
        let local = Rect {
            x: 0.0,
            y: 0.0,
            ..frame
        };
        assert_eq!(
            coordinate_space(frame, frame, &active, 1.0, true)
                .unwrap()
                .screen(frame),
            frame
        );
        assert_eq!(
            coordinate_space(local, local, &active, 1.0, true)
                .unwrap()
                .screen(local),
            frame
        );
        assert!(coordinate_space(Rect { x: 100.0, ..frame }, local, &active, 1.0, true).is_none());
        assert!(
            coordinate_space(
                Rect {
                    width: 1500.0,
                    ..local
                },
                local,
                &active,
                1.0,
                true
            )
            .is_none()
        );
    }

    #[test]
    fn chromium_can_mix_a_logical_frame_and_a_physical_viewport() {
        let active = target();
        let local = Rect {
            x: 0.0,
            y: 0.0,
            ..active.rect()
        };
        let viewport = Rect {
            x: 0.0,
            y: 84.0,
            width: 1500.0,
            height: 816.0,
        };
        let space = coordinate_space(local, viewport, &active, 1.5, true).unwrap();
        assert_eq!(
            space.screen(viewport),
            Rect {
                y: active.at[1] + 56.0,
                height: 544.0,
                ..active.rect()
            }
        );
    }

    #[test]
    fn old_viewport_is_rejected_when_the_frame_resizes_first() {
        let active = target();
        let frame = Rect {
            x: 0.0,
            y: 0.0,
            ..active.rect()
        };
        let stale = Rect {
            x: 0.0,
            y: 84.0,
            width: 800.0,
            height: 420.0,
        };
        assert!(coordinate_space(frame, stale, &active, 1.0, true).is_none());
    }

    #[test]
    fn nothing_is_looked_at_again_unless_a_word_is_marked() {
        assert_eq!(Pace::Still.recheck(), None);
        assert_eq!(Pace::Paused.recheck(), Some(Duration::from_millis(250)));
        assert_eq!(Pace::Playing.recheck(), Some(Duration::from_millis(50)));
        let track = Track::default();
        assert_eq!(track.pace(), Pace::Still);
        track.set_playing(true);
        assert_eq!(track.pace(), Pace::Still);
        track.set_playing(false);
        assert_eq!(track.pace(), Pace::Still);
    }

    #[test]
    fn the_worker_is_woken_once_per_change_and_never_queues_more() {
        let track = Track::default();
        let woken = track.woken();
        assert!(woken.try_recv().is_err());
        track.set_playing(true);
        track.set_playing(true);
        assert!(woken.try_recv().is_ok());
        assert!(woken.try_recv().is_err());
        track.hide();
        track.hide();
        track.clear();
        assert!(woken.try_recv().is_ok());
        assert!(woken.try_recv().is_err());
    }

    #[test]
    fn translates_utf16_boundaries_into_atspi_character_offsets() {
        let text = "a🦦é";
        assert_eq!(atspi_offset(text, 0), Some((0, 0)));
        assert_eq!(atspi_offset(text, 2), None);
        assert_eq!(atspi_offset(text, 3), Some((2, 5)));
        assert_eq!(atspi_offset(text, 4), Some((3, 7)));
        assert_eq!(atspi_offset(text, 5), None);
    }
}
