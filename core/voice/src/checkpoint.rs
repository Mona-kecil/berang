use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use reqwest::blocking::Client;
use serde::Deserialize;
use sha2::{Digest, Sha256};

#[derive(Deserialize)]
pub(crate) struct Asset {
    pub path: String,
    pub size: u64,
    pub sha256: String,
    #[serde(default)]
    pub source: String,
}

pub(crate) fn has_all_assets(folder: &Path, assets: &[Asset]) -> bool {
    assets.iter().all(|asset| {
        fs::metadata(folder.join(&asset.path))
            .is_ok_and(|file| file.is_file() && file.len() == asset.size)
    })
}

pub(crate) fn client() -> Result<Client> {
    Ok(Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(300))
        .build()?)
}

pub(crate) fn install_with<R: Read>(
    target: &Path,
    engine: &str,
    lock_name: &str,
    assets: &[Asset],
    mut progress: impl FnMut(f64) -> bool,
    legacy: impl Fn(&Asset) -> Option<PathBuf>,
    mut fetch: impl FnMut(&Asset) -> Result<R>,
) -> Result<()> {
    let root = target.parent().expect("checkpoint has a parent");
    let checkpoint = target
        .file_name()
        .expect("checkpoint has a name")
        .to_string_lossy();
    fs::create_dir_all(root)?;
    let lock = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join(lock_name))?;
    lock.lock()?;

    let staging = root.join(format!(".{checkpoint}.partial"));
    if staging.exists() {
        fs::remove_dir_all(&staging)?;
    }
    if has_all_assets(target, assets) {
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
                "The {engine} download was cancelled."
            );
            let path = staging.join(&asset.path);
            fs::create_dir_all(path.parent().expect("asset has a parent"))?;
            let reused = legacy(asset)
                .and_then(|path| File::open(path).ok())
                .is_some_and(|file| stage(file, &path, asset, engine, |_| Ok(())).is_ok());
            if !reused {
                let source = fetch(asset)
                    .with_context(|| format!("{engine} couldn't download. Try again."))?;
                stage(source, &path, asset, engine, |size| {
                    let percent = ((done + size) * 100 / total).min(99) as u8;
                    if percent != last_percent {
                        last_percent = percent;
                        ensure!(
                            progress(f64::from(percent) / 100.0),
                            "The {engine} download was cancelled."
                        );
                    }
                    Ok(())
                })?;
            }
            done += asset.size;
            last_percent = (done * 100 / total).min(99) as u8;
        }
        ensure!(progress(0.99), "The {engine} download was cancelled.");
        if target.exists() {
            fs::remove_dir_all(target)?;
        }
        fs::rename(&staging, target)?;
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
    engine: &str,
    mut received: impl FnMut(u64) -> Result<()>,
) -> Result<()> {
    let mut file = File::create(path)?;
    let mut hash = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    let mut size = 0;
    loop {
        let count = source
            .read(&mut buffer)
            .with_context(|| format!("The {engine} download stopped. Try again."))?;
        if count == 0 {
            break;
        }
        size += count as u64;
        ensure!(
            size <= asset.size,
            "The {engine} download is corrupt. Try again."
        );
        let bytes = &buffer[..count];
        file.write_all(bytes)?;
        hash.update(bytes);
        received(size)?;
    }
    ensure!(
        size == asset.size && hex::encode(hash.finalize()) == asset.sha256,
        "The {engine} download is corrupt. Try again."
    );
    Ok(())
}
