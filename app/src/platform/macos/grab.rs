//! Reads the main text of an app's window through the Accessibility API. Mirrors `TextGrab.swift` and `Start.swift`.
//! The Mac keeps the window it read, so the highlight can ask where each word is drawn (`geometry`).
//!
//! A PDF or an image that the app shows from a file is read from the file (`document`). Left for a later slice: a
//! selection in a PDF.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use berang_text::page::start::{
    BlockExtents, Rect, Selection, Start, StartPoint, TextRange, text_area_line, text_area_start,
    web_start,
};
use berang_text::page::{
    self, DocumentKind, NodeId, PageBlock, PageSource, Reading, Role, ViewportKind,
};
use berang_voice::audio::Gate;
use objc2_application_services::{AXIsProcessTrusted, AXTextMarkerRange};
use objc2_core_foundation::CFType;
use objc2_foundation::{NSBundle, NSString};

use super::document;
use super::element::{AxElement, element_of, text_of, url_of};
use super::frontmost::Target;
use super::geometry::PageGeometry;
use crate::platform::ax::address::{is_google_doc, without_fragment};
use crate::platform::ax::layout::{Layout, Run, visible};
use crate::platform::ax::source::Source;

/// WebKit and Chrome build a page's accessibility tree on the first request, so the first read of a page can find
/// only the window, or a page with no text yet. Such a read tries again, this many times.
const RETRIES: usize = 3;
const RETRY_AFTER: Duration = Duration::from_millis(250);
/// A read with this much text is a page, even when it shows no document.
const ENOUGH_TEXT: usize = 200;

#[derive(Debug)]
pub enum GrabError {
    NotTrusted,
    NoWindow,
    /// The focused editor shows no text until the app's screen reader mode is on. How to turn it on.
    EditorHidden(String),
    Cancelled,
}

impl std::fmt::Display for GrabError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotTrusted => f.write_str(NOT_TRUSTED),
            Self::NoWindow => f.write_str("The app has no window to read."),
            Self::EditorHidden(how) => f.write_str(how),
            Self::Cancelled => f.write_str("Read was cancelled"),
        }
    }
}

impl std::error::Error for GrabError {}

pub const NOT_TRUSTED: &str = "Berang needs Accessibility access to read other apps. Turn it on in System Settings > Privacy & Security > Accessibility.";

pub fn trusted() -> bool {
    // SAFETY: Takes no arguments.
    unsafe { AXIsProcessTrusted() }
}

/// What the window showed, and where each block of it is drawn.
pub struct Grabbed {
    pub app: String,
    pub window: String,
    pub blocks: Vec<String>,
    pub start: Start,
    pub address: Option<String>,
    pub geometry: PageGeometry,
    /// The selection present when this page was captured (model/Jump.tla, Remember).
    pub selection: Option<(u32, String)>,
}

/// Reads the focused window of `target`.
pub fn grab(target: &Target, gate: &Gate) -> Result<Grabbed, GrabError> {
    if !trusted() {
        return Err(GrabError::NotTrusted);
    }
    let app = AxElement::application(target.pid);
    let window = window_of(&app)?;
    for attempt in 0..=RETRIES {
        if attempt == 0
            && let Some(read) = document::image(target, &window)
        {
            return Ok(read);
        }
        let source = Source::new_lazy(figure_names, gate.clone());
        let root = source.id_of(&window);
        let focused = app
            .element("AXFocusedUIElement")
            .map(|element| source.id_of(&element));
        if let Some(how) = focused.and_then(|focused| hidden_editor_hint(focused, root, &source)) {
            return Err(GrabError::EditorHidden(how));
        }
        if attempt == 0
            && let Some(file) = page::find_document(&source, root)
            && file.kind != DocumentKind::Web
            && let Some(read) = document::pdf(target, &window, &source.element(file.node))
        {
            return if gate.stopped() {
                Err(GrabError::Cancelled)
            } else {
                Ok(read)
            };
        }
        let reading = page::read(&source, root, focused);
        if source.cancelled() {
            return Err(GrabError::Cancelled);
        }
        let text: usize = reading.blocks.iter().map(|block| block.text.len()).sum();
        if (reading.viewport != root && !reading.blocks.is_empty())
            || attempt == RETRIES
            || text >= ENOUGH_TEXT
        {
            return Ok(grabbed(target, &window, &source, &reading));
        }
        std::thread::sleep(RETRY_AFTER);
    }
    unreachable!("the last attempt returns")
}

