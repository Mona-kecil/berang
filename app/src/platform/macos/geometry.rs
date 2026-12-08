//! Where the word being heard is on screen. Mirrors `Highlight.update` in `Highlight.swift`.
//!
//! The grabber keeps the window it read (`begin`), and the highlight asks where the sentence and the word are
//! drawn now (`locate`), as the page scrolls or its window moves.

use std::cell::RefCell;
use std::hash::{Hash as _, Hasher as _};
use std::sync::{Arc, Mutex};

use berang_text::page::start::{Rect, text_area_line};
use objc2_app_kit::NSWorkspace;
use objc2_application_services::AXTextMarkerRange;
use objc2_core_foundation::CFType;

use super::element::{AxElement, element_of, text_of, url_of};
use crate::highlight::{Marks, Spot};
use crate::platform::ax::layout::{Layout, Measure, visible};
use crate::platform::ax::source::Element as _;

impl Measure for AxElement {
    fn bounds_for_range(&self, location: u32, length: u32) -> Option<Rect> {
        AxElement::bounds_for_range(self, location, length)
    }

    fn frame(&self) -> Option<Rect> {
        self.rect("AXFrame")
    }
}

/// The page Berang read: where each of its blocks is drawn, and the part of it on screen.
pub struct PageGeometry {
    pid: i32,
    layout: Layout<AxElement>,
    viewport: AxElement,
    /// What the viewport is scrolled inside.
    clip: AxElement,
    /// What the viewport showed when it was read, to tell a page that changed since.
    version: Option<u64>,
}

impl PageGeometry {
    pub fn new(pid: i32, layout: Layout<AxElement>, viewport: AxElement, clip: AxElement) -> Self {
        let version = version(&viewport);
        Self {
            pid,
            layout,
            viewport,
            clip,
            version,
        }
    }

    /// The text selected now in the page as Berang copied it: the block it starts in, and the text. The page is asked,
    /// not the window in front. A selection on a page that has changed since, by a followed link or in another tab,
    /// is in none of the copy's elements, so it is nothing too (model/Jump.tla, AskReadPage).
    fn selected(&self) -> Option<(u32, String)> {
        if version(&self.viewport) != self.version {
            return None;
        }
        let (block, text) = match self.viewport.string("AXRole")?.as_str() {
            "AXTextArea" => {
                let range = self
                    .viewport
                    .range("AXSelectedTextRange")
                    .filter(|range| range.length > 0)?;
                let text = self.viewport.string("AXSelectedText")?;
                let line = text_area_line(&self.layout.first_offsets(), range.location);
                (line as usize, text)
            }
            _ => self.web_selected()?,
        };
        (!text.is_empty()).then(|| (u32::try_from(block).unwrap_or(u32::MAX), text))
    }

    /// The block a web area's selection starts in, and the selected text.
    fn web_selected(&self) -> Option<(usize, String)> {
        let web = &self.viewport;
        let range = web.copy("AXSelectedTextMarkerRange")?;
        let marker = range.downcast_ref::<AXTextMarkerRange>()?;
        // SAFETY: `marker` is a text marker range.
        let start = unsafe { marker.start_marker() };
        let found = web.copy_with(
            "AXUIElementForTextMarker",
            <_ as AsRef<CFType>>::as_ref(&*start),
        )?;
        let mut candidate = element_of(&found);
        // The marker can name the text element or one of its parents, such as a link.
        for _ in 0..4 {
            let element = candidate?;
            if let Some(block) = self.layout.block_of(|run| run.same(&element)) {
                let text = web
                    .copy_with("AXStringForTextMarkerRange", &range)
                    .and_then(|text| text_of(&text))
                    .unwrap_or_default();
                return Some((block, text));
            }
            candidate = element.element("AXParent");
        }
        None
    }

    /// The part of the viewport on screen. Books lays a chapter out in columns and reports the frame of the whole
    /// chapter, off screen, so then the clip is the viewport.
    pub fn viewport_frame(&self) -> Option<Rect> {
        let clip = self.clip.rect("AXFrame");
        visible(self.viewport.rect("AXFrame"), clip).or(clip)
    }

