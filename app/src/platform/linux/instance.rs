//! Owns the Linux command socket. Its lock and stale-socket recovery follow model/ReadShortcut.tla.

use std::fs::{self, DirBuilder, File, OpenOptions, TryLockError};
use std::io::{self, ErrorKind};
use std::os::unix::{fs::DirBuilderExt, net::UnixDatagram};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use async_io::Async;

const READ: &[u8] = b"read";
const OPEN: &[u8] = b"open";
const _: () = assert!(READ.len() == 4 && OPEN.len() == 4);

/// A command another process sent to the running app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Read,
    Open,
}

pub struct Instance {
    socket: Async<UnixDatagram>,
    path: PathBuf,
    _lock: File,
}

impl Instance {
    /// Returns `None` when another Berang already holds the lock.
    pub fn claim() -> Result<Option<Self>> {
        Self::claim_in(&directory()?)
    }

    fn claim_in(directory: &Path) -> Result<Option<Self>> {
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
            Err(TryLockError::WouldBlock) => return Ok(None),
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
        Ok(Some(Self {
            socket,
            path,
            _lock: lock,
        }))
    }

    pub async fn request(&self) -> io::Result<Request> {
        // One extra byte distinguishes a valid request from a longer, truncated datagram.
        let mut bytes = [0; 5];
        loop {
            let count = self.socket.recv(&mut bytes).await?;
            match &bytes[..count] {
                READ => return Ok(Request::Read),
                OPEN => return Ok(Request::Open),
                _ => {}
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
    explain(send_to(&directory()?, READ))
}

/// A second launch can reach the lock before the first one binds its socket, so retry briefly.
pub fn send_open() -> Result<()> {
    let directory = directory()?;
    let mut tries = 0;
    loop {
        match send_to(&directory, OPEN) {
            Err(error) if tries < 10 && is_missing(&error) => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(100));
            }
            result => return explain(result),
        }
    }
}

fn is_missing(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        ErrorKind::NotFound | ErrorKind::ConnectionRefused
    )
}

fn explain(result: io::Result<()>) -> Result<()> {
    match result {
        Err(error) if is_missing(&error) => {
            Err(error).context("Berang isn't running. Start Berang, then try again.")
        }
        result => result.context("Couldn't send the request to Berang"),
    }
}

fn send_to(directory: &Path, request: &[u8]) -> io::Result<()> {
    let socket = UnixDatagram::unbound()?;
    socket.set_write_timeout(Some(Duration::from_millis(500)))?;
    socket
        .send_to(request, directory.join("read.sock"))
        .map(drop)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_and_read_are_separate_requests() {
        let directory = tempfile::tempdir().unwrap();
        let instance = Instance::claim_in(directory.path()).unwrap().unwrap();
        let sent: [&[u8]; 4] = [OPEN, b"close", READ, b"opened"];
        for bytes in sent {
            send_to(directory.path(), bytes).unwrap();
        }
        send_to(directory.path(), OPEN).unwrap();
        let received: Vec<_> = (0..3)
            .map(|_| futures_lite::future::block_on(instance.request()).unwrap())
            .collect();
        assert_eq!(received, [Request::Open, Request::Read, Request::Open]);
    }

    #[test]
    fn second_claim_finds_the_first_and_sends_open() {
        let directory = tempfile::tempdir().unwrap();
        let first = Instance::claim_in(directory.path()).unwrap().unwrap();
        assert!(Instance::claim_in(directory.path()).unwrap().is_none());
        send_to(directory.path(), OPEN).unwrap();
        assert_eq!(
            futures_lite::future::block_on(first.request()).unwrap(),
            Request::Open
        );
    }

    #[test]
    fn open_without_a_running_app_names_the_problem() {
        let directory = tempfile::tempdir().unwrap();
        let error = explain(send_to(directory.path(), OPEN)).unwrap_err();
        assert_eq!(
            error.to_string(),
            "Berang isn't running. Start Berang, then try again."
        );
    }
}