fn grabbed(
    target: &Target,
    window: &AxElement,
    source: &Source<AxElement>,
    reading: &Reading,
) -> Grabbed {
    let viewport = source.element(reading.viewport);
    let clip = scroll_area_around(&viewport).unwrap_or_else(|| window.clone());
    let layout = Layout::new(
        reading
            .blocks
            .iter()
            .map(|block| {
                block
                    .runs
                    .iter()
                    .map(|run| Run {
                        element: source.element(run.node),
                        start: run.start,
                        end: run.end,
                        offset: run.offset,
                    })
                    .collect()
            })
            .collect(),
    );
    let started = Instant::now();
    let (start, text_selection) = start_block(reading, source, &layout, &viewport, &clip);
    crate::log(&format!(
        "start={} {:?} in {:.0} ms",
        start.block,
        start.point,
        started.elapsed().as_secs_f64() * 1000.0
    ));
    let address = address(window, &viewport);
    let geometry = match reading.viewport_kind {
        ViewportKind::TextArea => PageGeometry::with_version(
            target.pid,
            layout,
            viewport.clone(),
            clip,
            source
                .node(reading.viewport)
                .value
                .as_deref()
                .map(PageGeometry::hash_version),
        ),
        _ => PageGeometry::new(target.pid, layout, viewport.clone(), clip),
    };
    let selection = match reading.viewport_kind {
        ViewportKind::TextArea => text_selection.and_then(|(range, offsets)| {
            (range.length > 0).then(|| {
                let text = viewport.string("AXSelectedText")?;
                let block = text_area_line(&offsets, range.location);
                (!text.is_empty()).then_some((block, text))
            })?
        }),
        ViewportKind::Document => geometry.selected_current(),
        ViewportKind::Window => None,
    };
    Grabbed {
        app: target.name.clone(),
        window: window.string("AXTitle").unwrap_or_default(),
        blocks: reading
            .blocks
            .iter()
            .map(|block| block.text.clone())
            .collect(),
        start,
        address,
        geometry,
        selection,
    }
}

/// The focused window, or else the main one. A locked screen or a broken app can report the application itself as
/// its window.
fn window_of(app: &AxElement) -> Result<AxElement, GrabError> {
    ["AXFocusedWindow", "AXMainWindow"]
        .into_iter()
        .filter_map(|attribute| app.element(attribute))
        .find(|window| window.string("AXRole").as_deref() == Some("AXWindow"))
        .ok_or(GrabError::NoWindow)
}

/// What browsers call a figure. The name is localized; WebKit's comes from WebCore's strings.
fn figure_names() -> &'static [String] {
    static NAMES: OnceLock<Vec<String>> = OnceLock::new();
    NAMES.get_or_init(|| {
        let mut names = vec!["figure".to_owned()];
        let path = NSString::from_str(
            "/System/Library/Frameworks/WebKit.framework/Frameworks/WebCore.framework",
        );
        if let Some(bundle) = NSBundle::bundleWithPath(&path) {
            let key = NSString::from_str("figure");
            let name = bundle
                .localizedStringForKey_value_table(&key, None, None)
                .to_string();
            if !names.contains(&name) {
                names.push(name);
            }
        }
        names
    })
}

/// How to show the text of a focused editor that keeps it out of the accessibility tree, as code editors such as
/// VS Code and Google Docs do until asked. VS Code says how.
fn hidden_editor_hint(
    focused: NodeId,
    window: NodeId,
    source: &Source<AxElement>,
) -> Option<String> {
    let node = source.node(focused);
    if node.role != Role::TextArea || !node.value.as_deref().unwrap_or_default().is_empty() {
        return None;
    }
    if let Some(hint) = source.element(focused).string("AXDescription")
        && hint.to_lowercase().contains("screen reader")
    {
        return Some(hint);
    }
    let document = page::find_document(source, window)?;
    (document.kind != DocumentKind::PdfPages
        && source.url(document.node).is_some_and(|url| is_google_doc(&url))).then(|| {
        "In Google Docs, choose Tools > Accessibility, turn on screen reader support and braille support, then choose Read again."
            .to_owned()
    })
}

/// What the viewport is scrolled inside. A web area's frame covers the whole page, not the part on screen.
pub(super) fn scroll_area_around(element: &AxElement) -> Option<AxElement> {
    let mut parent = element.element("AXParent");
    for _ in 0..4 {
        let area = parent?;
        if area.string("AXRole").as_deref() == Some("AXScrollArea") {
            return Some(area);
        }
        parent = area.element("AXParent");
    }
    None
}

