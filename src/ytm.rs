//! The ytm-rs remote-control socket.
//!
//! ytm-rs sends one JSON snapshot whenever a client connects and another when
//! something changes. Clients send `{"cmd": "…"}` frames. See `src/remote.rs`
//! in ytm-rs for the protocol.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use log::{debug, info, warn};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;

use crate::app::app;

pub const DEFAULT_URL: &str = "ws://127.0.0.1:26540";
const MAX_SNAPSHOT_MESSAGE: usize = 64 * 1024;
const RETRY_DELAY: Duration = Duration::from_secs(2);
const PING_INTERVAL: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

impl RepeatMode {
    fn from_text(text: &str) -> Self {
        match text {
            "all" => Self::All,
            "one" => Self::One,
            _ => Self::Off,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub cover_url: Option<String>,
    pub playing: bool,
    pub liked: bool,
    pub disliked: bool,
    pub repeat: RepeatMode,
    pub shuffle: bool,
    /// 0.0–1.0.
    pub volume: f32,
    pub position: u64,
    pub duration: u64,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self {
            title: String::new(),
            artist: String::new(),
            album: None,
            cover_url: None,
            playing: false,
            liked: false,
            disliked: false,
            repeat: RepeatMode::Off,
            shuffle: false,
            volume: 1.0,
            position: 0,
            duration: 0,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct WireSnapshot {
    title: String,
    artist: String,
    album: Option<String>,
    cover_url: Option<String>,
    playing: bool,
    liked: bool,
    disliked: bool,
    repeat: String,
    shuffle: bool,
    volume: Option<f32>,
    position: u64,
    duration: u64,
}

impl Snapshot {
    /// Parse a snapshot, ignoring anything that isn't a JSON object.
    pub fn from_json(text: &str) -> Option<Self> {
        let value: serde_json::Value = serde_json::from_str(text).ok()?;
        if !value.is_object() {
            return None;
        }
        let wire: WireSnapshot = serde_json::from_value(value).ok()?;
        Some(Self {
            title: wire.title,
            artist: wire.artist,
            album: wire.album.filter(|value| !value.is_empty()),
            cover_url: wire.cover_url.filter(|value| !value.is_empty()),
            playing: wire.playing,
            liked: wire.liked,
            disliked: wire.disliked,
            repeat: RepeatMode::from_text(&wire.repeat),
            shuffle: wire.shuffle,
            volume: wire
                .volume
                .filter(|v| v.is_finite())
                .unwrap_or(1.0)
                .clamp(0.0, 1.0),
            position: wire.position,
            duration: wire.duration,
        })
    }

    /// Changes to this string reset the track-info marquee.
    pub fn track_key(&self, connected: bool) -> String {
        format!("{}\0{}\0{}", self.title, self.artist, connected)
    }
}

/// A command the ytm-rs remote understands.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Command {
    Toggle,
    Next,
    Prev,
    SetVolume { value: f32 },
    Like,
    Dislike,
    PlayPlaylist { value: String },
    Shuffle,
    Repeat,
}

impl Command {
    pub fn wire(&self) -> String {
        serde_json::to_string(self).expect("a command is always serializable")
    }
}

/// Keep the ytm-rs connection up, forwarding snapshots into the plugin and
/// commands from the deck into ytm-rs.
pub async fn run(url: String, mut commands: mpsc::Receiver<Command>) {
    let mut was_connected = false;
    let mut reported_error = false;

    loop {
        let config = WebSocketConfig::default()
            .max_message_size(Some(MAX_SNAPSHOT_MESSAGE))
            .max_frame_size(Some(MAX_SNAPSHOT_MESSAGE));
        match tokio_tungstenite::connect_async_with_config(&url, Some(config), false).await {
            Ok((socket, _)) => {
                reported_error = false;
                if was_connected {
                    info!("reconnected to ytm-rs at {url}");
                } else {
                    info!("connected to ytm-rs at {url}");
                    was_connected = true;
                }
                app().set_connected(true).await;

                let (mut write, mut read) = socket.split();
                let mut ping = tokio::time::interval(PING_INTERVAL);
                ping.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                ping.tick().await;

                loop {
                    tokio::select! {
                        message = read.next() => {
                            match message {
                                Some(Ok(Message::Text(text))) => {
                                    match Snapshot::from_json(&text) {
                                        Some(snapshot) => app().update_snapshot(snapshot).await,
                                        None => debug!("ignored an unreadable snapshot"),
                                    }
                                }
                                Some(Ok(Message::Close(_))) | None => break,
                                Some(Err(error)) => {
                                    debug!("ytm-rs socket: {error}");
                                    break;
                                }
                                _ => {}
                            }
                        }
                        command = commands.recv() => {
                            let Some(command) = command else {
                                app().set_disconnected().await;
                                return;
                            };
                            if write
                                .send(Message::Text(command.wire().into()))
                                .await
                                .is_err()
                            {
                                break;
                            }
                        }
                        _ = ping.tick() => {
                            if write.send(Message::Ping(Vec::new().into())).await.is_err() {
                                break;
                            }
                        }
                    }
                }

                // Mark disconnected before draining so new commands are rejected first.
                app().set_disconnected().await;
                while commands.try_recv().is_ok() {}
                if was_connected {
                    warn!("ytm-rs closed the connection; retrying");
                }
            }
            Err(error) => {
                if !reported_error {
                    debug!("waiting for ytm-rs at {url}: {error}");
                    reported_error = true;
                }
            }
        }

        tokio::time::sleep(RETRY_DELAY).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_snapshot_is_normalized() {
        let snapshot = Snapshot::from_json(
            r#"{
                "title": "Song",
                "artist": "Artist",
                "album": "",
                "cover_url": "",
                "playing": true,
                "liked": true,
                "disliked": false,
                "repeat": "one",
                "shuffle": true,
                "volume": 3.5,
                "position": 12,
                "duration": 200
            }"#,
        )
        .unwrap();

        assert_eq!(snapshot.title, "Song");
        assert_eq!(snapshot.album, None);
        assert_eq!(snapshot.cover_url, None);
        assert!(snapshot.playing);
        assert!(snapshot.liked);
        assert_eq!(snapshot.repeat, RepeatMode::One);
        assert_eq!(snapshot.volume, 1.0);
        assert_eq!(snapshot.position, 12);
        assert_eq!(snapshot.duration, 200);
    }

    #[test]
    fn missing_fields_take_their_defaults() {
        let snapshot = Snapshot::from_json(r#"{"title":"Only a title"}"#).unwrap();
        assert_eq!(snapshot.title, "Only a title");
        assert_eq!(snapshot.artist, "");
        assert_eq!(snapshot.volume, 1.0);
        assert_eq!(snapshot.repeat, RepeatMode::Off);
    }

    #[test]
    fn a_non_object_snapshot_is_ignored() {
        assert!(Snapshot::from_json("[]").is_none());
        assert!(Snapshot::from_json("not json").is_none());
    }

    #[test]
    fn commands_match_the_remote_protocol() {
        assert_eq!(Command::Toggle.wire(), r#"{"cmd":"toggle"}"#);
        assert_eq!(Command::Next.wire(), r#"{"cmd":"next"}"#);
        assert_eq!(Command::Prev.wire(), r#"{"cmd":"prev"}"#);
        assert_eq!(Command::Like.wire(), r#"{"cmd":"like"}"#);
        assert_eq!(Command::Dislike.wire(), r#"{"cmd":"dislike"}"#);
        assert_eq!(Command::Shuffle.wire(), r#"{"cmd":"shuffle"}"#);
        assert_eq!(Command::Repeat.wire(), r#"{"cmd":"repeat"}"#);
        assert_eq!(
            Command::SetVolume { value: 0.25 }.wire(),
            r#"{"cmd":"set_volume","value":0.25}"#
        );
        assert_eq!(
            Command::PlayPlaylist {
                value: "PL123".into()
            }
            .wire(),
            r#"{"cmd":"play_playlist","value":"PL123"}"#
        );
    }
}
