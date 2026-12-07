//! The OCR checkpoint uses the same locked, verified install as the voice checkpoints.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use anyhow::Result;

use crate::checkpoint::{self, Asset};

const MODEL_URL: &str = "https://ocrs-models.s3-accelerate.amazonaws.com";

static ASSETS: LazyLock<[Asset; 2]> = LazyLock::new(|| {
    serde_json::from_str(include_str!("ocr-assets.json")).expect("valid OCR asset manifest")
});

pub fn models(root: &Path) -> PathBuf {
    root.join("latin-2026-09")
}

pub fn remaining_bytes(root: &Path) -> u64 {
    if checkpoint::has_all_assets(&models(root), ASSETS.as_slice()) {
        0
    } else {
        ASSETS.iter().map(|asset| asset.size).sum()
    }
}

/// Uses the verified checkpoint publication modeled by Update.tla. Both models become visible together.
pub fn install(root: &Path, progress: impl FnMut(f64) -> bool) -> Result<()> {
    let client = checkpoint::client()?;
    checkpoint::install_with(
        &models(root),
        "Text recognition",
        ".install.lock",
        ASSETS.as_slice(),
        progress,
        |_| None,
        |asset| {
            Ok(client
                .get(format!("{MODEL_URL}/{}", asset.path))
                .send()?
                .error_for_status()?)
        },
    )
}
