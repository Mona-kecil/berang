use gpui::App;

pub fn text(cx: &App) -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        use wl_clipboard_rs::paste::{ClipboardType, Error, MimeType, Seat, get_contents};

        // The player never takes keyboard focus, so it cannot rely on wl_data_device offers.
        match get_contents(ClipboardType::Regular, Seat::Unspecified, MimeType::Text) {
            Ok((pipe, mime)) => return read_text(pipe, &mime).map_err(log_error).ok(),
            Err(Error::ClipboardEmpty | Error::NoMimeType | Error::NoSeats) => return None,
            Err(
                Error::MissingProtocol { .. }
                | Error::WaylandConnection(_)
                | Error::SocketOpenError(_)
                | Error::WaylandCommunication(_),
            ) => {}
            Err(error) => {
                log_error(error);
                return None;
            }
        }
    }

    cx.read_from_clipboard().and_then(|item| item.text())
}

#[cfg(target_os = "linux")]
fn log_error(error: impl std::fmt::Display) {
    crate::log(&format!("could not read the Wayland clipboard: {error}"));
}

#[cfg(target_os = "linux")]
fn read_text(
    mut pipe: impl std::io::Read + std::os::fd::AsFd,
    mime: &str,
) -> std::io::Result<String> {
    use rustix::event::{PollFd, PollFlags, poll};
    use std::io::{Error, ErrorKind};
    use std::time::{Duration, Instant};

    // A clipboard owner can stall while writing to the pipe. Bound the wait on the UI thread.
    let deadline = Instant::now() + Duration::from_millis(150);
    let mut bytes = Vec::new();
    let mut buffer = [0; 8192];
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero()
            || poll(
                &mut [PollFd::new(&pipe, PollFlags::IN)],
                Some(&remaining.try_into().expect("short timeout")),
            )? == 0
        {
            return Err(ErrorKind::TimedOut.into());
        }
        let count = pipe.read(&mut buffer)?;
        if count == 0 {
            return match String::from_utf8(bytes) {
                Ok(text) => Ok(text),
                Err(error) if mime == "STRING" => {
                    Ok(error.into_bytes().into_iter().map(char::from).collect())
                }
                Err(error) => Err(Error::new(ErrorKind::InvalidData, error)),
            };
        }
        bytes.extend_from_slice(&buffer[..count]);
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::io::{ErrorKind, Write, pipe};

    #[test]
    fn reads_utf8_text_to_eof() {
        let (reader, mut writer) = pipe().unwrap();
        writer.write_all("Otters swim.\nCafé.".as_bytes()).unwrap();
        drop(writer);
        assert_eq!(
            read_text(reader, "UTF8_STRING").unwrap(),
            "Otters swim.\nCafé."
        );
    }

    #[test]
    fn a_stalled_clipboard_owner_does_not_hold_the_ui() {
        let (reader, mut writer) = pipe().unwrap();
        writer.write_all(b"Partial text").unwrap();
        assert_eq!(
            read_text(reader, "text/plain").unwrap_err().kind(),
            ErrorKind::TimedOut
        );
    }
}
