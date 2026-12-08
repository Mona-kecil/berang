//! Reads the text in an image or a captured screen area with Windows.Media.Ocr, as `OCR.swift` does with Vision: the
//! lines it finds are put in reading order, then joined into paragraphs by the PDF rules.
//!
//! Windows.Media.Ocr recognizes one language at a time, from the languages the user has installed. It has no
//! language detection.

#![cfg_attr(not(target_os = "windows"), allow(dead_code))]

use std::path::Path;

use berang_text::pdf::{PdfLine, PdfParagraph, pdf_paragraphs};

#[cfg(all(test, target_os = "windows"))]
use imp::{available, read};
#[cfg(target_os = "windows")]
pub use imp::{blocks, read_pixels};

/// Whether Berang opens this file as an image.
pub fn supports(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            matches!(
                extension.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "gif" | "tif" | "tiff" | "bmp" | "heic" | "heif" | "webp"
            )
        })
}

/// A line of recognized text, in pixels with the origin at the top left.
#[derive(Clone, Debug, PartialEq)]
struct Line {
    text: String,
    left: f64,
    top: f64,
    width: f64,
    height: f64,
}

impl Line {
    fn right(&self) -> f64 {
        self.left + self.width
    }

    fn bottom(&self) -> f64 {
        self.top + self.height
    }
}

/// The paragraphs of `lines`, which sit in an image `height` pixels tall.
fn paragraphs(lines: Vec<Line>, height: f64) -> Vec<PdfParagraph> {
    // PDF lines have their origin at the bottom left, as Vision's do.
    let lines: Vec<PdfLine> = reading_order(lines)
        .into_iter()
        .map(|line| PdfLine {
            y: height - line.bottom(),
            x: line.left,
            width: line.width,
            height: line.height,
            text: line.text,
        })
        .collect();
    pdf_paragraphs(&[lines], &[height], false)
}

/// A gap between columns at least this many line heights wide splits them.
const COLUMN_GAP: f64 = 1.0;
/// A gap between blocks at least this many line heights tall splits them.
const BLOCK_GAP: f64 = 0.5;

/// The order a person reads `lines` in: columns one after another, and inside each, top to bottom. It splits the
/// page at the gaps no line crosses, a block at a time, so a heading over two columns reads first.
fn reading_order(lines: Vec<Line>) -> Vec<Line> {
    let mut heights: Vec<f64> = lines.iter().map(|line| line.height).collect();
    heights.sort_by(|a, b| a.total_cmp(b));
    let unit = heights.get(heights.len() / 2).copied().unwrap_or(0.0);
    let mut out = Vec::with_capacity(lines.len());
    place(lines, unit, &mut out);
    out
}

fn place(lines: Vec<Line>, unit: f64, out: &mut Vec<Line>) {
    let mut parts = split(lines, across, unit * COLUMN_GAP);
    if parts.len() < 2 {
        parts = split(
            parts.into_iter().flatten().collect(),
            down,
            unit * BLOCK_GAP,
        );
    }
    if parts.len() > 1 {
        for part in parts {
            place(part, unit, out);
        }
        return;
    }
    // No gap is left: lines whose middles share a height are one row, read left to right.
    for mut row in split(parts.into_iter().flatten().collect(), middle, 0.0) {
        row.sort_by(|a, b| a.left.total_cmp(&b.left));
        out.extend(row);
    }
}

fn across(line: &Line) -> (f64, f64) {
    (line.left, line.right())
}

fn down(line: &Line) -> (f64, f64) {
    (line.top, line.bottom())
}

/// The middle half of a line's height, so lines whose boxes overlap by their descenders stay apart.
fn middle(line: &Line) -> (f64, f64) {
    (
        line.top + line.height * 0.25,
        line.bottom() - line.height * 0.25,
    )
}

/// `lines` cut wherever no line's `span` covers a stretch at least `gap` long, in order along the axis.
fn split(mut lines: Vec<Line>, span: fn(&Line) -> (f64, f64), gap: f64) -> Vec<Vec<Line>> {
    lines.sort_by(|a, b| span(a).0.total_cmp(&span(b).0));
    let mut parts: Vec<Vec<Line>> = Vec::new();
    let mut reach = f64::NEG_INFINITY;
    for line in lines {
        let (start, end) = span(&line);
        if parts.is_empty() || start - reach >= gap {
            parts.push(Vec::new());
            reach = end;
        } else {
            reach = reach.max(end);
        }
        parts.last_mut().expect("a part").push(line);
    }
    parts
}

