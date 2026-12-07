//! Reads the text in an image with Vision, as `OCR.swift` does: the lines Vision finds are joined into paragraphs
//! by the PDF rules, with line boxes that fit the letters instead of the type size.

use std::path::Path;

use anyhow::{Context as _, Result};
use berang_text::pdf::{PdfLine, PdfParagraph, pdf_paragraphs};
use objc2::AnyThread as _;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_core_foundation::{CFRetained, CFURL};
use objc2_core_graphics::CGImage;
use objc2_foundation::{NSArray, NSDictionary};
use objc2_image_io::CGImageSource;
use objc2_vision::{
    VNImageRequestHandler, VNRecognizeTextRequest, VNRequest, VNRequestTextRecognitionLevel,
};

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

/// The paragraphs of the image at `path`, in reading order.
pub fn read(path: &Path) -> Result<Vec<PdfParagraph>> {
    let url = CFURL::from_file_path(path).context("Berang couldn't open this image.")?;
    let source = unsafe { CGImageSource::with_url(&url, None) }
        .context("Berang couldn't open this image.")?;
    let image =
        unsafe { source.image_at_index(0, None) }.context("Berang couldn't open this image.")?;
    Ok(paragraphs(&image))
}

/// The paragraphs of `image`, in reading order.
pub fn paragraphs(image: &CFRetained<CGImage>) -> Vec<PdfParagraph> {
    let height = CGImage::height(Some(image)) as f64;
    pdf_paragraphs(&[lines(image)], &[height], false)
}

/// The lines of text Vision recognizes in `image`, in pixels with the origin at the bottom left, as PDF lines are.
fn lines(image: &CGImage) -> Vec<PdfLine> {
    let request = VNRecognizeTextRequest::new();
    request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
    request.setAutomaticallyDetectsLanguage(true);
    let options = NSDictionary::<_, AnyObject>::new();
    let handler = unsafe {
        VNImageRequestHandler::initWithCGImage_options(
            VNImageRequestHandler::alloc(),
            image,
            &options,
        )
    };
    let requests = NSArray::from_retained_slice(&[Retained::into_super(Retained::into_super(
        request.clone(),
    ))]);
    let requests: &NSArray<VNRequest> = &requests;
    if let Err(error) = handler.performRequests_error(requests) {
        crate::log(&format!("text recognition failed: {error}"));
        return Vec::new();
    }
    let (width, height) = (
        CGImage::width(Some(image)) as f64,
        CGImage::height(Some(image)) as f64,
    );
    let Some(results) = request.results() else {
        return Vec::new();
    };
    results
        .iter()
        .filter_map(|line| {
            let text = line.topCandidates(1).firstObject()?.string().to_string();
            let bounds = unsafe { line.boundingBox() };
            Some(PdfLine {
                text,
                x: bounds.origin.x * width,
                y: bounds.origin.y * height,
                width: bounds.size.width * width,
                height: bounds.size.height * height,
            })
        })
        .collect()
}

/// The text of each paragraph of the image at `path`.
pub fn blocks(path: &Path) -> Result<Vec<String>> {
    Ok(read(path)?
        .into_iter()
        .map(|paragraph| paragraph.text)
        .collect())
}

#[cfg(test)]
mod tests {
    use berang_text::page::BlockKind;

    use super::*;

    fn fixture(name: &str) -> Vec<PdfParagraph> {
        let folder =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../mac/Tests/TextGrabTests/Pages/fixtures");
        read(&folder.join(name)).unwrap()
    }

    /// OCRTests.swift, readsTheTextOfAnImage: otters.png is the first page of otters.pdf as an image.
    #[test]
    fn reads_the_text_of_an_image() {
        let blocks = fixture("otters.png");
        assert!(
            blocks
                .iter()
                .any(|block| block.kind == BlockKind::Heading && block.text == "Life in the Water")
        );
        let paragraphs: Vec<_> = blocks
            .iter()
            .filter(|block| block.kind == BlockKind::Text)
            .collect();
        assert_eq!(paragraphs.len(), 2);
        assert!(
            paragraphs[0]
                .text
                .starts_with("Otters are distinguished by their long, slim bodies")
        );
        assert!(paragraphs[1].text.contains("a high metabolic rate"));
    }

    /// OCRTests.swift, readsShortTextDrawnOnACanvas: its paragraphs are a third of its lines, and its last line has
    /// no descenders, so Vision's box for it is a third shorter.
    #[test]
    fn reads_short_text_drawn_on_a_canvas() {
        let blocks = fixture("canvas.png");
        assert_eq!(
            blocks.iter().map(|block| block.kind).collect::<Vec<_>>(),
            [BlockKind::Heading, BlockKind::Text, BlockKind::Text]
        );
        assert_eq!(
            blocks.last().unwrap().text,
            "Budget: about forty percent of last quarter goes to testing devices, and the rest to the voice work."
        );
    }

    #[test]
    fn opens_only_images() {
        assert!(supports(Path::new("/tmp/Scan.PNG")));
        assert!(supports(Path::new("photo.heic")));
        assert!(!supports(Path::new("book.pdf")));
        assert!(!supports(Path::new("notes")));
    }

    #[test]
    fn a_file_that_is_not_an_image_fails_plainly() {
        let error = read(Path::new("/nonexistent/none.png")).unwrap_err();
        assert_eq!(error.to_string(), "Berang couldn't open this image.");
    }
}
