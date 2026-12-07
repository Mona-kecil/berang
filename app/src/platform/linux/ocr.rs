use std::path::Path;
use std::time::Instant;

use anyhow::{Context as _, Result, ensure};
use berang_ocr::Recognizer;
use berang_voice::{audio::Gate, ocr};

pub(crate) fn read(path: &Path, root: &Path, gate: &Gate) -> Result<Vec<String>> {
    if ocr::remaining_bytes(root) != 0 {
        ocr::install(root, |_| !gate.stopped())
            .context("Berang couldn't download the text recognition models. Try again.")?;
    }
    ensure!(!gate.stopped(), "Text recognition was cancelled.");
    let started = Instant::now();
    let recognizer = Recognizer::load(&ocr::models(root))
        .context("Berang couldn't load the text recognition models.")?;
    let blocks = recognizer.open(path)?;
    crate::log(&format!(
        "image OCR finished in {:.0} ms ({} blocks)",
        started.elapsed().as_secs_f64() * 1000.0,
        blocks.len()
    ));
    Ok(blocks.into_iter().map(|paragraph| paragraph.text).collect())
}