/// The side of the longest edge an image may have, and the factor that brings `width` by `height` under it.
fn shrink_factor(width: u32, height: u32, max: u32) -> u32 {
    width.max(height).div_ceil(max.max(1))
}

/// `bgra`, `width` by `height`, with each `factor` by `factor` block of pixels averaged into one.
fn shrink(bgra: &[u8], width: u32, height: u32, factor: u32) -> (u32, u32, Vec<u8>) {
    let (out_width, out_height) = (width.div_ceil(factor), height.div_ceil(factor));
    let mut out = Vec::with_capacity(out_width as usize * out_height as usize * 4);
    for y in 0..out_height {
        for x in 0..out_width {
            let mut sum = [0u32; 4];
            let mut count = 0;
            for yy in (y * factor)..((y + 1) * factor).min(height) {
                for xx in (x * factor)..((x + 1) * factor).min(width) {
                    let at = (yy as usize * width as usize + xx as usize) * 4;
                    for (total, byte) in sum.iter_mut().zip(&bgra[at..at + 4]) {
                        *total += u32::from(*byte);
                    }
                    count += 1;
                }
            }
            out.extend(sum.map(|total| (total / count) as u8));
        }
    }
    (out_width, out_height, out)
}

#[cfg(target_os = "windows")]
mod imp {
    use std::path::Path;

    use anyhow::{Context as _, Result, anyhow};
    use berang_text::pdf::PdfParagraph;
    use windows::Graphics::Imaging::{
        BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, BitmapTransform, ColorManagementMode,
        ExifOrientationMode, SoftwareBitmap,
    };
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::DataWriter;
    use windows::Storage::{FileAccessMode, StorageFile};
    use windows::core::HSTRING;

    use super::{Line, paragraphs, shrink, shrink_factor};

    const NO_LANGUAGE: &str = "Windows has no text recognition language installed. Add one in Settings > Time & language > Language & region, then try again.";
    const CANT_OPEN: &str = "Berang couldn't open this image.";

    /// The engine for the user's languages, or for any language Windows can recognize when theirs can't.
    fn engine() -> Result<OcrEngine> {
        if let Ok(engine) = OcrEngine::TryCreateFromUserProfileLanguages() {
            return Ok(engine);
        }
        if let Ok(languages) = OcrEngine::AvailableRecognizerLanguages() {
            for language in languages {
                if let Ok(engine) = OcrEngine::TryCreateFromLanguage(&language) {
                    return Ok(engine);
                }
            }
        }
        Err(anyhow!(NO_LANGUAGE))
    }

    /// Whether Windows has a language to recognize text in.
    #[cfg(test)]
    pub fn available() -> bool {
        engine().is_ok()
    }

    /// The paragraphs of the image at `path`, in reading order.
    pub fn read(path: &Path) -> Result<Vec<PdfParagraph>> {
        let bitmap = decode(path).map_err(|error| {
            crate::log(&format!("couldn't decode {}: {error}", path.display()));
            anyhow!(CANT_OPEN)
        })?;
        recognize(&bitmap)
    }

    /// The text of each paragraph of the image at `path`.
    pub fn blocks(path: &Path) -> Result<Vec<String>> {
        Ok(read(path)?
            .into_iter()
            .map(|paragraph| paragraph.text)
            .collect())
    }

    /// The paragraphs of a picture of the screen: `bgra` is `width` by `height` pixels, top row first.
    pub fn read_pixels(width: u32, height: u32, bgra: &[u8]) -> Result<Vec<PdfParagraph>> {
        let engine = engine()?;
        let factor = shrink_factor(width, height, OcrEngine::MaxImageDimension()?);
        let bitmap = if factor > 1 {
            let (width, height, shrunk) = shrink(bgra, width, height, factor);
            from_pixels(width, height, &shrunk)
        } else {
            from_pixels(width, height, bgra)
        }
        .context("Berang couldn't prepare the area for text recognition.")?;
        recognize_with(&engine, &bitmap)
    }