    /// The highlight floats above every app, so it shows only while the page's app is in front. Over another app it
    /// would mark text that isn't there.
    fn in_front(&self) -> bool {
        NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .is_some_and(|app| app.processIdentifier() == self.pid)
    }
}

/// Detects edits to a text area, and navigation in a web area that reused its accessibility element.
fn version(viewport: &AxElement) -> Option<u64> {
    let text = match viewport.string("AXRole")?.as_str() {
        "AXTextArea" => viewport.string("AXValue")?,
        "AXWebArea" => {
            let url = viewport.copy("AXURL")?;
            url_of(&url)?
        }
        _ => return None,
    };
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    Some(hasher.finish())
}

/// The page held for the session's request `id`. Set by the grabber thread, read on the main thread.
static HELD: Mutex<Option<(u64, Arc<PageGeometry>)>> = Mutex::new(None);

pub fn begin(id: u64, geometry: PageGeometry) {
    *HELD.lock().expect("held page") = Some((id, Arc::new(geometry)));
}

pub fn clear() {
    *HELD.lock().expect("held page") = None;
    LAST.with(|last| last.take());
}

fn held(id: u64) -> Option<Arc<PageGeometry>> {
    HELD.lock()
        .expect("held page")
        .as_ref()
        .filter(|(held, _)| *held == id)
        .map(|(_, geometry)| geometry.clone())
}

/// The text selected in the page held for request `page`, as the session takes a selection (model/Jump.tla). Called
/// when reading starts, to remember what was selected then, and at each press of the read shortcut.
pub fn selection(page: u64) -> Option<berang_session::Selection> {
    let (block, text) = held(page)?.selected()?;
    Some(berang_session::Selection { page, block, text })
}

/// Asks the app to scroll the block's first run into view.
pub fn scroll(page: u64, block: u32) {
    if let Some(geometry) = held(page)
        && let Some(run) = geometry.layout.runs(block as usize).first()
    {
        run.element.scroll_to_visible();
    }
}

/// What was drawn last, so that each tick asks only where the sentence's first letter is.
struct Located {
    spot: Spot,
    /// Where the sentence's first letter was drawn; when it moves, the page or its window moved.
    anchor: Option<Rect>,
    marks: Option<Marks>,
}

thread_local! {
    static LAST: RefCell<Option<Located>> = const { RefCell::new(None) };
}

/// Where the sentence and word are on screen now, or none when they aren't known or can't be seen. Called on the
/// main thread, for each new word and then each tick while it is heard. Each tick asks only where the sentence's
/// first letter is; the rest is asked again when that moves, as it does when the page scrolls or its window moves.
pub fn locate(spot: &Spot) -> Option<Marks> {
    let geometry = held(spot.page)?;
    if !geometry.in_front() {
        LAST.with(|last| last.take());
        return None;
    }
    let block = spot.block as usize;
    let sentence = spot.sentence.start..spot.sentence.end;
    let first = geometry.layout.anchor(block, &sentence);
    let previous = LAST
        .with(|last| last.take())
        .filter(|last| last.anchor == first && same_sentence(&last.spot, spot));
    let marks = match previous {
        Some(last) if last.spot.word == spot.word => last.marks,
        changed => {
            let word = spot
                .word
                .and_then(|word| geometry.layout.frame_of(block, word.start..word.end));
            match changed.and_then(|last| last.marks) {
                // The sentence stayed where it was, and only the word moved on.
                Some(marks) => Some(Marks { word, ..marks }),
                None => geometry.viewport_frame().map(|viewport| Marks {
                    viewport,
                    sentence: geometry.layout.sentence(block, &sentence, first),
                    word,
                }),
            }
        }
    };
    LAST.with(|last| {
        last.replace(Some(Located {
            spot: *spot,
            anchor: first,
            marks: marks.clone(),
        }))
    });
    marks
}

fn same_sentence(a: &Spot, b: &Spot) -> bool {
    a.page == b.page && a.block == b.block && a.sentence == b.sentence
}
