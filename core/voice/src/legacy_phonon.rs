use std::ffi::{CStr, CString, c_void};
use std::mem::MaybeUninit;
use std::path::{Path, PathBuf};
use std::ptr;

use anyhow::{Result, bail};
use ptts_ffi::{PTTS_UNIT_ANE, PttsHandle, ptts_last_error, ptts_new, ptts_set_voice, ptts_speak};
use serde::Deserialize;

pub(crate) fn directory(root: &Path) -> PathBuf {
    root.join("models")
}

pub(crate) fn voices(root: &Path) -> Option<Vec<String>> {
    #[derive(Deserialize)]
    struct Bundle {
        voices: Vec<String>,
        files: Vec<Asset>,
    }

    #[derive(Deserialize)]
    struct Asset {
        path: PathBuf,
        size: u64,
    }

    let dir = directory(root);
    let bundle: Bundle =
        serde_json::from_slice(&std::fs::read(dir.join("bundle.json")).ok()?).ok()?;
    if bundle.files.is_empty() || bundle.voices.is_empty() {
        return None;
    }
    bundle
        .files
        .iter()
        .all(|asset| {
            std::fs::metadata(dir.join(&asset.path))
                .is_ok_and(|file| file.is_file() && file.len() == asset.size)
        })
        .then(|| {
            let mut voices = bundle.voices;
            voices.sort_by(|a, b| (a != "default", a).cmp(&(b != "default", b)));
            voices
        })
}

pub(crate) struct LegacyPhonon(Box<PttsHandle>);

impl LegacyPhonon {
    pub(crate) fn load(root: &Path) -> Result<Self> {
        let path = directory(root);
        let path = CString::new(path.as_os_str().as_encoded_bytes())?;
        // ptts_new takes NUL-terminated strings and returns an owned Box or null.
        let handle = unsafe { ptts_new(path.as_ptr(), PTTS_UNIT_ANE, c"en".as_ptr()) };
        if handle.is_null() {
            bail!("{}", last_error(ptr::null()));
        }
        let mut voice = Self(unsafe { Box::from_raw(handle) });
        voice.set_voice("default")?;
        Ok(voice)
    }

    pub(crate) fn set_voice(&mut self, name: &str) -> Result<()> {
        let name = CString::new(name)?;
        let handle = &mut *self.0;
        // The handle is live and exclusively borrowed, and the name is a C string.
        if !unsafe { ptts_set_voice(handle, name.as_ptr()) } {
            bail!("{}", last_error(handle));
        }
        Ok(())
    }

    pub(crate) fn speak(
        &mut self,
        text: &str,
        mut sink: &mut dyn FnMut(&[f32]) -> bool,
    ) -> Result<()> {
        extern "C" fn frame(pcm: *const f32, size: usize, user: *mut c_void) -> bool {
            // ptts_speak delivers a borrowed PCM frame and invokes this callback synchronously.
            let (sink, pcm) = unsafe {
                (
                    &mut *user.cast::<&mut dyn FnMut(&[f32]) -> bool>(),
                    std::slice::from_raw_parts(pcm, size),
                )
            };
            sink(pcm)
        }

        let text = CString::new(text.replace('\0', " "))?;
        let handle = &mut *self.0;
        let mut out = MaybeUninit::uninit();
        // The callback and its context outlive this call. We only need the frames, not the timings.
        if !unsafe {
            ptts_speak(
                handle,
                text.as_ptr(),
                frame,
                ptr::from_mut(&mut sink).cast(),
                out.as_mut_ptr(),
            )
        } {
            bail!("{}", last_error(handle));
        }
        Ok(())
    }
}

fn last_error(handle: *const PttsHandle) -> String {
    // The error is borrowed from the handle or from this thread's failed ptts_new call.
    let error = unsafe { ptts_last_error(handle) };
    if error.is_null() {
        "The voice stopped.".into()
    } else {
        unsafe { CStr::from_ptr(error) }
            .to_string_lossy()
            .into_owned()
    }
}