    fn from_pixels(width: u32, height: u32, bgra: &[u8]) -> windows::core::Result<SoftwareBitmap> {
        let writer = DataWriter::new()?;
        writer.WriteBytes(bgra)?;
        SoftwareBitmap::CreateCopyFromBuffer(
            &writer.DetachBuffer()?,
            BitmapPixelFormat::Bgra8,
            width as i32,
            height as i32,
        )
    }

    /// The first frame of the image, as pixels Windows.Media.Ocr takes, no wider or taller than it allows.
    fn decode(path: &Path) -> windows::core::Result<SoftwareBitmap> {
        let path = std::path::absolute(path)?;
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))?.join()?;
        let stream = file.OpenAsync(FileAccessMode::Read)?.join()?;
        let decoder = BitmapDecoder::CreateAsync(&stream)?.join()?;
        let transform = BitmapTransform::new()?;
        let (width, height) = (decoder.PixelWidth()?, decoder.PixelHeight()?);
        let factor = shrink_factor(width, height, OcrEngine::MaxImageDimension()?);
        if factor > 1 {
            transform.SetScaledWidth(width.div_ceil(factor))?;
            transform.SetScaledHeight(height.div_ceil(factor))?;
        }
        decoder
            .GetSoftwareBitmapTransformedAsync(
                BitmapPixelFormat::Bgra8,
                BitmapAlphaMode::Premultiplied,
                &transform,
                ExifOrientationMode::RespectExifOrientation,
                ColorManagementMode::DoNotColorManage,
            )?
            .join()
    }

    fn recognize(bitmap: &SoftwareBitmap) -> Result<Vec<PdfParagraph>> {
        recognize_with(&engine()?, bitmap)
    }

    fn recognize_with(engine: &OcrEngine, bitmap: &SoftwareBitmap) -> Result<Vec<PdfParagraph>> {
        let started = std::time::Instant::now();
        let result = engine
            .RecognizeAsync(bitmap)
            .and_then(|operation| operation.join())
            .context("Berang couldn't recognize the text.")?;
        let mut lines = Vec::new();
        for line in result.Lines()? {
            // A line's box is the one around its words.
            let mut bounds: Option<(f32, f32, f32, f32)> = None;
            for word in line.Words()? {
                let rect = word.BoundingRect()?;
                let (left, top) = (rect.X, rect.Y);
                let (right, bottom) = (rect.X + rect.Width, rect.Y + rect.Height);
                bounds = Some(match bounds {
                    None => (left, top, right, bottom),
                    Some((l, t, r, b)) => (l.min(left), t.min(top), r.max(right), b.max(bottom)),
                });
            }
            if let Some((left, top, right, bottom)) = bounds {
                lines.push(Line {
                    text: line.Text()?.to_string(),
                    left: left.into(),
                    top: top.into(),
                    width: (right - left).into(),
                    height: (bottom - top).into(),
                });
            }
        }
        crate::log(&format!(
            "recognized {} lines in {:.0} ms",
            lines.len(),
            started.elapsed().as_secs_f64() * 1000.0
        ));
        Ok(paragraphs(lines, f64::from(bitmap.PixelHeight()?)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, left: f64, top: f64, width: f64) -> Line {
        Line {
            text: text.into(),
            left,
            top,
            width,
            height: 20.0,
        }
    }

    fn texts(lines: Vec<Line>) -> Vec<String> {
        reading_order(lines)
            .into_iter()
            .map(|line| line.text)
            .collect()
    }

    #[test]
    fn opens_only_images() {
        assert!(supports(Path::new("C:\\Scans\\Scan.PNG")));
        assert!(supports(Path::new("photo.heic")));
        assert!(!supports(Path::new("book.pdf")));
        assert!(!supports(Path::new("notes")));
    }

    #[test]
    fn a_single_column_reads_from_top_to_bottom() {
        let lines = vec![
            line("three", 10.0, 90.0, 300.0),
            line("one", 10.0, 10.0, 300.0),
            line("two", 10.0, 50.0, 300.0),
        ];
        assert_eq!(texts(lines), ["one", "two", "three"]);
    }

    #[test]
    fn a_column_is_read_before_the_next() {
        // The rows of both columns line up, so reading across them would mix the two.
        let lines = vec![
            line("right 1", 400.0, 10.0, 300.0),
            line("left 2", 10.0, 32.0, 300.0),
            line("right 2", 400.0, 32.0, 300.0),
            line("left 1", 10.0, 10.0, 300.0),
            line("left 3", 10.0, 54.0, 300.0),
            line("right 3", 400.0, 54.0, 300.0),
        ];
        assert_eq!(
            texts(lines),
            [
                "left 1", "left 2", "left 3", "right 1", "right 2", "right 3"
            ]
        );
    }

    #[test]
    fn a_heading_over_two_columns_comes_first() {
        let lines = vec![
            line("right 1", 400.0, 100.0, 300.0),
            line("left 1", 10.0, 100.0, 300.0),
            line("Title", 10.0, 10.0, 690.0),
            line("left 2", 10.0, 122.0, 300.0),
            line("right 2", 400.0, 122.0, 300.0),
        ];
        assert_eq!(
            texts(lines),
            ["Title", "left 1", "left 2", "right 1", "right 2"]
        );
    }

    #[test]
    fn pieces_of_one_row_read_left_to_right() {
        // The right piece sits a pixel higher and closer than a column gap, which must not put it first.
        let lines = vec![
            line("Total", 100.0, 49.0, 80.0),
            line("Name", 10.0, 50.0, 80.0),
            line("Heading", 10.0, 10.0, 690.0),
        ];
        assert_eq!(texts(lines), ["Heading", "Name", "Total"]);
    }

    #[test]
    fn lines_whose_boxes_overlap_stay_in_order() {
        // Each box reaches 2 pixels into the next, as descenders do, and the second line is indented.
        let mut lines = vec![
            line("b", 30.0, 32.0, 300.0),
            line("a", 10.0, 10.0, 300.0),
            line("c", 10.0, 54.0, 300.0),
        ];
        for line in &mut lines {
            line.height = 24.0;
        }
        assert_eq!(texts(lines), ["a", "b", "c"]);
    }

    #[test]
    fn no_lines_read_as_nothing() {
        assert!(reading_order(Vec::new()).is_empty());
        assert!(paragraphs(Vec::new(), 100.0).is_empty());
    }

    #[test]
    fn lines_of_a_paragraph_join_and_a_gap_starts_the_next() {
        let lines = vec![
            line("Otters live in rivers and", 10.0, 10.0, 300.0),
            line("by the sea. They eat fish.", 10.0, 32.0, 300.0),
            line("A new paragraph begins here", 10.0, 90.0, 300.0),
            line("and carries on.", 10.0, 112.0, 300.0),
        ];
        let paragraphs = paragraphs(lines, 200.0);
        assert_eq!(
            paragraphs
                .iter()
                .map(|p| p.text.as_str())
                .collect::<Vec<_>>(),
            [
                "Otters live in rivers and by the sea. They eat fish.",
                "A new paragraph begins here and carries on."
            ]
        );
    }

    #[test]
    fn an_oversize_picture_shrinks_under_the_limit() {
        assert_eq!(shrink_factor(1920, 1080, 10_000), 1);
        assert_eq!(shrink_factor(11_520, 2160, 10_000), 2);
        assert_eq!(shrink_factor(10_000, 10_000, 10_000), 1);
    }

    #[test]
    fn shrinking_averages_each_block() {
        // 3 by 1 pixels, halved: the first block is the mean of two pixels, the second is the one left over.
        let bgra = [10, 20, 30, 255, 30, 40, 50, 255, 100, 100, 100, 255];
        let (width, height, out) = shrink(&bgra, 3, 1, 2);
        assert_eq!((width, height), (2, 1));
        assert_eq!(out, [20, 30, 40, 255, 100, 100, 100, 255]);
    }
}

/// Windows.Media.Ocr needs a recognizer language. A runner without one skips these tests and says so, in the log and
/// in the job summary; a machine with one runs them against the images `OCRTests.swift` reads.
#[cfg(all(test, target_os = "windows"))]
mod windows_tests {
    use std::io::Write as _;

    use berang_text::page::BlockKind;
    use windows::Graphics::Imaging::{
        BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, BitmapTransform, ColorManagementMode,
        ExifOrientationMode,
    };
    use windows::Storage::{FileAccessMode, StorageFile};
    use windows::core::HSTRING;

    use super::*;

    fn skipped(test: &str) -> bool {
        if available() {
            return false;
        }
        let note = format!(
            "SKIPPED {test}: Windows has no OCR language on this machine, so Windows.Media.Ocr did not run."
        );
        eprintln!("{note}");
        if let Some(summary) = std::env::var_os("GITHUB_STEP_SUMMARY")
            && let Ok(mut file) = std::fs::OpenOptions::new().append(true).open(summary)
        {
            let _ = writeln!(file, "{note}");
        }
        true
    }

    fn fixture(name: &str) -> Vec<PdfParagraph> {
        let folder =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../mac/Tests/TextGrabTests/Pages/fixtures");
        read(&folder.join(name)).unwrap()
    }

    /// OCRTests.swift, readsTheTextOfAnImage: otters.png is the first page of otters.pdf as an image.
    #[test]
    fn reads_the_text_of_an_image() {
        if skipped("reads_the_text_of_an_image") {
            return;
        }
        let blocks = fixture("otters.png");
        assert!(
            blocks
                .iter()
                .any(|block| block.kind == BlockKind::Heading && block.text == "Life in the Water"),
            "{blocks:#?}"
        );
        let paragraphs: Vec<_> = blocks
            .iter()
            .filter(|block| block.kind == BlockKind::Text)
            .collect();
        assert_eq!(paragraphs.len(), 2, "{blocks:#?}");
        assert!(
            paragraphs[0]
                .text
                .starts_with("Otters are distinguished by their long, slim bodies"),
            "{blocks:#?}"
        );
        // Vision reads "a high metabolic rate" here. Windows.Media.Ocr reads "a high metab- Olic rate" across the
        // line break, so this checks the paragraph's start and the words either side of that break.
        assert!(
            paragraphs[1]
                .text
                .starts_with("Some species are adapted to cold waters")
                && paragraphs[1].text.contains("need a high metab")
                && paragraphs[1].text.contains("rate to stay warm"),
            "{blocks:#?}"
        );
    }

    /// OCRTests.swift, readsShortTextDrawnOnACanvas.
    #[test]
    fn reads_short_text_drawn_on_a_canvas() {
        if skipped("reads_short_text_drawn_on_a_canvas") {
            return;
        }
        let blocks = fixture("canvas.png");
        assert_eq!(
            blocks.iter().map(|block| block.kind).collect::<Vec<_>>(),
            [BlockKind::Heading, BlockKind::Text, BlockKind::Text],
            "{blocks:#?}"
        );
        assert_eq!(
            blocks.last().unwrap().text,
            "Budget: about forty percent of last quarter goes to testing devices, and the rest to the voice work."
        );
    }

    /// The pixels of a screen area, as `capture::pick` returns them, read like a file: otters.png's own pixels
    /// stand in for a picture of the screen.
    #[test]
    fn reads_the_text_of_a_screen_capture() {
        if skipped("reads_the_text_of_a_screen_capture") {
            return;
        }
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../mac/Tests/TextGrabTests/Pages/fixtures/otters.png");
        let (width, height, bgra) = pixels(&path).unwrap();
        let blocks = read_pixels(width, height, &bgra).unwrap();
        assert!(
            blocks
                .iter()
                .any(|block| block.kind == BlockKind::Heading && block.text == "Life in the Water"),
            "{blocks:#?}"
        );
    }

    fn pixels(path: &Path) -> windows::core::Result<(u32, u32, Vec<u8>)> {
        let path = std::path::absolute(path)?;
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))?.join()?;
        let stream = file.OpenAsync(FileAccessMode::Read)?.join()?;
        let decoder = BitmapDecoder::CreateAsync(&stream)?.join()?;
        let data = decoder
            .GetPixelDataTransformedAsync(
                BitmapPixelFormat::Bgra8,
                BitmapAlphaMode::Premultiplied,
                &BitmapTransform::new()?,
                ExifOrientationMode::IgnoreExifOrientation,
                ColorManagementMode::DoNotColorManage,
            )?
            .join()?
            .DetachPixelData()?;
        Ok((decoder.PixelWidth()?, decoder.PixelHeight()?, data.to_vec()))
    }

    #[test]
    fn a_file_that_is_not_an_image_fails_plainly() {
        let error = read(Path::new("C:\\nonexistent\\none.png")).unwrap_err();
        assert_eq!(error.to_string(), "Berang couldn't open this image.");
    }
}
