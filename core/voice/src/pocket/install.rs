use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use anyhow::Result;

use crate::checkpoint::{self, Asset};

const MODEL_URL: &str = "https://huggingface.co/lookbe/pocket-tts-onnx/resolve/2e0e9d07eaae6307514fc8998d68d5931f67e97b/legacy";
const VOICE_URL: &str = "https://huggingface.co/mlx-community/pocket-tts/resolve/cbf71d5f6657bbc3f4bc02f85ee408261225bec7";
const LEGACY: &str = "mlx-audio/mlx-community_pocket-tts";

static ASSETS: LazyLock<Vec<Asset>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("assets.json")).expect("valid Pocket asset manifest")
});

pub(super) fn folder(root: &Path) -> PathBuf {
    root.join("onnx-100m-en")
}

pub fn is_installed(root: &Path) -> bool {
    checkpoint::has_all_assets(&folder(root), &ASSETS)
}

pub(super) fn voice_names() -> impl Iterator<Item = &'static str> {
    ASSETS.iter().filter_map(|asset| {
        asset
            .path
            .strip_prefix("embeddings/")?
            .strip_suffix(".safetensors")
    })
}

pub fn voices(root: &Path) -> Vec<String> {
    if !is_installed(root) {
        return Vec::new();
    }
    voice_names().map(str::to_owned).collect()
}

pub fn download_size() -> u64 {
    ASSETS.iter().map(|asset| asset.size).sum()
}

/// Implements Update.tla's Pocket download. The CPU checkpoint is published only after verification.
pub fn install(root: &Path, progress: impl FnMut(f64) -> bool) -> Result<()> {
    let client = checkpoint::client()?;
    checkpoint::install_with(
        &folder(root),
        "Pocket",
        ".onnx-install.lock",
        &ASSETS,
        progress,
        |asset| Some(root.join(LEGACY).join(&asset.path)),
        |asset| {
            let base = if asset.source == "embedding" {
                VOICE_URL
            } else {
                MODEL_URL
            };
            Ok(client
                .get(format!("{base}/{}", asset.path))
                .send()?
                .error_for_status()?)
        },
    )
}
