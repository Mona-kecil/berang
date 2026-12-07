use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use anyhow::Result;

use crate::checkpoint::{self, Asset};

const MODEL_URL: &str = "https://huggingface.co/KittenML/kitten-tts-2-nano/resolve/0843ae614780b04e4260c91b601e374c4b81250d";
const G2P_URL: &str = "https://huggingface.co/beshkenadze/kitten-tts-g2p/resolve/9c692b92682d959d9013a9cfe6a49541997add18";
const LEGACY_G2P: &str = "G2P/mlx-audio/beshkenadze_kitten-tts-g2p";

static ASSETS: LazyLock<Vec<Asset>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("assets.json")).expect("valid Kitten asset manifest")
});

pub fn checkpoint(root: &Path) -> PathBuf {
    root.join("onnx-2-nano-en")
}

pub(super) fn phonemizer_path(root: &Path, cache: Option<&Path>) -> PathBuf {
    match cache {
        Some(cache) if cache.join("us_gold.json").is_file() => cache.to_path_buf(),
        Some(cache) => cache.join("mlx-audio/beshkenadze_kitten-tts-g2p"),
        None if is_installed(root) => checkpoint(root),
        None => root.join(LEGACY_G2P),
    }
}

pub fn is_installed(root: &Path) -> bool {
    checkpoint::has_all_assets(&checkpoint(root), &ASSETS)
}

pub fn download_size() -> u64 {
    ASSETS.iter().map(|asset| asset.size).sum()
}

/// Implements Update.tla's Kitten download. A verified checkpoint appears in one rename.
pub fn install(root: &Path, progress: impl FnMut(f64) -> bool) -> Result<()> {
    let client = checkpoint::client()?;
    install_with(root, &ASSETS, progress, |asset| {
        let base = if asset.source == "g2p" {
            G2P_URL
        } else {
            MODEL_URL
        };
        Ok(client
            .get(format!("{base}/{}", asset.path))
            .send()?
            .error_for_status()?)
    })
}

fn install_with<R: Read>(
    root: &Path,
    assets: &[Asset],
    progress: impl FnMut(f64) -> bool,
    fetch: impl FnMut(&Asset) -> Result<R>,
) -> Result<()> {
    checkpoint::install_with(
        &checkpoint(root),
        "Kitten",
        ".onnx-install.lock",
        assets,
        progress,
        |asset| {
            let folder = if asset.source == "g2p" {
                root.join(LEGACY_G2P)
            } else {
                root.to_path_buf()
            };
            Some(folder.join(&asset.path))
        },
        fetch,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::fs;

    fn asset(path: &str, bytes: &[u8]) -> Asset {
        Asset {
            path: path.into(),
            size: bytes.len() as u64,
            sha256: hex::encode(Sha256::digest(bytes)),
            source: String::new(),
        }
    }

    #[test]
    fn cancelled_and_corrupt_downloads_leave_no_checkpoint_and_can_retry() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let assets = [asset("weights", b"model")];

        assert!(install_with(root, &assets, |p| p == 0.0, |_| Ok(&b"model"[..])).is_err());
        for bytes in [&b"mode"[..], &b"wrong"[..]] {
            assert!(install_with(root, &assets, |_| true, |_| Ok(bytes)).is_err());
        }
        assert!(!checkpoint(root).exists());

        install_with(root, &assets, |_| true, |_| Ok(&b"model"[..])).unwrap();
        assert_eq!(
            fs::read(checkpoint(root).join("weights")).unwrap(),
            b"model"
        );
    }

    #[test]
    fn reuses_verified_legacy_files_without_changing_them() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let config = b"voice config";
        fs::write(root.join("config"), config).unwrap();
        let assets = [asset("config", config), asset("weights", b"model")];
        install_with(
            root,
            &assets,
            |_| true,
            |asset| {
                assert_eq!(asset.path, "weights");
                Ok(&b"model"[..])
            },
        )
        .unwrap();
        assert_eq!(fs::read(checkpoint(root).join("config")).unwrap(), config);
        assert_eq!(fs::read(root.join("config")).unwrap(), config);
    }
}
