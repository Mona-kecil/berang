//! Files for Swift: EPUBs, the paragraphs of a PDF's lines, text files, and where each page was last read.

use std::path::Path;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use berang_text::epub;
use berang_text::files;
use berang_text::page::PageBlock;
use berang_text::pdf::{self, PdfLine, PdfParagraph};
use berang_text::positions::{Positions, SavedPosition};

use crate::page::PageError;

#[uniffi::remote(Record)]
pub struct PdfLine {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[uniffi::remote(Record)]
pub struct PdfParagraph {
    pub kind: berang_text::page::BlockKind,
    pub text: String,
    pub page: u32,
    pub top: f64,
}

/// The blocks of a book, and the block its main text starts at.
#[derive(uniffi::Record)]
pub struct Book {
    pub blocks: Vec<PageBlock>,
    pub start: u32,
}

/// The book at `path`, a zip or an unzipped folder. None when it is not an EPUB.
#[uniffi::export]
pub fn read_epub(path: String) -> Option<Book> {
    epub::read_epub(Path::new(&path)).map(|b| Book {
        blocks: b.blocks,
        start: b.start as u32,
    })
}

/// The paragraphs of a PDF from each page's lines and each page's height. See `pdf::pdf_paragraphs`.
#[uniffi::export]
pub fn pdf_paragraphs(
    pages: Vec<Vec<PdfLine>>,
    heights: Vec<f64>,
    sized_lines: bool,
) -> Vec<PdfParagraph> {
    pdf::pdf_paragraphs(&pages, &heights, sized_lines)
}

/// Reads a saved PDF the way a PDF file is read.
#[uniffi::export]
pub fn read_saved_pdf(json: String) -> Result<Vec<PageBlock>, PageError> {
    pdf::read_saved_pdf(&json).map_err(|e| PageError::NotSaved {
        message: e.to_string(),
    })
}

/// The blocks of a plain-text file: one per blank-line-separated paragraph.
#[uniffi::export]
pub fn plain_text_blocks(text: String) -> Vec<PageBlock> {
    files::plain_text_blocks(&text)
}

/// The blocks of typed or pasted text: one per line.
#[uniffi::export]
pub fn typed_text_blocks(text: String) -> Vec<PageBlock> {
    files::typed_text_blocks(&text)
}

/// Reading positions by page address. The app keeps `stored` where it keeps its settings.
#[derive(uniffi::Object)]
pub struct ReadingPositions {
    inner: Mutex<Positions>,
}

#[uniffi::export]
impl ReadingPositions {
    #[uniffi::constructor]
    pub fn new(stored: Option<Vec<u8>>, limit: u32) -> Self {
        Self {
            inner: Mutex::new(Positions::from_json(stored.as_deref(), limit as usize)),
        }
    }

    /// The block of `page` that was read last, found again in `blocks`, if the page has a saved position.
    pub fn resume(&self, page: String, blocks: Vec<String>) -> Option<u32> {
        let inner = self.inner.lock().expect("positions");
        inner.resume(&page, &blocks).map(|i| i as u32)
    }

    pub fn remember(&self, page: String, index: u32, text: String) {
        let date = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0.0, |d| d.as_secs_f64())
            - REFERENCE_DATE;
        let mut inner = self.inner.lock().expect("positions");
        inner.remember(&page, SavedPosition::new(index, &text, date));
    }

    pub fn forget(&self, page: String) {
        self.inner.lock().expect("positions").forget(&page);
    }

    /// What to keep so `new` can read the positions back.
    pub fn stored(&self) -> Vec<u8> {
        self.inner.lock().expect("positions").to_json()
    }
}

/// 1 January 2001, which the stored dates count from, in seconds after the Unix epoch.
const REFERENCE_DATE: f64 = 978_307_200.0;
