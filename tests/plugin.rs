//! End-to-end test against the real plugin binary, a fake OpenAction host and
//! a fake ytm-rs remote.

use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

const TIMEOUT: Duration = Duration::from_secs(8);

/// Every message the plugin sends, so a test can wait for one without caring
/// which order the host and ytm-rs snapshots arrive in.
struct Log {
    entries: Vec<(Value, bool)>,
}

struct Peer {
    tx: mpsc::UnboundedSender<Value>,
    arrived: mpsc::UnboundedReceiver<()>,
    log: Arc<Mutex<Log>>,
}

async fn accept_peer(listener: TcpListener, initial: Option<Value>) -> Peer {
    let (stream, _) = listener.accept().await.expect("a client connects");
    let socket = tokio_tungstenite::accept_async(stream)
        .await
        .expect("the WebSocket handshake succeeds");
    let (mut write, mut read) = socket.split();
    let (to_plugin, mut to_plugin_rx) = mpsc::unbounded_channel::<Value>();
    let (arrived, arrived_rx) = mpsc::unbounded_channel::<()>();
    let log = Arc::new(Mutex::new(Log {
        entries: Vec::new(),
    }));
    let reader_log = Arc::clone(&log);

    if let Some(value) = initial {
        write
            .send(Message::Text(value.to_string().into()))
            .await
            .expect("the first snapshot is sent");
    }

    tokio::spawn(async move {
        loop {
            tokio::select! {
                message = read.next() => {
                    match message {
                        Some(Ok(Message::Text(text))) => {
                            let value: Value = serde_json::from_str(&text).expect("JSON from the plugin");
                            reader_log
                                .lock()
                                .expect("the log lock is never poisoned")
                                .entries
                                .push((value, false));
                            let _ = arrived.send(());
                        }
                        Some(Ok(Message::Close(_))) | None => break,
                        Some(Err(_)) => break,
                        _ => {}
                    }
                }
                outgoing = to_plugin_rx.recv() => {
                    match outgoing {
                        Some(value) => {
                            if write.send(Message::Text(value.to_string().into())).await.is_err() {
                                break;
                            }
                        }
                        None => break,
                    }
                }
            }
        }
    });

    Peer {
        tx: to_plugin,
        arrived: arrived_rx,
        log,
    }
}

async fn next_matching(peer: &mut Peer, label: &str, matches: impl Fn(&Value) -> bool) -> Value {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        {
            let mut log = peer.log.lock().expect("the log lock is never poisoned");
            for (value, consumed) in &mut log.entries {
                if !*consumed && matches(value) {
                    *consumed = true;
                    return value.clone();
                }
            }
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        tokio::time::timeout(remaining, peer.arrived.recv())
            .await
            .unwrap_or_else(|_| panic!("timed out waiting for {label}"))
            .unwrap_or_else(|| panic!("the connection closed while waiting for {label}"));
    }
}

fn send(peer: &Peer, value: Value) {
    peer.tx.send(value).expect("the fake peer is still open");
}

fn appear(action: &str, context: &str, controller: &str, settings: Value) -> Value {
    json!({
        "event": "willAppear",
        "action": action,
        "context": context,
        "device": "deck",
        "payload": {
            "settings": settings,
            "coordinates": { "row": 0, "column": 0 },
            "controller": controller,
            "state": 0,
            "isInMultiAction": false
        }
    })
}

fn key(action: &str, context: &str) -> Value {
    key_with(action, context, json!({}))
}

fn key_with(action: &str, context: &str, settings: Value) -> Value {
    json!({
        "event": "keyDown",
        "action": action,
        "context": context,
        "device": "deck",
        "payload": {
            "settings": settings,
            "coordinates": { "row": 0, "column": 0 },
            "controller": "Keypad",
            "state": 0,
            "isInMultiAction": false
        }
    })
}

fn dial_rotate(action: &str, context: &str, ticks: i16) -> Value {
    dial_rotate_with(action, context, ticks, json!({}))
}

fn dial_rotate_with(action: &str, context: &str, ticks: i16, settings: Value) -> Value {
    json!({
        "event": "dialRotate",
        "action": action,
        "context": context,
        "device": "deck",
        "payload": {
            "settings": settings,
            "coordinates": { "row": 0, "column": 0 },
            "ticks": ticks,
            "pressed": false
        }
    })
}

fn dial_down(action: &str, context: &str) -> Value {
    json!({
        "event": "dialDown",
        "action": action,
        "context": context,
        "device": "deck",
        "payload": {
            "controller": "Encoder",
            "settings": {},
            "coordinates": { "row": 0, "column": 0 }
        }
    })
}

