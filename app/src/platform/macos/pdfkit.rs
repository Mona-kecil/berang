//! A PDF's lines from the file, as `pdfLines` in `PDFText.swift` reads them: PDFKit knows each page's text and where
//! it sits, and `berang_text::pdf` joins the lines into paragraphs. Preview's accessibility tree leaves out the text
//! around links, so a PDF that Preview or Safari shows from a file is read from the file.

use std::path::Path;

use berang_text::pdf::PdfLine;
use objc2::AnyThread as _;
use objc2::rc::Retained;
use objc2_foundation::{NSString, NSURL};
use objc2_pdf_kit::{PDFDisplayBox, PDFDocument};

/// Each page's lines, in the order the PDF stores its text, and the pages' heights in points.
pub struct Lines {
    pub pages: Vec<Vec<PdfLine>>,
    pub heights: Vec<f64>,
}

/// The most threads that read pages. Each has its own copy of the document, which PDFKit doesn't share.
const WORKERS: usize = 4;

/// The lines of the PDF at `path`, or none when it is not a PDF or has no pages.
pub fn read_lines(path: &Path) -> Option<Lines> {
    // SAFETY: A document answers for its page count.
    let count = unsafe { open(path)?.pageCount() };
    if count == 0 {
        return None;
    }
    let workers = WORKERS.min(count);
    let mut pages = vec![Vec::new(); count];
    let mut heights = vec![0.0; count];
    std::thread::scope(|scope| {
        let readers: Vec<_> = (0..workers)
            .map(|worker| {
                scope.spawn(move || {
                    let document = open(path)?;
                    Some(
                        (worker..count)
                            .step_by(workers)
                            .filter_map(|index| Some((index, page(&document, index)?)))
                            .collect::<Vec<_>>(),
                    )
                })
            })
            .collect();
        for reader in readers {
            for (index, (lines, height)) in reader.join().ok().flatten().unwrap_or_default() {
                pages[index] = lines;
                heights[index] = height;
            }
        }
    });
    Some(Lines { pages, heights })
}

fn open(path: &Path) -> Option<Retained<PDFDocument>> {
    let path = NSString::from_str(path.to_str()?);
    let url = NSURL::fileURLWithPath(&path);
    // SAFETY: `url` is a live file URL; PDFKit answers none for a file it can't open.
    unsafe { PDFDocument::initWithURL(PDFDocument::alloc(), &url) }
}

/// A page's lines, with positions in points from the media box's bottom left, and the page's height.
fn page(document: &PDFDocument, index: usize) -> Option<(Vec<PdfLine>, f64)> {
    // SAFETY: PDFKit answers none for a page that isn't there. The selection and its lines belong to this document,
    // which only this thread uses.
    unsafe {
        let page = document.pageAtIndex(index)?;
        let media = page.boundsForBox(PDFDisplayBox::MediaBox);
        let lines = page
            .selectionForRect(media)
            .map(|selection| selection.selectionsByLine())
            .into_iter()
            .flatten()
            .filter_map(|line| {
                let text = line.string()?.to_string();
                if text.is_empty() {
                    return None;
                }
                let bounds = line.boundsForPage(&page);
                Some(PdfLine {
                    text,
                    x: bounds.origin.x - media.origin.x,
                    y: bounds.origin.y - media.origin.y,
                    width: bounds.size.width,
                    height: bounds.size.height,
                })
            })
            .collect();
        Some((lines, media.size.height))
    }
}

#[cfg(test)]
mod tests {
    use berang_text::page;
    use berang_text::pdf::pdf_paragraphs;

    use super::*;

    fn pages() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../mac/Tests/TextGrabTests/Pages")
    }

    /// `pdf-otters` in pages.tsv is a PDFKit read of `otters.pdf`, saved with the Swift app. Reading the file through
    /// this module must give the saved page's text.
    #[test]
    fn reads_the_saved_pdf_from_its_file() {
        let lines = read_lines(&pages().join("fixtures/otters.pdf")).expect("a PDF");
        let blocks: Vec<_> = pdf_paragraphs(&lines.pages, &lines.heights, true)
            .iter()
            .map(|paragraph| paragraph.block())
            .collect();
        let want = std::fs::read_to_string(pages().join("pdf-otters.md")).unwrap();
        assert_eq!(page::markdown(&blocks), want);
    }

    #[test]
    fn pages_have_heights_and_lines_in_points() {
        let lines = read_lines(&pages().join("fixtures/otters.pdf")).expect("a PDF");
        assert_eq!(lines.pages.len(), lines.heights.len());
        assert!(lines.heights.iter().all(|height| *height > 100.0));
        let first = &lines.pages[0][0];
        assert!(first.width > 0.0 && first.height > 0.0);
        assert!(first.y < lines.heights[0]);
    }

    #[test]
    fn a_file_that_is_not_a_pdf_has_no_lines() {
        assert!(read_lines(&pages().join("fixtures/plain.txt")).is_none());
        assert!(read_lines(Path::new("/nonexistent/none.pdf")).is_none());
    }
}
