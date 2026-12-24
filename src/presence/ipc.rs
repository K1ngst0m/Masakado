//! The stock IPC client blocks on handshake and activity replies. Use the
//! crate's protocol over a nonblocking stream with a deadline for each reply.
use super::Status;
use discord_rich_presence::{error::Error, DiscordIpc};
use std::{
    io::{self, Read, Write},
    sync::{Mutex, Weak},
    thread,
    time::{Duration, Instant},
};

#[cfg(unix)]
pub(super) type Stream = std::os::unix::net::UnixStream;
#[cfg(windows)]
pub(super) type Stream = std::fs::File;

#[cfg(unix)]
pub(super) fn open() -> io::Result<Stream> {
    use rustix::net::{
        connect, socket_with, AddressFamily, SocketAddrUnix, SocketFlags, SocketType,
    };
    use std::{env, path::PathBuf};

    // Include the Flatpak, Snap and Vesktop locations supported by the crate.
    const SUBDIRS: &[&str] = &[
        "",
        "app/com.discordapp.Discord",
        "app/com.discordapp.DiscordCanary",
        "app/dev.vencord.Vesktop",
        ".flatpak/com.discordapp.Discord/xdg-run",
        ".flatpak/com.discordapp.DiscordCanary/xdg-run",
        ".flatpak/dev.vencord.Vesktop/xdg-run",
        "snap.discord-canary",
        "snap.discord",
    ];
    for key in ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"] {
        let Some(dir) = env::var_os(key) else {
            continue;
        };
        let mut dir = PathBuf::from(dir);
        if !dir.is_absolute() {
            continue;
        }
        if key == "XDG_RUNTIME_DIR" && env::var_os("SNAP").is_some() {
            dir.pop();
        }
        for i in 0..10 {
            let name = format!("discord-ipc-{i}");
            for sub in SUBDIRS {
                let path = dir.join(sub).join(&name);
                if !path.exists() {
                    continue;
                }
                let Ok(addr) = SocketAddrUnix::new(path.as_path()) else {
                    continue;
                };
                let fd = socket_with(
                    AddressFamily::UNIX,
                    SocketType::STREAM,
                    SocketFlags::CLOEXEC | SocketFlags::NONBLOCK,
                    None,
                )?;
                if connect(&fd, &addr).is_ok() {
                    return Ok(fd.into());
                }
            }
        }
    }
    Err(io::ErrorKind::NotFound.into())
}

#[cfg(windows)]
pub(super) fn open() -> io::Result<Stream> {
    use std::{fs::OpenOptions, os::windows::io::AsRawHandle, ptr::null};
    use windows_sys::Win32::System::Pipes::{SetNamedPipeHandleState, PIPE_NOWAIT};
    for i in 0..10 {
        let path = format!(r"\\.\pipe\discord-ipc-{i}");
        let Ok(file) = OpenOptions::new().read(true).write(true).open(path) else {
            continue;
        };
        // SAFETY: file owns this handle for the call. The optional parameters are unused.
        if unsafe { SetNamedPipeHandleState(file.as_raw_handle(), &PIPE_NOWAIT, null(), null()) }
            != 0
        {
            return Ok(file);
        }
    }
    Err(io::ErrorKind::NotFound.into())
}

pub(super) struct Client {
    pub id: String,
    pub open: Box<dyn Fn() -> io::Result<Stream> + Send>,
    pub session: Weak<Mutex<Status>>,
    pub stream: Option<Stream>,
}

fn retry(e: &io::Error) -> bool {
    #[cfg(windows)]
    if e.raw_os_error() == Some(windows_sys::Win32::Foundation::ERROR_NO_DATA as i32) {
        return true;
    }
    matches!(
        e.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
    )
}

impl Client {
    fn transfer(
        &mut self,
        len: usize,
        mut step: impl FnMut(&mut Stream, usize) -> io::Result<usize>,
    ) -> io::Result<()> {
        let stream = self.stream.as_mut().ok_or(io::ErrorKind::NotConnected)?;
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut offset = 0;
        while offset < len {
            if self.session.strong_count() == 0 || Instant::now() >= deadline {
                return Err(io::ErrorKind::TimedOut.into());
            }
            match step(stream, offset) {
                // Wine can report an empty PIPE_NOWAIT read as zero bytes.
                // Give it the same bounded wait as ERROR_NO_DATA.
                #[cfg(windows)]
                Ok(0) => thread::sleep(Duration::from_millis(10)),
                #[cfg(unix)]
                Ok(0) => return Err(io::ErrorKind::BrokenPipe.into()),
                Ok(n) => offset += n,
                Err(e) if retry(&e) => thread::sleep(Duration::from_millis(10)),
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }
}

impl DiscordIpc for Client {
    fn get_client_id(&self) -> &str {
        &self.id
    }

    fn connect_ipc(&mut self) -> Result<(), Error> {
        self.stream = Some((self.open)().map_err(|_| Error::IPCConnectionFailed)?);
        Ok(())
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.transfer(bytes.len(), |s, i| s.write(&bytes[i..]))
            .map_err(Error::WriteError)
    }

    fn read(&mut self, bytes: &mut [u8]) -> Result<(), Error> {
        self.transfer(bytes.len(), |s, i| s.read(&mut bytes[i..]))
            .map_err(Error::ReadError)
    }

    fn recv(&mut self) -> Result<(u32, serde_json::Value), Error> {
        // Bound allocations even when a peer sends a corrupt length prefix.
        let mut header = [0; 8];
        self.read(&mut header)?;
        let op = u32::from_le_bytes(header[..4].try_into().unwrap());
        let len = u32::from_le_bytes(header[4..].try_into().unwrap());
        if len > 1024 * 1024 {
            return Err(Error::DecodeHeader);
        }
        let mut body = vec![0; len as usize];
        self.read(&mut body)?;
        Ok((
            op,
            serde_json::from_slice(&body).map_err(|_| Error::JsonParseResponse)?,
        ))
    }

    fn close(&mut self) -> Result<(), Error> {
        self.stream = None;
        Ok(())
    }
}
