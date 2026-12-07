use std::path::Path;

use anyhow::{Context as _, Result, ensure};
use berang_session::Page;
use berang_text::{
    epub, files,
    pdf::{self, PdfLine},
};
use pdf_extract::{Document, MediaBox, OutputDev, OutputError, Transform};

/// The file's name without its extension, as the Mac app shows it ("River" for "River.txt").
pub fn title(path: &Path) -> String {
    path.file_stem()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

/// Parses a file for the session's silent staging transition (model/Player.tla, StageOnDrop).
pub fn parse(path: &Path) -> Result<Page> {
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let (blocks, start) = match extension.as_str() {
        "epub" => {
            let book = epub::read_epub(path).context("Berang couldn't open this EPUB.")?;
            (
                book.blocks.into_iter().map(|block| block.text).collect(),
                book.start,
            )
        }
        "pdf" => (pdf_blocks(path)?, 0),
        _ => {
            let text = std::fs::read_to_string(path).context(if cfg!(target_os = "macos") {
                "Choose a PDF, EPUB, image, or plain-text file."
            } else {
                "Choose a PDF, EPUB, or plain-text file."
            })?;
            (
                files::plain_text_blocks(&text.replace("\r\n", "\n"))
                    .into_iter()
                    .map(|block| block.text)
                    .collect(),
                0,
            )
        }
    };
    let blocks: Vec<String> = blocks;
    file_page(path, blocks, u32::try_from(start).unwrap_or_default())
}

pub(crate) fn file_page(path: &Path, blocks: Vec<String>, start: u32) -> Result<Page> {
    ensure!(!blocks.is_empty(), "This file has no readable text.");
    Ok(Page {
        title: title(path),
        subtitle: None,
        key: Some(
            path.canonicalize()
                .unwrap_or_else(|_| path.to_owned())
                .to_string_lossy()
                .into_owned(),
        ),
        blocks,
        start,
        resume: true,
        selection: None,
    })
}

fn pdf_blocks(path: &Path) -> Result<Vec<String>> {
    // PDFKit reads the lines as the Swift app does, and copes with more files than pdf-extract.
    #[cfg(target_os = "macos")]
    if let Some(lines) = crate::platform::macos::pdfkit::read_lines(path) {
        return Ok(pdf::pdf_paragraphs(&lines.pages, &lines.heights, true)
            .into_iter()
            .map(|paragraph| paragraph.text)
            .collect());
    }
    // pdf-extract assumes some PDF objects exist. Contain its panics on malformed files.
    let decoded = std::panic::catch_unwind(|| -> Result<PdfPages> {
        let mut doc = Document::load(path)?;
        if doc.is_encrypted() {
            doc.decrypt("")?;
        }
        let mut output = PdfPages::default();
        pdf_extract::output_doc(&doc, &mut output)?;
        Ok(output)
    })
    .map_err(|_| anyhow::anyhow!("Malformed PDF"));
    let pages = decoded
        .and_then(|result| result)
        .context("Berang couldn't open this PDF.")?;
    Ok(pdf::pdf_paragraphs(&pages.lines, &pages.heights, true)
        .into_iter()
        .map(|paragraph| paragraph.text)
        .collect())
}

#[derive(Default)]
struct PdfPages {
    lines: Vec<Vec<PdfLine>>,
    heights: Vec<f64>,
    line: Option<PdfLine>,
    advance: f64,
    origin: (f64, f64),
}

impl PdfPages {
    fn finish_line(&mut self) {
        if let Some(mut line) = self.line.take() {
            line.text = line.text.trim().to_owned();
            if !line.text.is_empty() {
                self.lines.last_mut().unwrap().push(line);
            }
        }
    }
}

impl OutputDev for PdfPages {
    fn begin_page(
        &mut self,
        _: u32,
        bounds: &MediaBox,
        _: Option<(f64, f64, f64, f64)>,
    ) -> Result<(), OutputError> {
        self.origin = (bounds.llx, bounds.lly);
        self.heights.push(bounds.ury - bounds.lly);
        self.lines.push(Vec::new());
        Ok(())
    }

    fn end_page(&mut self) -> Result<(), OutputError> {
        self.finish_line();
        Ok(())
    }

    fn output_character(
        &mut self,
        t: &Transform,
        width: f64,
        _: f64,
        size: f64,
        glyph: &str,
    ) -> Result<(), OutputError> {
        let x = t.m31 - self.origin.0;
        let y = t.m32 - self.origin.1;
        let height = size.abs() * t.m21.hypot(t.m22);
        let right = x + width * size.abs() * t.m11.hypot(t.m12);
        if height == 0.0 || ![x, y, height, right].iter().all(|n| n.is_finite()) {
            return Ok(());
        }
        let gap = x - self.advance;
        if self.line.as_ref().is_some_and(|line| {
            (y - line.y).abs() > line.height * 0.25 || gap.abs() > line.height * 0.75
        }) {
            self.finish_line();
        }
        let line = self.line.get_or_insert_with(|| PdfLine {
            text: String::new(),
            x,
            y,
            width: 0.0,
            height,
        });
        if gap > height * 0.15
            && !line.text.is_empty()
            && !line.text.ends_with(char::is_whitespace)
            && !glyph.starts_with(char::is_whitespace)
        {
            line.text.push(' ');
        }
        line.text.push_str(glyph);
        line.width = line.width.max(right - line.x);
        line.height = line.height.max(height);
        self.advance = right;
        Ok(())
    }

    fn begin_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_word(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn end_line(&mut self) -> Result<(), OutputError> {
        self.finish_line();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_drops_the_extension_only() {
        assert_eq!(title(Path::new("/books/River.txt")), "River");
        assert_eq!(title(Path::new("/books/River.final.pdf")), "River.final");
        assert_eq!(title(Path::new("/books/River")), "River");
        assert_eq!(title(Path::new("/books/.notes")), ".notes");
    }

    /// Dropping a book on the window opens it after its cover and contents, the way the core reads it.
    #[test]
    fn an_epub_starts_where_its_text_starts() {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../mac/Tests/TextGrabTests/Pages/fixtures/otters.epub");
        let page = parse(&fixture).unwrap();
        assert_eq!(page.title, "otters");
        assert_eq!(page.start, 2);
        assert!(page.resume);
        assert!(page.blocks[2..].iter().any(|text| text.contains("otters")));
    }

    #[test]
    fn a_pdf_with_a_text_layer_uses_the_shared_paragraph_reader() {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../mac/Tests/TextGrabTests/Pages/fixtures/otters.pdf");
        let page = parse(&fixture).unwrap();
        assert!(
            page.blocks
                .iter()
                .any(|text| text.contains("powerful webbed feet for swimming"))
        );
        assert!(page.resume);
    }
}
