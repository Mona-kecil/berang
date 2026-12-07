use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use anyhow::Result;

use crate::checkpoint::{self, Asset};

const MODEL_URL: &str =
    "https://huggingface.co/gradium/phonon-31m-en/resolve/92741c5b07d085ff840e26fea8ce43110b87852f";
const VOICES_URL: &str =
    "https://huggingface.co/gradium/phonon-voices/resolve/da6c9ec0d47be8df5c87c730a3aa97187f3229c3";

static ASSETS: LazyLock<Vec<Asset>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("phonon-assets.json")).expect("valid Phonon asset manifest")
});

pub fn download_size() -> u64 {
    ASSETS.iter().map(|asset| asset.size).sum()
}

pub(crate) fn checkpoint(root: &Path) -> PathBuf {
    root.join("cpu-31m-en")
}

pub(crate) fn cpu_installed(root: &Path) -> bool {
    checkpoint::has_all_assets(&checkpoint(root), &ASSETS)
}

pub(crate) fn cpu_voices() -> Vec<String> {
    std::iter::once("default".to_owned())
        .chain(ASSETS.iter().filter_map(|asset| {
            Some(
                asset
                    .path
                    .strip_prefix("voices/")?
                    .strip_suffix(".safetensors")?
                    .to_owned(),
            )
        }))
        .collect()
}

/// Implements Update.tla's Phonon download. A verified checkpoint is only visible
/// once its staging directory has been renamed into place.
pub fn install(root: &Path, progress: impl FnMut(f64) -> bool) -> Result<()> {
    let client = checkpoint::client()?;
    install_with(root, &ASSETS, progress, |asset| {
        let (base, path) = if asset.source.is_empty() {
            (MODEL_URL, &asset.path)
        } else {
            (VOICES_URL, &asset.source)
        };
        Ok(client
            .get(format!("{base}/{path}"))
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
        "Phonon",
        ".install.lock",
        assets,
        progress,
        |_| None,
        fetch,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::fs;

    fn asset(path: &str, data: &[u8]) -> Asset {
        Asset {
            path: path.into(),
            size: data.len() as u64,
            sha256: hex::encode(Sha256::digest(data)),
            source: String::new(),
        }
    }

    #[test]
    fn an_interrupted_download_is_hidden_and_can_be_retried() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        let assets = [
            asset("config.json", b"config"),
            asset("model.q8.gguf", b"weights"),
        ];
        let fetch = |asset: &Asset| {
            assert!(!checkpoint(root).exists());
            Ok(if asset.path == "config.json" {
                &b"config"[..]
            } else {
                &b"weights"[..]
            })
        };

        let partial = root.join(".cpu-31m-en.partial");
        fs::create_dir(&partial).unwrap();
        fs::write(partial.join("config.json"), b"config").unwrap();
        assert!(!cpu_installed(root));
        assert!(install_with(root, &assets, |p| p < 0.5, fetch).is_err());
        assert!(!checkpoint(root).exists());
        assert!(!partial.exists());

        install_with(root, &assets, |_| true, fetch).unwrap();
        assert_eq!(
            fs::read(checkpoint(root).join("model.q8.gguf")).unwrap(),
            b"weights"
        );
    }

    #[test]
    fn truncated_and_corrupt_downloads_are_never_published() {
        let root = tempfile::tempdir().unwrap();
        let assets = [asset("model.q8.gguf", b"weights")];
        for data in [&b"weigh"[..], &b"badfile"[..]] {
            assert!(install_with(root.path(), &assets, |_| true, |_| Ok(data)).is_err());
            assert!(!checkpoint(root.path()).exists());
        }
    }
}