fn touch_tap(action: &str, context: &str, hold: bool) -> Value {
    json!({
        "event": "touchTap",
        "action": action,
        "context": context,
        "device": "deck",
        "payload": {
            "controller": "Encoder",
            "settings": {},
            "coordinates": { "row": 0, "column": 0 },
            "tapPos": [10, 20],
            "hold": hold
        }
    })
}

fn track_snapshot(volume: f64, playing: bool) -> Value {
    json!({
        "title": "Song",
        "artist": "Artist",
        "album": null,
        "cover_url": null,
        "playing": playing,
        "liked": false,
        "disliked": false,
        "repeat": "all",
        "shuffle": true,
        "volume": volume,
        "position": 30,
        "duration": 120
    })
}

struct ChildGuard(std::process::Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_plugin_drives_ytm_rs_through_the_openaction_protocol() {
    let ytm_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let ytm_address = ytm_listener.local_addr().unwrap();
    let host_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host_port = host_listener.local_addr().unwrap().port();

    let initial = track_snapshot(0.5, true);

    let ytm_task = tokio::spawn(accept_peer(ytm_listener, Some(initial)));
    let host_task = tokio::spawn(accept_peer(host_listener, None));

    let child = Command::new(env!("CARGO_BIN_EXE_ytm-rs-streamdeck"))
        .args([
            "-port",
            &host_port.to_string(),
            "-pluginUUID",
            "com.theblackmini.ytmrs",
            "-registerEvent",
            "registerPlugin",
            "-info",
            r#"{"devices":[]}"#,
        ])
        .env("YTM_RS_REMOTE_URL", format!("ws://{ytm_address}"))
        .env("RUST_LOG", "debug")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the plugin binary starts");
    let _child = ChildGuard(child);

    let mut host = host_task.await.unwrap();
    let mut ytm = ytm_task.await.unwrap();

    let register = next_matching(&mut host, "registerPlugin", |value| {
        value["event"] == "registerPlugin"
    })
    .await;
    assert_eq!(register["uuid"], "com.theblackmini.ytmrs");

    let actions = [
        (
            "com.theblackmini.ytmrs.play-pause",
            "play",
            "Keypad",
            json!({}),
        ),
        ("com.theblackmini.ytmrs.next", "next", "Keypad", json!({})),
        (
            "com.theblackmini.ytmrs.previous",
            "previous",
            "Keypad",
            json!({}),
        ),
        ("com.theblackmini.ytmrs.like", "like", "Keypad", json!({})),
        (
            "com.theblackmini.ytmrs.dislike",
            "dislike",
            "Keypad",
            json!({}),
        ),
        ("com.theblackmini.ytmrs.mute", "mute", "Keypad", json!({})),
        (
            "com.theblackmini.ytmrs.volume-up",
            "volume",
            "Keypad",
            json!({"volumeStep": 10}),
        ),
        (
            "com.theblackmini.ytmrs.volume-up",
            "volume-dial",
            "Encoder",
            json!({"encoderVolumeStep": 25}),
        ),
        (
            "com.theblackmini.ytmrs.track-info",
            "track",
            "Keypad",
            json!({}),
        ),
        (
            "com.theblackmini.ytmrs.play-playlist",
            "playlist",
            "Keypad",
            json!({"playlist": "https://music.youtube.com/playlist?list=PL_TEST"}),
        ),
        (
            "com.theblackmini.ytmrs.shuffle",
            "shuffle",
            "Keypad",
            json!({}),
        ),
        (
            "com.theblackmini.ytmrs.repeat",
            "repeat",
            "Keypad",
            json!({}),
        ),
        (
            "com.theblackmini.ytmrs.encoder",
            "encoder",
            "Encoder",
            json!({"encoderVolumeStep": 25}),
        ),
    ];
    for (action, context, controller, settings) in actions {
        send(&host, appear(action, context, controller, settings));
    }

    // A key with two states reports the current one.
    next_matching(&mut host, "play/pause state", |value| {
        value["event"] == "setState" && value["context"] == "play" && value["payload"]["state"] == 1
    })
    .await;
    next_matching(&mut host, "shuffle state", |value| {
        value["event"] == "setState"
            && value["context"] == "shuffle"
            && value["payload"]["state"] == 1
    })
    .await;
    next_matching(&mut host, "repeat state", |value| {
        value["event"] == "setState"
            && value["context"] == "repeat"
            && value["payload"]["state"] == 1
    })
    .await;

    // Track Info displays the song and the placeholder until a cover arrives.
    next_matching(&mut host, "track title", |value| {
        value["event"] == "setTitle"
            && value["context"] == "track"
            && value["payload"]["title"] == "Song\nArtist"
    })
    .await;
    next_matching(&mut host, "track placeholder", |value| {
        value["event"] == "setImage"
            && value["context"] == "track"
            && value["payload"]["image"] == "assets/track"
    })
    .await;

    // A dial shows the cover area, the song, the state and progress.
    let feedback = next_matching(&mut host, "dial feedback", |value| {
        value["event"] == "setFeedback"
            && value["context"] == "encoder"
            && value["payload"]["title"] == "Song"
    })
    .await;
    assert_eq!(feedback["payload"]["title"], "Song");
    assert_eq!(feedback["payload"]["artist"], "Artist");
    assert_eq!(feedback["payload"]["state"], "Playing");
    assert_eq!(feedback["payload"]["progress"]["value"], 25);
    assert!(
        feedback["payload"]["progress"]["enabled"]
            .as_bool()
            .unwrap()
    );

    // A Volume dial shows the level instead of the song.
    let volume_feedback = next_matching(&mut host, "volume feedback", |value| {
        value["event"] == "setFeedback"
            && value["context"] == "volume-dial"
            && value["payload"]["artist"] == "50%"
    })
    .await;
    assert_eq!(volume_feedback["payload"]["title"], "Volume");
    assert_eq!(volume_feedback["payload"]["artist"], "50%");
    assert_eq!(volume_feedback["payload"]["state"], "Rotate to change");
    assert_eq!(volume_feedback["payload"]["progress"]["value"], 50);

    // Key commands reach ytm-rs.
    let keys = [
        ("play", "toggle"),
        ("next", "next"),
        ("previous", "prev"),
        ("like", "like"),
        ("dislike", "dislike"),
        ("shuffle", "shuffle"),
        ("repeat", "repeat"),
    ];
    for (context, command) in keys {
        let action = match context {
            "play" => "com.theblackmini.ytmrs.play-pause",
            "next" => "com.theblackmini.ytmrs.next",
            "previous" => "com.theblackmini.ytmrs.previous",
            "like" => "com.theblackmini.ytmrs.like",
            "dislike" => "com.theblackmini.ytmrs.dislike",
            "shuffle" => "com.theblackmini.ytmrs.shuffle",
            "repeat" => "com.theblackmini.ytmrs.repeat",
            _ => unreachable!(),
        };
        send(&host, key(action, context));
        let received = next_matching(&mut ytm, command, |value| value["cmd"] == command).await;
        assert_eq!(received["cmd"], command);
    }

    // Unconfigured Play Playlist alerts on the key instead of sending anything.
    send(
        &host,
        key("com.theblackmini.ytmrs.play-playlist", "playlist"),
    );
    next_matching(&mut host, "empty playlist alert", |value| {
        value["event"] == "showAlert" && value["context"] == "playlist"
    })
    .await;

    send(
        &host,
        key_with(
            "com.theblackmini.ytmrs.play-playlist",
            "playlist",
            json!({"playlist": "https://music.youtube.com/playlist?list=PL_TEST"}),
        ),
    );
    let playlist = next_matching(&mut ytm, "playlist", |value| {
        value["cmd"] == "play_playlist"
    })
    .await;
    assert_eq!(playlist["value"], "PL_TEST");

    // The Volume key uses its own 10% step.
    send(
        &host,
        key_with(
            "com.theblackmini.ytmrs.volume-up",
            "volume",
            json!({"volumeStep": 10}),
        ),
    );
    let louder = next_matching(&mut ytm, "volume up", |value| value["cmd"] == "set_volume").await;
    assert_eq!(louder["value"], 0.6);

    // Mute remembers the level and puts it back.
    send(&host, key("com.theblackmini.ytmrs.mute", "mute"));
    let muted = next_matching(&mut ytm, "mute", |value| value["cmd"] == "set_volume").await;
    assert_eq!(muted["value"], 0.0);

    // ytm-rs reports the new level; the plugin reads it back from a snapshot.
    send(&ytm, track_snapshot(0.0, true));
    next_matching(&mut host, "muted feedback", |value| {
        value["event"] == "setFeedback"
            && value["context"] == "volume-dial"
            && value["payload"]["state"] == "Muted"
    })
    .await;

    send(&host, key("com.theblackmini.ytmrs.mute", "mute"));
    let restored = next_matching(&mut ytm, "unmute", |value| value["cmd"] == "set_volume").await;
    assert_eq!(restored["value"], 0.5);

    send(&ytm, track_snapshot(0.5, true));
    next_matching(&mut host, "restored feedback", |value| {
        value["event"] == "setFeedback"
            && value["context"] == "volume-dial"
            && value["payload"]["artist"] == "50%"
    })
    .await;

    // A dial skips one song per gesture, regardless of tick count.
    send(
        &host,
        dial_rotate("com.theblackmini.ytmrs.encoder", "encoder", 3),
    );
    next_matching(&mut ytm, "dial next", |value| value["cmd"] == "next").await;
    send(
        &host,
        dial_rotate("com.theblackmini.ytmrs.encoder", "encoder", -3),
    );
    next_matching(&mut ytm, "dial previous", |value| value["cmd"] == "prev").await;
    send(
        &host,
        dial_down("com.theblackmini.ytmrs.encoder", "encoder"),
    );
    next_matching(&mut ytm, "dial play", |value| value["cmd"] == "toggle").await;

    // Tap likes, hold dislikes.
    send(
        &host,
        touch_tap("com.theblackmini.ytmrs.encoder", "encoder", false),
    );
    next_matching(&mut ytm, "tap like", |value| value["cmd"] == "like").await;
    send(
        &host,
        touch_tap("com.theblackmini.ytmrs.encoder", "encoder", true),
    );
    next_matching(&mut ytm, "hold dislike", |value| value["cmd"] == "dislike").await;

    // The dial's 25% step is independent of the key step.
    send(
        &host,
        dial_rotate_with(
            "com.theblackmini.ytmrs.volume-up",
            "volume-dial",
            1,
            json!({"encoderVolumeStep": 25}),
        ),
    );
    let dial_volume = next_matching(&mut ytm, "dial volume", |value| {
        value["cmd"] == "set_volume"
    })
    .await;
    assert_eq!(dial_volume["value"], 0.75);

    // Encoder Volume mode: rotate adjusts volume, push mutes.
    send(
        &host,
        appear(
            "com.theblackmini.ytmrs.encoder",
            "encoder-vol",
            "Encoder",
            json!({"encoderMode": "volume", "encoderVolumeStep": 25}),
        ),
    );
    send(
        &host,
        dial_rotate_with(
            "com.theblackmini.ytmrs.encoder",
            "encoder-vol",
            1,
            json!({"encoderMode": "volume", "encoderVolumeStep": 25}),
        ),
    );
    let vol_rotate = next_matching(&mut ytm, "encoder vol rotate", |value| {
        value["cmd"] == "set_volume"
    })
    .await;
    assert_eq!(vol_rotate["value"], 0.75);
    send(
        &host,
        dial_down("com.theblackmini.ytmrs.encoder", "encoder-vol"),
    );
    next_matching(&mut ytm, "encoder vol mute", |value| {
        value["cmd"] == "set_volume" && value["value"] == 0.0
    })
    .await;

    // Encoder Custom mode: user-mapped gestures.
    send(
        &host,
        appear(
            "com.theblackmini.ytmrs.encoder",
            "encoder-custom",
            "Encoder",
            json!({
                "encoderMode": "custom",
                "encoderCustom": {
                    "rotateCw": "volumeUp",
                    "rotateCcw": "volumeDown",
                    "push": "playPause",
                    "tap": "mute",
                    "hold": "mute"
                },
                "encoderVolumeStep": 10
            }),
        ),
    );
    send(
        &host,
        dial_rotate_with(
            "com.theblackmini.ytmrs.encoder",
            "encoder-custom",
            1,
            json!({
                "encoderMode": "custom",
                "encoderCustom": {
                    "rotateCw": "volumeUp",
                    "rotateCcw": "volumeDown",
                    "push": "playPause",
                    "tap": "mute",
                    "hold": "mute"
                },
                "encoderVolumeStep": 10
            }),
        ),
    );
    let custom_rotate = next_matching(&mut ytm, "encoder custom rotate", |value| {
        value["cmd"] == "set_volume"
    })
    .await;
    assert_eq!(custom_rotate["value"], 0.6);
    send(
        &host,
        dial_rotate_with(
            "com.theblackmini.ytmrs.encoder",
            "encoder-custom",
            -1,
            json!({
                "encoderMode": "custom",
                "encoderCustom": {
                    "rotateCw": "volumeUp",
                    "rotateCcw": "volumeDown",
                    "push": "playPause",
                    "tap": "mute",
                    "hold": "mute"
                },
                "encoderVolumeStep": 10
            }),
        ),
    );
    let custom_ccw = next_matching(&mut ytm, "encoder custom CCW", |value| {
        value["cmd"] == "set_volume" && value["value"] == 0.4
    })
    .await;
    assert_eq!(custom_ccw["value"], 0.4);
    send(
        &host,
        dial_down("com.theblackmini.ytmrs.encoder", "encoder-custom"),
    );
    next_matching(&mut ytm, "encoder custom push", |value| {
        value["cmd"] == "toggle"
    })
    .await;
    send(
        &host,
        touch_tap("com.theblackmini.ytmrs.encoder", "encoder-custom", false),
    );
    next_matching(&mut ytm, "encoder custom tap", |value| {
        value["cmd"] == "set_volume" && value["value"] == 0.0
    })
    .await;
    // Touch mute remembers the volume so unmuting restores 0.5 rather than 0.6.
    send(&ytm, track_snapshot(0.0, true));
    next_matching(&mut host, "custom touch muted feedback", |value| {
        value["event"] == "setFeedback"
            && value["context"] == "volume-dial"
            && value["payload"]["state"] == "Muted"
    })
    .await;
    send(
        &host,
        touch_tap("com.theblackmini.ytmrs.encoder", "encoder-custom", true),
    );
    let custom_unmute = next_matching(&mut ytm, "encoder custom hold unmute", |value| {
        value["cmd"] == "set_volume"
    })
    .await;
    assert_eq!(custom_unmute["value"], 0.5);
    send(&ytm, track_snapshot(0.5, true));
    next_matching(&mut host, "custom touch restored feedback", |value| {
        value["event"] == "setFeedback"
            && value["context"] == "volume-dial"
            && value["payload"]["artist"] == "50%"
    })
    .await;

    // Changing encoder mode via didReceiveSettings updates the feedback layout.
    send(
        &host,
        json!({
            "event": "didReceiveSettings",
            "action": "com.theblackmini.ytmrs.encoder",
            "context": "encoder-custom",
            "device": "deck",
            "payload": {
                "controller": "Encoder",
                "settings": { "encoderMode": "volume" },
                "coordinates": { "row": 0, "column": 0 },
                "isInMultiAction": false
            }
        }),
    );
    next_matching(&mut host, "updated layout", |value| {
        value["event"] == "setFeedbackLayout"
            && value["context"] == "encoder-custom"
            && value["payload"]["layout"] == "layout/volume.json"
    })
    .await;

    // Property inspector status comes back with the live song.
    send(
        &host,
        json!({
            "event": "propertyInspectorDidAppear",
            "action": "com.theblackmini.ytmrs.play-pause",
            "context": "play",
            "device": "deck"
        }),
    );
    let status = next_matching(&mut host, "inspector status", |value| {
        value["event"] == "sendToPropertyInspector"
            && value["context"] == "play"
            && value["payload"]["title"] == "Song"
    })
    .await;
    assert_eq!(status["payload"]["type"], "status");
    assert_eq!(status["payload"]["connected"], true);
    assert_eq!(status["payload"]["title"], "Song");

    // A new snapshot rerenders every surface.
    send(
        &ytm,
        json!({
            "title": "Another",
            "artist": "Band",
            "album": null,
            "cover_url": null,
            "playing": false,
            "liked": true,
            "disliked": false,
            "repeat": "one",
            "shuffle": false,
            "volume": 0.0,
            "position": 0,
            "duration": 0
        }),
    );
    next_matching(&mut host, "new track title", |value| {
        value["event"] == "setTitle"
            && value["context"] == "track"
            && value["payload"]["title"] == "Another\nBand"
    })
    .await;
    next_matching(&mut host, "new play state", |value| {
        value["event"] == "setState" && value["context"] == "play" && value["payload"]["state"] == 0
    })
    .await;
    next_matching(&mut host, "new repeat state", |value| {
        value["event"] == "setState"
            && value["context"] == "repeat"
            && value["payload"]["state"] == 2
    })
    .await;
    next_matching(&mut host, "new mute state", |value| {
        value["event"] == "setState" && value["context"] == "mute" && value["payload"]["state"] == 1
    })
    .await;
    next_matching(&mut host, "new dial feedback", |value| {
        value["event"] == "setFeedback"
            && value["context"] == "encoder"
            && value["payload"]["title"] == "Another"
    })
    .await;
    next_matching(&mut host, "live inspector status", |value| {
        value["event"] == "sendToPropertyInspector"
            && value["context"] == "play"
            && value["payload"]["title"] == "Another"
    })
    .await;
}
