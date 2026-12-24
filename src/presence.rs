//! Discord Rich Presence. Opt-in, and all socket I/O stays off the game thread.
use crate::game::View;
use discord_rich_presence::{activity, DiscordIpc, DiscordIpcClient};
use std::{
    sync::mpsc::{self, RecvTimeoutError, Sender},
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
    send: Sender<Status>,
}

impl Presence {
    /// Only the player can enable presence, even in a build made with the ID set.
    pub fn from_env() -> Option<Self> {
        let id = std::env::var("MASAKADO_DISCORD_APP_ID").ok()?;
        let id = id.trim();
        (!id.is_empty()).then(|| Self::start(id.to_owned(), TIMING))
    }

    fn start(id: String, timing: Timing) -> Self {
        let (send, receive) = mpsc::channel::<Status>();
        // Dropping the sender ends the thread; closing the socket clears the
        // activity. Never join it: a stuck Discord must not block quitting.
        thread::spawn(move || {
            let since = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs() as i64);
            let mut client = DiscordIpcClient::new(&id);
            let mut connected = false;
            let mut wanted = Status::default();
            let mut shown = None;
            let mut next = Instant::now();
            loop {
                let wait = next.saturating_duration_since(Instant::now());
                let wait = if wait.is_zero() {
                    timing.interval
                } else {
                    wait
                };
                match receive.recv_timeout(wait) {
                    Ok(status) => wanted = status,
                    Err(RecvTimeoutError::Timeout) => (),
                    Err(RecvTimeoutError::Disconnected) => break,
                }
                if Instant::now() < next
                    || wanted.doing.is_empty()
                    || (shown.as_ref() == Some(&wanted) && next.elapsed() < timing.refresh)
                {
                    continue;
                }
                if !connected {
                    connected = client.connect().is_ok();
                }
                if connected && publish(&mut client, &wanted, since) {
                    shown = Some(wanted.clone());
                    next = Instant::now() + timing.interval;
                } else {
                    if connected {
                        let _ = client.close();
                    }
                    connected = false;
                    shown = None;
                    next = Instant::now() + timing.retry;
                }
            }
        });
        Self {
            status: Status::default(),
            send,
        }
    }

    /// Cheap enough to call every frame.
    pub fn update(&mut self, view: &View) {
        let next = self.status.follow(view);
        if next != self.status {
            self.status = next;
            let _ = self.send.send(self.status.clone());
        }
    }
}

fn publish(client: &mut DiscordIpcClient, status: &Status, since: i64) -> bool {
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

    // Stands in for the Discord client on its local socket.
    #[cfg(unix)]
    #[test]
    fn publishes_and_returns_after_a_discord_restart() {
        use std::{
            io::{Read, Write},
            os::unix::net::{UnixListener, UnixStream},
        };
        fn frame(s: &mut UnixStream) -> String {
            let mut head = [0; 8];
            s.read_exact(&mut head).unwrap();
            let mut body = vec![0; u32::from_le_bytes(head[4..].try_into().unwrap()) as usize];
            s.read_exact(&mut body).unwrap();
            String::from_utf8(body).unwrap()
        }
        fn reply(s: &mut UnixStream) {
            s.write_all(&1u32.to_le_bytes()).unwrap();
            s.write_all(&2u32.to_le_bytes()).unwrap();
            s.write_all(b"{}").unwrap();
        }
        let dir = tempfile::tempdir().unwrap();
        let listener = UnixListener::bind(dir.path().join("discord-ipc-0")).unwrap();
        std::env::set_var("XDG_RUNTIME_DIR", dir.path());
        let short = Duration::from_millis(50);
        let presence = Presence::start(
            "123".into(),
            Timing {
                interval: short,
                retry: short,
                refresh: short,
            },
        );
        presence
            .send
            .send(Status {
                doing: "Exploring",
                area: Some("Naraku".into()),
            })
            .unwrap();
        let (mut socket, _) = listener.accept().unwrap();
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
        let (mut socket, _) = listener.accept().unwrap();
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
        let (mut socket, _) = listener.accept().unwrap();
        assert!(frame(&mut socket).contains("123"));
    }
}
