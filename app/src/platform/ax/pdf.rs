//! Where to start reading a PDF that a viewer shows from its file. The file gives paragraphs with their place on
//! a page; the viewer says where it draws each page. Mirrors `pdfStart` in `PDFText.swift`.

use berang_text::page::start::Rect;
use berang_text::pdf::PdfParagraph;

/// A paragraph counts as on screen when its top is within this many points of the screen's top edge.
const SLACK: f64 = 2.0;

/// The first index in `0..count` for which `is_above` is false. `is_above` holds for a prefix of the indices.
fn first_not_above(count: usize, is_above: impl Fn(usize) -> bool) -> usize {
    let (mut low, mut high) = (0, count);
    while low < high {
        let mid = (low + high) / 2;
        if is_above(mid) {
            low = mid + 1;
        } else {
            high = mid;
        }
    }
    low
}

/// The first paragraph at or below the top of `screen`. `frames` is where the viewer draws each page, and `heights`
/// is each page's height in points.
pub fn pdf_start(
    paragraphs: &[PdfParagraph],
    frames: &[Option<Rect>],
    heights: &[f64],
    screen: Rect,
) -> u32 {
    let page = first_not_above(frames.len(), |page| {
        frames[page].map_or(0.0, |frame| frame.y + frame.height) <= screen.y
    });
    let Some(frame) = frames.get(page).copied().flatten() else {
        return 0;
    };
    let height = heights.get(page).copied().unwrap_or(0.0);
    if height <= 0.0 {
        return 0;
    }
    // How far down the page the screen's top edge is, in the page's points.
    let offset = (screen.y - frame.y) * height / frame.height;
    paragraphs
        .iter()
        .position(|paragraph| {
            paragraph.page as usize > page
                || paragraph.page as usize == page && paragraph.top >= offset - SLACK
        })
        .map_or(0, |index| index as u32)
}

#[cfg(test)]
mod tests {
    use berang_text::page::BlockKind;

    use super::*;

    fn paragraph(page: u32, top: f64) -> PdfParagraph {
        PdfParagraph {
            kind: BlockKind::Text,
            text: String::new(),
            page,
            top,
        }
    }

    fn frame(y: f64) -> Option<Rect> {
        Some(Rect {
            x: 0.0,
            y,
            width: 300.0,
            height: 400.0,
        })
    }

    fn screen(y: f64) -> Rect {
        Rect {
            x: 0.0,
            y,
            width: 300.0,
            height: 200.0,
        }
    }

    /// Three pages of 800 points drawn at half size, one under the next, and two paragraphs on each.
    fn book() -> (Vec<PdfParagraph>, Vec<Option<Rect>>, Vec<f64>) {
        let paragraphs = (0..3)
            .flat_map(|page| [paragraph(page, 100.0), paragraph(page, 500.0)])
            .collect();
        (
            paragraphs,
            vec![frame(0.0), frame(400.0), frame(800.0)],
            vec![800.0; 3],
        )
    }

    #[test]
    fn a_screen_at_the_top_starts_with_the_first_paragraph() {
        let (paragraphs, frames, heights) = book();
        assert_eq!(pdf_start(&paragraphs, &frames, &heights, screen(0.0)), 0);
    }

    #[test]
    fn a_screen_halfway_down_a_page_starts_below_its_top_edge() {
        let (paragraphs, frames, heights) = book();
        // 100 points down the half-size page is 200 points of the PDF: past the first paragraph's top at 100.
        assert_eq!(pdf_start(&paragraphs, &frames, &heights, screen(500.0)), 3);
        // A paragraph whose top is within two points of the edge is on screen.
        assert_eq!(pdf_start(&paragraphs, &frames, &heights, screen(450.9)), 2);
    }

    #[test]
    fn a_screen_below_every_page_or_with_unknown_pages_starts_at_the_top() {
        let (paragraphs, frames, heights) = book();
        assert_eq!(pdf_start(&paragraphs, &frames, &heights, screen(5000.0)), 0);
        assert_eq!(pdf_start(&paragraphs, &[], &heights, screen(500.0)), 0);
        assert_eq!(pdf_start(&paragraphs, &frames, &[], screen(500.0)), 0);
    }

    /// Preview's window, measured for a 3-page PDF with a running header (`otter.pdf` in the M2 check): the scroll area
    /// starts 13.4 points below the document's own top edge, the first page 9.9 points below that, and a page of 792
    /// points is drawn 1639.5 points tall. Opened at the top, reading starts with the first paragraph, not the second.
    #[test]
    fn preview_opened_at_the_top_starts_with_the_first_paragraph() {
        let paragraphs: Vec<_> = (0..3)
            .flat_map(|page| (0..4).map(move |row| paragraph(page, 105.0 + 110.0 * f64::from(row))))
            .collect();
        let page = |top: f64| {
            Some(Rect {
                x: 20.56,
                y: top,
                width: 1266.88,
                height: 1639.49,
            })
        };
        let frames = [page(95.86), page(1755.02), page(3414.18)];
        let heights = [792.0; 3];
        let screen = Rect {
            x: 4.0,
            y: 86.0,
            width: 1300.0,
            height: 924.0,
        };
        assert_eq!(pdf_start(&paragraphs, &frames, &heights, screen), 0);
        // Scrolled by the 105 points of header and margin above the first paragraph: still the first.
        let scrolled = |points: f64| Rect {
            y: 86.0 + points * 1639.49 / 792.0 + 9.86,
            ..screen
        };
        assert_eq!(
            pdf_start(&paragraphs, &frames, &heights, scrolled(105.0)),
            0
        );
        // Scrolled past its top edge by more than the two points of slack, it is the second.
        assert_eq!(
            pdf_start(&paragraphs, &frames, &heights, scrolled(110.0)),
            1
        );
    }
}
