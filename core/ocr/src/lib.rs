//! Recognizes text in an image and joins its lines with the paragraph rules used by Vision.

use std::path::Path;

use anyhow::{Context as _, Result};
use berang_text::pdf::{PdfLine, PdfParagraph, pdf_paragraphs};
use image::{ImageFormat, ImageReader};
use ocrs::{ImageSource, OcrEngine, OcrEngineParams, TextItem};
use rten::Model;

pub struct Recognizer(OcrEngine);

impl Recognizer {
    pub fn load(models: &Path) -> Result<Self> {
        let detection = Model::load_file(models.join("text-detection.onnx"))?;
        let recognition = Model::load_file(models.join("text-recognition.onnx"))?;
        let params = OcrEngineParams {
            detection_model: Some(detection),
            recognition_model: Some(recognition),
            ..OcrEngineParams::default()
        };
        Ok(Self(OcrEngine::new(params)?))
    }

    pub fn recognize(
        &self,
        mut reader: ImageReader<impl std::io::BufRead + std::io::Seek>,
    ) -> Result<Vec<PdfParagraph>> {
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(16_384);
        limits.max_image_height = Some(16_384);
        reader.limits(limits);
        let image = reader
            .decode()
            .context("Berang couldn't open this image.")?;
        let rgb = image.into_rgb8();
        let input = self
            .0
            .prepare_input(ImageSource::from_bytes(rgb.as_raw(), rgb.dimensions())?)?;
        let words = self.0.detect_words(&input)?;
        let lines = self.0.find_text_lines(&input, &words);
        let height = f64::from(rgb.height());
        let lines = self
            .0
            .recognize_text(&input, &lines)?
            .into_iter()
            .flatten()
            .map(|line| {
                let bounds = line.bounding_rect();
                PdfLine {
                    text: line.to_string(),
                    x: f64::from(bounds.left()),
                    y: height - f64::from(bounds.bottom()),
                    width: f64::from(bounds.width()),
                    height: f64::from(bounds.height()),
                }
            })
            .collect();
        Ok(pdf_paragraphs(&[lines], &[height], false))
    }

    pub fn open(&self, path: &Path) -> Result<Vec<PdfParagraph>> {
        let reader = ImageReader::open(path)
            .and_then(ImageReader::with_guessed_format)
            .context("Berang couldn't open this image.")?;
        self.recognize(reader)
    }
}

pub fn supports(path: &Path) -> bool {
    ImageFormat::from_path(path).is_ok_and(|format| format.reading_enabled())
}
