//! Resolve the word at the audio device's clock to the original AT-SPI text.

use std::collections::HashMap;
use std::io::{Read as _, Write as _};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use atspi::{CoordType, ObjectRefOwned};
use berang_text::page::{NodeId, PageBlock, PageRun, PageSource, start::Rect};
use berang_text::speakable::{Chunk, SourceSpan, word_starts};
use berang_voice::audio::VOICE_RATE;
use futures_util::{future::try_join_all, try_join};
use serde::{Deserialize, de::DeserializeOwned};
use zbus::{Connection, Proxy, blocking, proxy::CacheProperties};

use super::{grab::Target, source::Source};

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

    async fn rects(&self, word: Word, active: &Target, monitor: &Monitor) -> Option<Vec<Rect>> {
        let runs = self.runs.get(word.block)?;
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
        .ok()?;
        let space = coordinate_space(
            frame,
            viewport,
            active,
            monitor.scale,
            self.viewport_fills_frame,
        )?;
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
    }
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
    focused: bool,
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

pub fn hyprland_socket() -> Option<PathBuf> {
    Some(
        PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?)
            .join("hypr")
            .join(std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")?)
            .join(".socket.sock"),
    )
}

fn query<T: DeserializeOwned>(socket: &Path, request: &[u8]) -> Option<T> {
    let mut stream = UnixStream::connect(socket).ok()?;
    let timeout = Some(Duration::from_millis(25));
    stream.set_read_timeout(timeout).ok()?;
    stream.set_write_timeout(timeout).ok()?;
    stream.write_all(request).ok()?;
    let mut reply = Vec::new();
    stream.read_to_end(&mut reply).ok()?;
    serde_json::from_slice(&reply).ok()
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Word {
    block: usize,
    span: SourceSpan,
    start: i64,
}

struct Reading {
    page: Arc<PageGeometry>,
    clock: Arc<dyn Fn() -> i64 + Send + Sync>,
    words: Vec<Word>,
    end: i64,
}

/// The playback worker publishes word timings before queuing their samples. The window
/// worker reads the device clock independently of synthesis and audio queue backpressure.
#[derive(Clone, Default)]
pub struct Track(Arc<Mutex<Option<Reading>>>);

impl Track {
    pub fn start(&self, page: PageGeometry, clock: impl Fn() -> i64 + Send + Sync + 'static) {
        *self.0.lock().unwrap() = Some(Reading {
            page: Arc::new(page),
            clock: Arc::new(clock),
            words: Vec::new(),
            end: 0,
        });
    }

    pub fn append(&self, block: usize, chunk: &Chunk, samples: &[f32]) {
        if samples.is_empty() {
            return;
        }
        let starts = word_starts(&chunk.text, samples, f64::from(VOICE_RATE));
        if let Some(reading) = self.0.lock().unwrap().as_mut() {
            reading
                .words
                .extend(starts.into_iter().zip(&chunk.words).map(|(offset, &span)| {
                    Word {
                        block,
                        span,
                        start: reading.end
                            + ((offset * f64::from(VOICE_RATE)).round() as i64)
                                .min(samples.len() as i64 - 1),
                    }
                }));
            reading.end += samples.len() as i64;
        }
    }

    fn heard(&self) -> Option<(Arc<PageGeometry>, Word, i64)> {
        let lock = self.0.lock().unwrap();
        let reading = lock.as_ref()?;
        let at = (reading.clock)();
        let index = reading
            .words
            .partition_point(|word| word.start <= at)
            .checked_sub(1)?;
        (at < reading.end).then(|| (reading.page.clone(), reading.words[index], at))
    }
}

#[derive(Default)]
pub struct Placement {
    pub player: Option<Monitor>,
    pub highlight: Option<Mark>,
}

pub struct Mark {
    pub monitor: Monitor,
    pub rects: Vec<Rect>,
    pub start: i64,
    pub sample: i64,
    pub measured: Instant,
}

/// Placement updates follow model/Place.tla. Fresh window and text extents are required
/// even for a word that hasn't changed, since the app or page may have moved.
pub async fn placement(socket: &Path, track: &Track) -> Placement {
    let monitors: Vec<Monitor> = query(socket, b"j/monitors").unwrap_or_default();
    let player = monitors.iter().find(|monitor| monitor.focused).cloned();
    let highlight = mark(socket, track, &monitors).await;
    Placement { player, highlight }
}

async fn mark(socket: &Path, track: &Track, monitors: &[Monitor]) -> Option<Mark> {
    let (page, word, _) = track.heard()?;
    let active: Target = query(socket, b"j/activewindow")?;
    if !active.same_window(&page.target) || !active.showing() {
        return None;
    }
    let monitor = monitors
        .iter()
        .find(|m| m.id == active.monitor && m.focused)?;
    let rects = page.rects(word, &active, monitor).await?;
    let now: Target = query(socket, b"j/activewindow")?;
    if !active.same_window(&now)
        || active.at != now.at
        || active.size != now.size
        || active.monitor != now.monitor
        || !now.showing()
    {
        return None;
    }
    let (_, heard, sample) = track.heard()?;
    (heard == word).then(|| Mark {
        monitor: monitor.clone(),
        rects,
        start: word.start,
        sample,
        measured: Instant::now(),
    })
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
    fn translates_utf16_boundaries_into_atspi_character_offsets() {
        let text = "a🦦é";
        assert_eq!(atspi_offset(text, 0), Some((0, 0)));
        assert_eq!(atspi_offset(text, 2), None);
        assert_eq!(atspi_offset(text, 3), Some((2, 5)));
        assert_eq!(atspi_offset(text, 4), Some((3, 7)));
        assert_eq!(atspi_offset(text, 5), None);
    }
}
