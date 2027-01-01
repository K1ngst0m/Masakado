//! Discord Rich Presence. Opt-in, and all socket I/O stays off the game thread.
mod ipc;
use crate::game::View;
use discord_rich_presence::{activity, DiscordIpc};
use std::{
    sync::{
        mpsc::{self, RecvTimeoutError, SyncSender},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// Discord limits how often an activity may change.
const INTERVAL: Duration = Duration::from_secs(5);
/// How often to look for Discord when it isn't reachable.
const RETRY: Duration = Duration::from_secs(15);
/// Resend an unchanged status this often, to notice that Discord restarted.
const REFRESH: Duration = Duration::from_secs(30);

#[derive(Clone, Copy)]
struct Timing {
    interval: Duration,
    retry: Duration,
    refresh: Duration,
}

const TIMING: Timing = Timing {
    interval: INTERVAL,
    retry: RETRY,
    refresh: REFRESH,
};

#[derive(Clone, Debug, Default, PartialEq)]
struct Status {
    doing: &'static str,
    area: Option<String>,
}

impl Status {
    /// The title takes some twenty seconds to come.
    fn starting() -> Self {
        Self {
            doing: "Starting up",
            area: None,
        }
    }

    /// Menus, dialogue and transitions keep the previous status.
    fn follow(&self, view: &View) -> Self {
        let mut next = self.clone();
        match view {
            View::Title { .. } => {
                next.doing = "At the title screen";
                next.area = None;
            }
            // The highlighted destination is a preview, not our current location.
            View::Town(_) => {
                next.doing = "In town";
                next.area = Some("Eastern Kingdom of Mikado".into());
            }
            View::Field(chart, _) => {
                next.doing = "Exploring";
                next.area = Some(chart.title.clone());
            }
            View::Battle(_) | View::Choice { battle: true, .. } => next.doing = "In battle",
            View::Mido(_) | View::Scan(_) => next.doing = "Fusing demons",
            View::Book(_) => next.doing = "Checking the Compendium",
            View::Shop(_) => next.doing = "Shopping",
            _ => (),
        }
        next
    }
}

pub struct Presence {
    status: Status,
    latest: Arc<Mutex<Status>>,
    wake: SyncSender<()>,
}

impl Presence {
    /// Only the player can enable presence, even in a build made with the ID set.
    pub fn from_env() -> Option<Self> {
        let id = std::env::var("MASAKADO_DISCORD_APP_ID").ok()?;
        let id = id.trim();
        (!id.is_empty()).then(|| {
            let mut presence = Self::start(id.to_owned(), TIMING, ipc::open);
            presence.set(Status::starting());
            presence
        })
    }

    fn start(
        id: String,
        timing: Timing,
        open: impl Fn() -> std::io::Result<ipc::Stream> + Send + 'static,
    ) -> Self {
        // Keep only the most recent status. The game thread never waits for IPC.
        let latest = Arc::new(Mutex::new(Status::default()));
        let (wake, receive) = mpsc::sync_channel(1);
        let mut client = ipc::Client {
            id,
            open: Box::new(open),
            session: Arc::downgrade(&latest),
            stream: None,
        };
        thread::spawn(move || {
            let since = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs() as i64);
            let mut shown = None;
            let mut next = Instant::now();
            loop {
                let wait = next.saturating_duration_since(Instant::now());
                let wait = if wait.is_zero() {
                    timing.interval
                } else {
                    wait
                };
                if let Err(RecvTimeoutError::Disconnected) = receive.recv_timeout(wait) {
                    break;
                }
                if Instant::now() < next {
                    continue;
                }
                // Release the shared state before any I/O so dropping the game
                // session also interrupts a stalled handshake or activity reply.
                let wanted = {
                    let Some(slot) = client.session.upgrade() else {
                        break;
                    };
                    let guard = slot.lock().unwrap();
                    guard.clone()
                };
                if wanted.doing.is_empty()
                    || (shown.as_ref() == Some(&wanted) && next.elapsed() < timing.refresh)
                {
                    continue;
                }
                if (client.stream.is_some() || client.connect().is_ok())
                    && publish(&mut client, &wanted, since)
                {
                    shown = Some(wanted);
                    next = Instant::now() + timing.interval;
                } else {
                    let _ = client.close();
                    shown = None;
                    next = Instant::now() + timing.retry;
                }
            }
        });
        Self {
            status: Status::default(),
            latest,
            wake,
        }
    }

    fn set(&mut self, next: Status) {
        if next != self.status {
            self.status = next;
            self.latest.lock().unwrap().clone_from(&self.status);
            let _ = self.wake.try_send(());
        }
    }

    /// Cheap enough to call every frame.
    pub fn update(&mut self, view: &View) {
        self.set(self.status.follow(view));
    }
}

fn publish(client: &mut ipc::Client, status: &Status, since: i64) -> bool {
    let mut payload = activity::Activity::new()
        .details(status.doing)
        .timestamps(activity::Timestamps::new().start(since));
    // Discord rejects text fields shorter than 2 or longer than 128 characters.
    if let Some(area) = status.area.as_deref().filter(|a| a.chars().count() >= 2) {
        payload = payload.state(area.chars().take(128).collect::<String>());
    }
    if client.set_activity(payload).is_err() {
        return false;
    }
    // A rejection also arrives as a readable reply, marked as an error.
    matches!(client.recv(), Ok((1, reply)) if reply["evt"] != "ERROR")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menus_keep_the_last_status_and_the_title_clears_the_area() {
        let exploring = Status {
            doing: "Exploring",
            area: Some("Naraku".into()),
        };
        assert_eq!(exploring.follow(&View::Hidden), exploring);
        let title = exploring.follow(&View::Title {
            rows: Vec::new(),
            row: 0,
            help: String::new(),
            audio: false,
            levels: None,
        });
        assert_eq!((title.doing, title.area), ("At the title screen", None));
    }

    #[test]
    fn there_is_a_status_until_the_title_is_up() {
        let starting = Status::starting();
        assert!(!starting.doing.is_empty());
        assert_eq!(starting.follow(&View::Hidden), starting);
        assert_eq!(starting.follow(&View::Actions(Vec::new())), starting);
    }

    #[test]
    fn town_replaces_the_title_or_previous_dungeon_without_using_the_cursor() {
        let town = View::Town(crate::town::Town {
            area: 0,
            rows: vec!["The Cathedral".into()],
            row: 0,
            image: None,
            help: Default::default(),
            keys: vec![],
        });
        for old in [
            Status {
                doing: "At the title screen",
                area: None,
            },
            Status {
                doing: "Exploring",
                area: Some("Naraku".into()),
            },
        ] {
            let new = old.follow(&town);
            assert_eq!(new.doing, "In town");
            assert_eq!(new.area.as_deref(), Some("Eastern Kingdom of Mikado"));
        }
    }

    #[cfg(unix)]
    #[test]
    fn restarting_closes_the_old_connection_even_if_discord_stops_replying() {
        use std::{io::Read, os::unix::net::UnixStream};
        for stall_after_handshake in [false, true] {
            let (client, mut server) = UnixStream::pair().unwrap();
            client.set_nonblocking(true).unwrap();
            server
                .set_read_timeout(Some(Duration::from_secs(1)))
                .unwrap();
            let mut presence = Presence::start("123".into(), TIMING, move || client.try_clone());
            presence.set(Status {
                doing: "In battle",
                area: None,
            });
            assert!(frame(&mut server).contains("123"));
            if stall_after_handshake {
                reply(&mut server);
                assert!(frame(&mut server).contains("In battle"));
            }
            drop(presence);
            assert_eq!(server.read(&mut [0]).unwrap(), 0);
        }
    }

    #[cfg(unix)]
    fn accept(listener: &std::os::unix::net::UnixListener) -> std::os::unix::net::UnixStream {
        listener.set_nonblocking(true).unwrap();
        let start = Instant::now();
        loop {
            match listener.accept() {
                Ok((stream, _)) => {
                    stream
                        .set_read_timeout(Some(Duration::from_secs(4)))
                        .unwrap();
                    return stream;
                }
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        && start.elapsed() < Duration::from_secs(4) =>
                {
                    thread::sleep(Duration::from_millis(5))
                }
                Err(e) => panic!("waiting for presence worker: {e}"),
            }
        }
    }

    #[cfg(unix)]
    fn frame(s: &mut std::os::unix::net::UnixStream) -> String {
        use std::io::Read;
        let mut head = [0; 8];
        s.read_exact(&mut head).unwrap();
        let mut body = vec![0; u32::from_le_bytes(head[4..].try_into().unwrap()) as usize];
        s.read_exact(&mut body).unwrap();
        String::from_utf8(body).unwrap()
    }
    #[cfg(unix)]
    fn reply(s: &mut std::os::unix::net::UnixStream) {
        use std::io::Write;
        s.write_all(&1u32.to_le_bytes()).unwrap();
        s.write_all(&2u32.to_le_bytes()).unwrap();
        s.write_all(b"{}").unwrap();
    }

    // Stands in for the Discord client on its local socket.
    #[cfg(unix)]
    #[test]
    fn publishes_and_returns_after_a_discord_restart() {
        use std::{
            io::Write,
            os::unix::net::{UnixListener, UnixStream},
        };
        let dir = tempfile::tempdir().unwrap();
        let listener = UnixListener::bind(dir.path().join("discord-ipc-0")).unwrap();
        let path = dir.path().join("discord-ipc-0");
        let short = Duration::from_millis(50);
        let mut presence = Presence::start(
            "123".into(),
            Timing {
                interval: short,
                retry: short,
                refresh: short,
            },
            move || {
                let s = UnixStream::connect(&path)?;
                s.set_nonblocking(true)?;
                Ok(s)
            },
        );
        presence.set(Status {
            doing: "Exploring",
            area: Some("Naraku".into()),
        });
        let mut socket = accept(&listener);
        assert!(frame(&mut socket).contains("123"));
        reply(&mut socket);
        let sent = frame(&mut socket);
        reply(&mut socket);
        assert!(sent.contains("SET_ACTIVITY"), "{sent}");
        assert!(
            sent.contains("Exploring") && sent.contains("Naraku"),
            "{sent}"
        );

        // Discord restarts while the status stays the same.
        drop(socket);
        let mut socket = accept(&listener);
        assert!(frame(&mut socket).contains("123"));
        reply(&mut socket);
        let again = frame(&mut socket);
        reply(&mut socket);
        assert!(again.contains("Naraku"), "{again}");

        // A rejected activity is not a success: reconnect and send it again.
        frame(&mut socket);
        let error = br#"{"evt":"ERROR"}"#;
        socket.write_all(&1u32.to_le_bytes()).unwrap();
        socket
            .write_all(&(error.len() as u32).to_le_bytes())
            .unwrap();
        socket.write_all(error).unwrap();
        let mut socket = accept(&listener);
        assert!(frame(&mut socket).contains("123"));
    }
}
