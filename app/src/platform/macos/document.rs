//! A PDF or an image that Preview or Safari shows from a file is read from the file, not from the window. Mirrors
//! `readPDFFile` in `PDFText.swift` and `readImageFile` in `OCR.swift`. A PDF from the web has no file, so it is read
//! from the accessibility tree like any page.
//!
//! The paragraphs of a file keep no place in the window, so these pages have no highlight.

use berang_text::page::start::{Rect, Start, StartPoint};
use berang_text::pdf::{PdfParagraph, pdf_paragraphs};

use super::element::AxElement;
use super::frontmost::Target;
use super::geometry::PageGeometry;
use super::grab::{Grabbed, address, scroll_area_around};
use super::{ocr, pdfkit};
use crate::platform::ax::address::file_path;
use crate::platform::ax::layout::{Layout, visible};
use crate::platform::ax::pdf::pdf_start;

/// The image in `window`, read by recognizing its text. None when the window shows no image file.
pub(super) fn image(target: &Target, window: &AxElement) -> Option<Grabbed> {
    let address = address(window, window)?;
    let path = file_path(&address)?;
    if !ocr::supports(&path) {
        return None;
    }
    let paragraphs = ocr::read(&path).ok()?;
    Some(grabbed(
        target,
        window,
        paragraphs,
        0,
        address,
        window.clone(),
        window.clone(),
    ))
}

/// The PDF that `document`, a viewer's container of pages in `window`, shows. None when it isn't a file on this
/// computer or Berang can't open it.
pub(super) fn pdf(target: &Target, window: &AxElement, document: &AxElement) -> Option<Grabbed> {
    let address = address(window, document)?;
    let path = file_path(&address)?;
    let lines = pdfkit::read_lines(&path)?;
    let paragraphs = pdf_paragraphs(&lines.pages, &lines.heights, true);
    let clip = scroll_area_around(document).unwrap_or_else(|| window.clone());
    let frames: Vec<Option<Rect>> = document
        .elements("AXChildren")
        .iter()
        .filter(|page| page.string("AXRole").as_deref() == Some("AXPage"))
        .map(|page| page.rect("AXFrame"))
        .collect();
    let start = visible(document.rect("AXFrame"), clip.rect("AXFrame")).map_or(0, |screen| {
        pdf_start(&paragraphs, &frames, &lines.heights, screen)
    });
    Some(grabbed(
        target,
        window,
        paragraphs,
        start,
        address,
        document.clone(),
        clip,
    ))
}

fn grabbed(
    target: &Target,
    window: &AxElement,
    paragraphs: Vec<PdfParagraph>,
    start: u32,
    address: String,
    viewport: AxElement,
    clip: AxElement,
) -> Grabbed {
    // No block shows an element, so the highlight has nothing to mark.
    let layout = Layout::new(paragraphs.iter().map(|_| Vec::new()).collect());
    Grabbed {
        app: target.name.clone(),
        window: window.string("AXTitle").unwrap_or_default(),
        blocks: paragraphs
            .into_iter()
            .map(|paragraph| paragraph.text)
            .collect(),
        start: Start {
            block: start,
            point: StartPoint::Screen,
        },
        address: Some(address),
        geometry: PageGeometry::new(target.pid, layout, viewport, clip),
        selection: None,
    }
}