/// The window's document, or the web area's URL, without a #fragment so every section of a page shares one address.
pub(super) fn address(window: &AxElement, viewport: &AxElement) -> Option<String> {
    let page_url = || {
        let value = viewport.copy("AXURL")?;
        url_of(&value)
    };
    window
        .string("AXDocument")
        .or_else(page_url)
        .map(|address| without_fragment(&address))
}

/// Where to start reading `reading`, shown by `viewport`: a web area, a text area, or a window.
fn start_block(
    reading: &Reading,
    source: &Source<AxElement>,
    layout: &Layout<AxElement>,
    viewport: &AxElement,
    clip: &AxElement,
) -> (Start, Option<(TextRange, Vec<u32>)>) {
    let screen_start = Start {
        block: 0,
        point: StartPoint::Screen,
    };
    match reading.viewport_kind {
        ViewportKind::Window => (screen_start, None),
        ViewportKind::Document => {
            let Some(screen) = visible(viewport.rect("AXFrame"), clip.rect("AXFrame")) else {
                return (screen_start, None);
            };
            let selection = web_selection(source, viewport, &reading.blocks);
            (
                web_start(
                    reading.blocks.len() as u32,
                    screen,
                    selection,
                    &WebExtents { layout, screen },
                ),
                None,
            )
        }
        ViewportKind::TextArea => {
            let offsets: Vec<u32> = reading
                .blocks
                .iter()
                .map(|block| block.runs.first().map_or(0, |run| run.offset))
                .collect();
            let selected = viewport.range("AXSelectedTextRange");
            let start = text_area_start(
                &offsets,
                viewport.range("AXVisibleCharacterRange"),
                selected,
            );
            (start, selected.map(|range| (range, offsets)))
        }
    }
}

/// The selection or click in a web page: the block its start is in, and whether text is selected.
fn web_selection(
    source: &Source<AxElement>,
    web: &AxElement,
    blocks: &[PageBlock],
) -> Option<Selection> {
    let range = web.copy("AXSelectedTextMarkerRange")?;
    let marker = range.downcast_ref::<AXTextMarkerRange>()?;
    // SAFETY: `marker` is a text marker range.
    let start = unsafe { marker.start_marker() };
    let element = web.copy_with(
        "AXUIElementForTextMarker",
        <_ as AsRef<CFType>>::as_ref(&*start),
    )?;
    let mut candidate = element_of(&element);
    let mut first_block: HashMap<NodeId, usize> = HashMap::new();
    for (index, block) in blocks.iter().enumerate() {
        for run in &block.runs {
            first_block.entry(run.node).or_insert(index);
        }
    }
    // The marker can name the text element or one of its parents, such as a link.
    for _ in 0..4 {
        let element = candidate?;
        if let Some(&block) = source
            .find(&element)
            .and_then(|node| first_block.get(&node))
        {
            let selected = web
                .copy_with("AXStringForTextMarkerRange", &range)
                .and_then(|text| text_of(&text))
                .unwrap_or_default();
            let block = block as u32;
            return Some(if selected.is_empty() {
                Selection::Caret { block }
            } else {
                Selection::Range { block }
            });
        }
        candidate = element.element("AXParent");
    }
    None
}

/// Where the blocks of a web page are, for finding the one on screen. Chrome clamps the frame of an element outside
/// its viewport to the edge it left by: a sliver one point high at the top, and nothing at the bottom. The reader
/// takes a block with no frame to be above the screen, which would break its search for the first block on screen,
/// so a sliver is placed just above the screen and a block with no frame just below it.
struct WebExtents<'a> {
    layout: &'a Layout<AxElement>,
    screen: Rect,
}

impl BlockExtents for WebExtents<'_> {
    fn extent(&self, block: u32) -> Option<Rect> {
        let screen = self.screen;
        Some(match self.layout.extent(block) {
            Some(frame) if frame.height > SLIVER => frame,
            Some(frame) => Rect {
                y: screen.y - SLIVER,
                height: SLIVER,
                ..frame
            },
            None => Rect {
                y: screen.y + screen.height,
                height: SLIVER,
                ..screen
            },
        })
    }
}

/// No line of text is this high or lower.
const SLIVER: f64 = 1.0;
