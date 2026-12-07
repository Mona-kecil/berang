use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, ensure};
use ashpd::desktop::{ResponseError, screenshot::Screenshot};
use url::Url;

pub(crate) struct Capture(PathBuf);

impl Capture {
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        // Hyprland's portal leaves the most recent crop in its runtime directory. Other
        // backends can return a persistent file that the user chose to save.
        if let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR")
            && self.0.parent() == Some(PathBuf::from(runtime).join("hypr").as_path())
            && self.0.file_name().is_some_and(|name| {
                let name = name.to_string_lossy();
                name.starts_with("xdph_screenshot_") && name.ends_with(".png")
            })
        {
            let _ = std::fs::remove_file(&self.0);
        }
    }
}

/// ScreenArea.tla, PickedBeforeSpeaking. A cancelled selection yields no image.
pub(crate) fn pick() -> Result<Option<Capture>> {
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
        // The Hyprland backend silently takes the whole screen if slurp is missing.
        ensure!(
            on_path("slurp") && on_path("grim"),
            "Install slurp and grim to read a screen area."
        );
    }
    let response = futures_lite::future::block_on(Screenshot::request().interactive(true).send())
        .and_then(|request| request.response());
    let screenshot = match response {
        Ok(screenshot) => screenshot,
        Err(ashpd::Error::Response(ResponseError::Cancelled)) => return Ok(None),
        Err(error) => {
            return Err(error)
                .context("Berang couldn't capture the area. Check your screenshot portal.");
        }
    };
    let path = Url::parse(screenshot.uri().as_str())?
        .to_file_path()
        .ok()
        .context("Berang couldn't open the capture from the screenshot portal.")?;
    Ok(Some(Capture(path)))
}

fn on_path(program: &str) -> bool {
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).any(|dir| {
        dir.join(program)
            .metadata()
            .is_ok_and(|file| file.is_file() && file.permissions().mode() & 0o111 != 0)
    })
}
