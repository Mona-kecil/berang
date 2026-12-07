use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use reqwest::blocking::Client;
use serde::Deserialize;
use sha2::{Digest, Sha256};

const MODEL_URL: &str = "https://huggingface.co/KittenML/kitten-tts-2-nano/resolve/0843ae614780b04e4260c91b601e374c4b81250d";
const G2P_URL: &str = "https://huggingface.co/beshkenadze/kitten-tts-g2p/resolve/9c692b92682d959d9013a9cfe6a49541997add18";
const LEGACY_G2P: &str = "G2P/mlx-audio/beshkenadze_kitten-tts-g2p";

#[derive(Deserialize)]
struct Asset {
    path: String,
    size: u64,
    sha256: String,
    #[serde(default)]
    g2p: bool,
}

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

fn has_all_assets(folder: &Path, assets: &[Asset]) -> bool {
    assets.iter().all(|asset| {
        fs::metadata(folder.join(&asset.path))
            .is_ok_and(|file| file.is_file() && file.len() == asset.size)
    })
}

pub fn is_installed(root: &Path) -> bool {
    has_all_assets(&checkpoint(root), &ASSETS)
}

pub fn download_size() -> u64 {
    ASSETS.iter().map(|asset| asset.size).sum()
}

/// Implements Update.tla's Kitten download. A verified checkpoint appears in one rename.
pub fn install(root: &Path, progress: impl FnMut(f64) -> bool) -> Result<()> {
    let client = Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(300))
        .build()?;
    install_with(root, &ASSETS, progress, |asset| {
        let base = if asset.g2p { G2P_URL } else { MODEL_URL };
        Ok(client
            .get(format!("{base}/{}", asset.path))
            .send()?
            .error_for_status()?)
    })
}

fn install_with<R: Read>(
    root: &Path,
    assets: &[Asset],
    mut progress: impl FnMut(f64) -> bool,
    mut fetch: impl FnMut(&Asset) -> Result<R>,
) -> Result<()> {
    fs::create_dir_all(root)?;
    let lock = File::create(root.join(".onnx-install.lock"))?;
    lock.lock()?;

    let target = checkpoint(root);
    let staging = root.join(".onnx-2-nano-en.partial");
    if staging.exists() {
        fs::remove_dir_all(&staging)?;
    }
    if has_all_assets(&target, assets) {
        progress(1.0);
        return Ok(());
    }

    let total: u64 = assets.iter().map(|asset| asset.size).sum();
    let mut done = 0;
    let mut last_percent = 0;
    fs::create_dir(&staging)?;
    let result = (|| {
        for asset in assets {
            ensure!(
                progress(f64::from(last_percent) / 100.0),
                "The Kitten download was cancelled."
            );
            let path = staging.join(&asset.path);
            let legacy = if asset.g2p {
                root.join(LEGACY_G2P)
            } else {
                root.to_path_buf()
            };
            if !File::open(legacy.join(&asset.path))
                .is_ok_and(|file| stage(file, &path, asset, |_| Ok(())).is_ok())
            {
                let source = fetch(asset).context("Kitten couldn't download. Try again.")?;
                stage(source, &path, asset, |size| {
                    let percent = ((done + size) * 100 / total).min(99) as u8;
                    if percent != last_percent {
                        last_percent = percent;
                        ensure!(
                            progress(f64::from(percent) / 100.0),
                            "The Kitten download was cancelled."
                        );
                    }
                    Ok(())
                })?;
            }
            done += asset.size;
            last_percent = (done * 100 / total).min(99) as u8;
        }
        ensure!(progress(0.99), "The Kitten download was cancelled.");
        if target.exists() {
            fs::remove_dir_all(&target)?;
        }
        fs::rename(&staging, &target)?;
        progress(1.0);
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(staging);
    }
    result
}

fn stage(
    mut source: impl Read,
    path: &Path,
    asset: &Asset,
    mut received: impl FnMut(u64) -> Result<()>,
) -> Result<()> {
    let mut file = File::create(path)?;
    let mut hash = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    let mut size = 0;
    loop {
        let count = source
            .read(&mut buffer)
            .context("The Kitten download stopped. Try again.")?;
        if count == 0 {
            break;
        }
        size += count as u64;
        ensure!(
            size <= asset.size,
            "The Kitten download is corrupt. Try again."
        );
        let bytes = &buffer[..count];
        file.write_all(bytes)?;
        hash.update(bytes);
        received(size)?;
    }
    ensure!(
        size == asset.size && hex::encode(hash.finalize()) == asset.sha256,
        "The Kitten download is corrupt. Try again."
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(path: &str, bytes: &[u8]) -> Asset {
        Asset {
            path: path.into(),
            size: bytes.len() as u64,
            sha256: hex::encode(Sha256::digest(bytes)),
            g2p: false,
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
