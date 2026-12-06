//! A PDF's lines and page heights, saved so tests can read it the way the app reads the file.

use std::fmt;

use serde::Deserialize;

use super::{PdfLine, pdf_paragraphs};
use crate::page::PageBlock;

#[derive(Debug)]
pub struct SavedPdfError(serde_json::Error);

impl fmt::Display for SavedPdfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "not a saved PDF: {}", self.0)
    }
}

impl std::error::Error for SavedPdfError {}

#[derive(Deserialize)]
struct Saved {
    heights: Vec<f64>,
    pages: Vec<Vec<SavedLine>>,
}

/// `b` is the box as x, y, width, height.
#[derive(Deserialize)]
struct SavedLine {
    t: String,
    b: [f64; 4],
}

/// The blocks of a saved PDF, read as the app reads the PDF's file.
pub fn read_saved_pdf(json: &str) -> Result<Vec<PageBlock>, SavedPdfError> {
    let saved: Saved = serde_json::from_str(json).map_err(SavedPdfError)?;
    let pages: Vec<Vec<PdfLine>> = saved
        .pages
        .into_iter()
        .map(|page| {
            page.into_iter()
                .map(|l| PdfLine {
                    text: l.t,
                    x: l.b[0],
                    y: l.b[1],
                    width: l.b[2],
                    height: l.b[3],
                })
                .collect()
        })
        .collect();
    Ok(pdf_paragraphs(&pages, &saved.heights, true)
        .iter()
        .map(|p| p.block())
        .collect())
}
