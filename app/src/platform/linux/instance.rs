//! Owns the Linux command socket. Its lock and stale-socket recovery follow model/ReadShortcut.tla.

use std::fs::{self, DirBuilder, File, OpenOptions, TryLockError};
use std::io::{self, ErrorKind};
use std::os::unix::{fs::DirBuilderExt, net::UnixDatagram};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use async_io::Async;

const READ: &[u8] = b"read";

pub struct Instance {
    socket: Async<UnixDatagram>,
    path: PathBuf,
    _lock: File,
}

impl Instance {
    pub fn claim() -> Result<Self> {
        Self::claim_in(&directory()?)
    }

    fn claim_in(directory: &Path) -> Result<Self> {
        match DirBuilder::new().mode(0o700).create(directory) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error).context("Couldn't create Berang's runtime directory"),
        }

        // Keep the lock file in place. Unlinking it would let another launch lock a different inode.
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(directory.join("lock"))?;
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => bail!("Berang is already running."),
            Err(TryLockError::Error(error)) => {
                return Err(error).context("Couldn't lock Berang's runtime directory");
            }
        }

        let path = directory.join("read.sock");
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error).context("Couldn't remove Berang's stale socket"),
        }
        let socket =
            Async::<UnixDatagram>::bind(&path).context("Couldn't open Berang's read socket")?;
        Ok(Self {
            socket,
            path,
            _lock: lock,
        })
    }

    pub async fn read_request(&self) -> io::Result<()> {
        // One extra byte distinguishes a valid request from a longer, truncated datagram.
        let mut bytes = [0; READ.len() + 1];
        loop {
            let count = self.socket.recv(&mut bytes).await?;
            if &bytes[..count] == READ {
                return Ok(());
            }
        }
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

pub fn send_read() -> Result<()> {
    send_read_to(&directory()?)
}

fn send_read_to(directory: &Path) -> Result<()> {
    let socket = UnixDatagram::unbound()?;
    socket.set_write_timeout(Some(Duration::from_millis(500)))?;
    match socket.send_to(READ, directory.join("read.sock")) {
        Ok(_) => Ok(()),
        Err(error)
            if matches!(
                error.kind(),
                ErrorKind::NotFound | ErrorKind::ConnectionRefused
            ) =>
        {
            bail!("Berang isn't running. Start Berang, then try again.")
        }
        Err(error) => Err(error).context("Couldn't send Read to Berang"),
    }
}

fn directory() -> Result<PathBuf> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").context("XDG_RUNTIME_DIR is missing")?;
    let runtime = PathBuf::from(runtime);
    ensure!(
        runtime.is_absolute(),
        "XDG_RUNTIME_DIR must be an absolute path"
    );
    Ok(runtime.join("berang"))
}
