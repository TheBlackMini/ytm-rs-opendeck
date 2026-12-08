//! Action behaviour and touch-screen layout values, kept separate from the
//! OpenAction socket so they can be tested without a deck.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use url::Url;

use crate::ytm::{Command, Snapshot};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionKind {
    PlayPause,
    Next,
    Previous,
    Like,
    Dislike,
    Mute,
    VolumeUp,
    VolumeDown,
    TrackInfo,
    PlayPlaylist,
    Shuffle,
    Repeat,
    Encoder,
}

impl ActionKind {
    pub const ALL: [Self; 13] = [
        Self::PlayPause,
        Self::Next,
        Self::Previous,
        Self::Like,
        Self::Dislike,
        Self::Mute,
        Self::VolumeUp,
        Self::VolumeDown,
        Self::TrackInfo,
        Self::PlayPlaylist,
        Self::Shuffle,
        Self::Repeat,
        Self::Encoder,
    ];

    pub const fn uuid(self) -> &'static str {
        match self {
            Self::PlayPause => "com.theblackmini.ytmrs.play-pause",
            Self::Next => "com.theblackmini.ytmrs.next",
            Self::Previous => "com.theblackmini.ytmrs.previous",
            Self::Like => "com.theblackmini.ytmrs.like",
            Self::Dislike => "com.theblackmini.ytmrs.dislike",
            Self::Mute => "com.theblackmini.ytmrs.mute",
            Self::VolumeUp => "com.theblackmini.ytmrs.volume-up",
            Self::VolumeDown => "com.theblackmini.ytmrs.volume-down",
            Self::TrackInfo => "com.theblackmini.ytmrs.track-info",
            Self::PlayPlaylist => "com.theblackmini.ytmrs.play-playlist",
            Self::Shuffle => "com.theblackmini.ytmrs.shuffle",
            Self::Repeat => "com.theblackmini.ytmrs.repeat",
            Self::Encoder => "com.theblackmini.ytmrs.encoder",
        }
    }

    pub fn from_uuid(uuid: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.uuid() == uuid)
    }

    pub fn supports_encoder(self) -> bool {
        matches!(
            self,
            Self::Encoder | Self::PlayPause | Self::VolumeUp | Self::VolumeDown
        )
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::PlayPause => "play-pause",
            Self::Next => "next",
            Self::Previous => "previous",
            Self::Like => "like",
            Self::Dislike => "dislike",
            Self::Mute => "mute",
            Self::VolumeUp => "volume-up",
            Self::VolumeDown => "volume-down",
            Self::TrackInfo => "track-info",
            Self::PlayPlaylist => "play-playlist",
            Self::Shuffle => "shuffle",
            Self::Repeat => "repeat",
            Self::Encoder => "encoder",
        }
    }
}

/// What the Encoder Control does out of the box.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum EncoderMode {
    #[default]
    Songs,
    Volume,
    Custom,
}

/// An action that a Custom encoder gesture can send.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum EncoderFunction {
    #[default]
    None,
    PlayPause,
    Next,
    Previous,
    Like,
    Dislike,
    Mute,
    VolumeUp,
    VolumeDown,
    Shuffle,
    Repeat,
}

/// The Custom mode mapping. These defaults match Songs mode, so switching to
/// Custom starts from a useful layout rather than doing nothing.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct EncoderCustom {
    #[serde(alias = "rotateCW")]
    pub rotate_cw: EncoderFunction,
    #[serde(alias = "rotateCCW")]
    pub rotate_ccw: EncoderFunction,
    pub push: EncoderFunction,
    pub tap: EncoderFunction,
    pub hold: EncoderFunction,
}

impl Default for EncoderCustom {
    fn default() -> Self {
        Self {
            rotate_cw: EncoderFunction::Next,
            rotate_ccw: EncoderFunction::Previous,
            push: EncoderFunction::PlayPause,
            tap: EncoderFunction::Like,
            hold: EncoderFunction::Dislike,
        }
    }
}

/// Which kind of information the touch screen shows.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum EncoderScreen {
    /// Follow the mode: Volume mode shows the level, everything else the song.
    #[default]
    Auto,
    /// Cover, title, artist, state and progress.
    Track,
    /// Title, artist, state and progress without the cover.
    Compact,
    /// Level and a volume bar instead of the song.
    Volume,
}

/// Per-instance settings written by the property inspector.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    #[serde(deserialize_with = "optional_number")]
    pub volume_step: Option<f64>,
    #[serde(deserialize_with = "optional_number")]
    pub encoder_volume_step: Option<f64>,
    pub playlist: Option<String>,
    #[serde(default)]
    pub encoder_mode: EncoderMode,
    #[serde(default)]
    pub encoder_custom: EncoderCustom,
    #[serde(default)]
    pub encoder_screen: EncoderScreen,
}

fn optional_number<'de, D>(deserializer: D) -> Result<Option<f64>, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    Ok(match value {
        None | Some(serde_json::Value::Null) => None,
        Some(serde_json::Value::Number(number)) => number.as_f64(),
        Some(serde_json::Value::String(text)) => text.trim().parse().ok(),
        _ => None,
    })
}

pub fn volume_step(settings: &Settings) -> f64 {
    settings
        .volume_step
        .filter(|value| value.is_finite() && *value > 0.0)
        .map(|value| (value / 100.0).min(0.5))
        .unwrap_or(0.05)
}

pub fn encoder_volume_step(settings: &Settings) -> f64 {
    settings
        .encoder_volume_step
        .filter(|value| value.is_finite() && *value > 0.0)
        .map(|value| (value / 100.0).min(0.5))
        .unwrap_or(0.02)
}

/// A playlist link, or just its ID. ytm-rs turns an ID into a request.
pub fn playlist_target(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    if let Ok(url) = Url::parse(raw) {
        if let Some((_, value)) = url.query_pairs().find(|(key, _)| key == "list") {
            let value = value.trim();
            if !value.is_empty() {
                return Some(value.to_owned());
            }
        }
        // A link without a list is not a playlist ID.
        if matches!(url.scheme(), "http" | "https") {
            return None;
        }
    }
    Some(raw.to_owned())
}

#[derive(Clone, Debug, PartialEq)]
pub struct KeyOutcome {
    pub command: Option<Command>,
    pub remembered_volume: Option<f32>,
}

impl KeyOutcome {
    fn command(command: Command) -> Self {
        Self {
            command: Some(command),
            remembered_volume: None,
        }
    }

    fn none() -> Self {
        Self {
            command: None,
            remembered_volume: None,
        }
    }
}

fn mute_outcome(state: &Snapshot, remembered: Option<f32>) -> KeyOutcome {
    if state.volume > 0.0 {
        return KeyOutcome {
            command: Some(Command::SetVolume { value: 0.0 }),
            remembered_volume: Some(state.volume),
        };
    }
    let restore = remembered.filter(|value| *value > 0.0).unwrap_or(0.6);
    KeyOutcome {
        command: Some(Command::SetVolume { value: restore }),
        remembered_volume: Some(restore),
    }
}

/// A key press. `remembered` is only used by Mute.
pub fn key_command(
    kind: ActionKind,
    state: &Snapshot,
    settings: &Settings,
    remembered: Option<f32>,
) -> KeyOutcome {
    match kind {
        ActionKind::PlayPause => KeyOutcome::command(Command::Toggle),
        ActionKind::Next => KeyOutcome::command(Command::Next),
        ActionKind::Previous => KeyOutcome::command(Command::Prev),
        ActionKind::Like => KeyOutcome::command(Command::Like),
        ActionKind::Dislike => KeyOutcome::command(Command::Dislike),
        ActionKind::PlayPlaylist => {
            match playlist_target(settings.playlist.as_deref().unwrap_or("")) {
                Some(id) => KeyOutcome::command(Command::PlayPlaylist { value: id }),
                None => KeyOutcome::none(),
            }
        }
        ActionKind::Mute => mute_outcome(state, remembered),
        ActionKind::VolumeUp => KeyOutcome::command(Command::SetVolume {
            value: volume_target(state.volume as f64, volume_step(settings)) as f32,
        }),
        ActionKind::VolumeDown => KeyOutcome::command(Command::SetVolume {
            value: volume_target(state.volume as f64, -volume_step(settings)) as f32,
        }),
        ActionKind::Shuffle => KeyOutcome::command(Command::Shuffle),
        ActionKind::Repeat => KeyOutcome::command(Command::Repeat),
        ActionKind::TrackInfo | ActionKind::Encoder => KeyOutcome::none(),
    }
}

/// What the dial's touch screen should show for this instance.
pub fn screen_style(kind: ActionKind, settings: &Settings) -> EncoderScreen {
    match settings.encoder_screen {
        EncoderScreen::Auto => {
            if matches!(kind, ActionKind::VolumeUp | ActionKind::VolumeDown)
                || (kind == ActionKind::Encoder && settings.encoder_mode == EncoderMode::Volume)
            {
                EncoderScreen::Volume
            } else {
                EncoderScreen::Track
            }
        }
        style => style,
    }
}

pub fn encoder_layout(kind: ActionKind, settings: &Settings) -> &'static str {
    match screen_style(kind, settings) {
        EncoderScreen::Auto | EncoderScreen::Track => "layout/track.json",
        EncoderScreen::Compact => "layout/compact.json",
        EncoderScreen::Volume => "layout/volume.json",
    }
}

/// One custom gesture, with `volume_steps` being the size of a Volume action.
fn function_outcome(
    function: EncoderFunction,
    state: &Snapshot,
    _settings: &Settings,
    remembered: Option<f32>,
    volume_steps: f64,
) -> KeyOutcome {
    match function {
        EncoderFunction::None => KeyOutcome::none(),
        EncoderFunction::PlayPause => KeyOutcome::command(Command::Toggle),
        EncoderFunction::Next => KeyOutcome::command(Command::Next),
        EncoderFunction::Previous => KeyOutcome::command(Command::Prev),
        EncoderFunction::Like => KeyOutcome::command(Command::Like),
        EncoderFunction::Dislike => KeyOutcome::command(Command::Dislike),
        EncoderFunction::Mute => mute_outcome(state, remembered),
        EncoderFunction::VolumeUp => KeyOutcome::command(Command::SetVolume {
            value: volume_target(state.volume as f64, volume_steps) as f32,
        }),
        EncoderFunction::VolumeDown => KeyOutcome::command(Command::SetVolume {
            value: volume_target(state.volume as f64, -volume_steps) as f32,
        }),
        EncoderFunction::Shuffle => KeyOutcome::command(Command::Shuffle),
        EncoderFunction::Repeat => KeyOutcome::command(Command::Repeat),
    }
}

fn skip_song(ticks: i16) -> KeyOutcome {
    if ticks > 0 {
        KeyOutcome::command(Command::Next)
    } else if ticks < 0 {
        KeyOutcome::command(Command::Prev)
    } else {
        KeyOutcome::none()
    }
}

fn volume_rotate(state: &Snapshot, settings: &Settings, ticks: i16) -> KeyOutcome {
    KeyOutcome::command(Command::SetVolume {
        value: volume_target(
            state.volume as f64,
            f64::from(ticks) * encoder_volume_step(settings),
        ) as f32,
    })
}

/// A dial rotation. Tick counts are ignored for skipping: one detent should
/// not skip several songs.
pub fn encoder_rotate(
    kind: ActionKind,
    state: &Snapshot,
    settings: &Settings,
    remembered: Option<f32>,
    ticks: i16,
) -> KeyOutcome {
    if ticks == 0 {
        return KeyOutcome::none();
    }
    match kind {
        ActionKind::Encoder => match settings.encoder_mode {
            EncoderMode::Songs => skip_song(ticks),
            EncoderMode::Volume => volume_rotate(state, settings, ticks),
            EncoderMode::Custom => {
                let function = if ticks > 0 {
                    settings.encoder_custom.rotate_cw
                } else {
                    settings.encoder_custom.rotate_ccw
                };
                let steps = f64::from(ticks.unsigned_abs()) * encoder_volume_step(settings);
                function_outcome(function, state, settings, remembered, steps)
            }
        },
        ActionKind::PlayPause => skip_song(ticks),
        ActionKind::VolumeUp | ActionKind::VolumeDown => volume_rotate(state, settings, ticks),
        _ => KeyOutcome::none(),
    }
}

/// A dial push. Volume dials mute; every other dial toggles playback unless
/// Custom mode gives it another job.
pub fn encoder_press(
    kind: ActionKind,
    state: &Snapshot,
    settings: &Settings,
    remembered: Option<f32>,
) -> KeyOutcome {
    match kind {
        ActionKind::Encoder => match settings.encoder_mode {
            EncoderMode::Songs => KeyOutcome::command(Command::Toggle),
            EncoderMode::Volume => mute_outcome(state, remembered),
            EncoderMode::Custom => function_outcome(
                settings.encoder_custom.push,
                state,
                settings,
                remembered,
                encoder_volume_step(settings),
            ),
        },
        ActionKind::VolumeUp | ActionKind::VolumeDown => mute_outcome(state, remembered),
        _ => KeyOutcome::command(Command::Toggle),
    }
}

/// A touch-screen tap. A hold is a dislike by default.
pub fn touch_command(hold: bool) -> Command {
    if hold {
        Command::Dislike
    } else {
        Command::Like
    }
}

pub fn encoder_touch(
    kind: ActionKind,
    state: &Snapshot,
    settings: &Settings,
    remembered: Option<f32>,
    hold: bool,
) -> KeyOutcome {
    match kind {
        ActionKind::Encoder => match settings.encoder_mode {
            EncoderMode::Songs => KeyOutcome::command(touch_command(hold)),
            EncoderMode::Volume => mute_outcome(state, remembered),
            EncoderMode::Custom => function_outcome(
                if hold {
                    settings.encoder_custom.hold
                } else {
                    settings.encoder_custom.tap
                },
                state,
                settings,
                remembered,
                encoder_volume_step(settings),
            ),
        },
        _ => KeyOutcome::command(touch_command(hold)),
    }
}

/// The state index to show for a key, if the action has more than one.
pub fn state_index(kind: ActionKind, state: &Snapshot) -> Option<u16> {
    match kind {
        ActionKind::PlayPause => Some(u16::from(state.playing)),
        ActionKind::Like => Some(u16::from(state.liked)),
        ActionKind::Dislike => Some(u16::from(state.disliked)),
        ActionKind::Mute => Some(u16::from(state.volume == 0.0)),
        ActionKind::Shuffle => Some(u16::from(state.shuffle)),
        ActionKind::Repeat => Some(match state.repeat {
            crate::ytm::RepeatMode::All => 1,
            crate::ytm::RepeatMode::One => 2,
            crate::ytm::RepeatMode::Off => 0,
        }),
        _ => None,
    }
}

pub fn volume_target(volume: f64, delta: f64) -> f64 {
    ((volume + delta) * 1000.0).round().clamp(0.0, 1000.0) / 1000.0
}

pub fn progress_percent(state: &Snapshot) -> u32 {
    if state.duration == 0 {
        return 0;
    }
    ((state.position as f64 / state.duration as f64) * 100.0)
        .round()
        .clamp(0.0, 100.0) as u32
}

pub fn status_line(state: &Snapshot, connected: bool) -> String {
    if !connected {
        return "Not connected".into();
    }
    let mut parts = vec![if state.playing { "Playing" } else { "Paused" }];
    if state.liked {
        parts.push("Liked");
    } else if state.disliked {
        parts.push("Disliked");
    }
    if state.volume == 0.0 {
        parts.push("Muted");
    }
    parts.join(" · ")
}

pub fn track_title(state: &Snapshot, connected: bool) -> String {
    let title = if state.title.is_empty() {
        "ytm-rs"
    } else {
        &state.title
    };
    let artist = if state.artist.is_empty() {
        if connected {
            "Nothing playing"
        } else {
            "Not connected"
        }
    } else {
        &state.artist
    };
    format!("{title}\n{artist}")
}

/// A window that moves through a line, so a long title still fits a key. It
/// starts with blank space, as a marquee does, and wraps around.
pub fn scroll_line(text: &str, index: u64, width: usize) -> String {
    let characters: Vec<char> = text.chars().collect();
    if characters.len() <= width {
        return text.to_owned();
    }
    let start = (index as usize) % (characters.len() + width);
    let mut window = String::with_capacity(width);
    for offset in 0..width {
        let position = start + offset;
        if position < width {
            window.push(' ');
        } else if let Some(character) = characters.get(position - width) {
            window.push(*character);
        } else {
            window.push(' ');
        }
    }
    window
}

const TITLE_SCROLL_WIDTH: usize = 14;
const ARTIST_SCROLL_WIDTH: usize = 16;

pub fn is_scrolling(state: &Snapshot, connected: bool) -> bool {
    if !connected {
        return false;
    }
    state.title.chars().count() > TITLE_SCROLL_WIDTH
        || state.artist.chars().count() > ARTIST_SCROLL_WIDTH
}

pub fn scrolling_title(state: &Snapshot, connected: bool, index: u64) -> String {
    let full = track_title(state, connected);
    let mut lines = full.split('\n');
    let title = scroll_line(lines.next().unwrap_or(""), index, TITLE_SCROLL_WIDTH);
    let artist = scroll_line(lines.next().unwrap_or(""), index, ARTIST_SCROLL_WIDTH);
    format!("{title}\n{artist}")
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Progress {
    pub value: u32,
    pub enabled: bool,
}

fn serialize_cover_or_empty<S>(cover: &Option<String>, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    serializer.serialize_str(cover.as_deref().unwrap_or(""))
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Feedback {
    /// Serialized as `""` when `None` so `setFeedback` clears any previous cover pixmap.
    #[serde(serialize_with = "serialize_cover_or_empty")]
    pub cover: Option<String>,
    pub title: String,
    pub artist: String,
    pub state: String,
    pub progress: Progress,
}

impl Feedback {
    pub fn json(&self) -> String {
        serde_json::to_string(self).expect("feedback is always serializable")
    }
}

pub fn encoder_feedback(
    kind: ActionKind,
    settings: &Settings,
    state: &Snapshot,
    connected: bool,
    cover: Option<String>,
) -> Feedback {
    let has_track = connected && !state.title.is_empty();
    let style = screen_style(kind, settings);
    let is_volume = style == EncoderScreen::Volume;
    let show_cover = has_track && style == EncoderScreen::Track;
    let title = if is_volume {
        "Volume".to_owned()
    } else if has_track {
        state.title.clone()
    } else {
        "ytm-rs".to_owned()
    };
    let artist = if is_volume {
        format!("{}%", (state.volume * 100.0).round() as u32)
    } else if has_track {
        state.artist.clone()
    } else if connected {
        "Nothing playing".to_owned()
    } else {
        "Turn on Settings › Connections › Stream Deck".to_owned()
    };
    let state_line = if is_volume && connected {
        if state.volume == 0.0 {
            "Muted".to_owned()
        } else {
            "Rotate to change".to_owned()
        }
    } else {
        status_line(state, connected)
    };
    let progress = if is_volume {
        Progress {
            value: (state.volume * 100.0).round() as u32,
            enabled: true,
        }
    } else {
        Progress {
            value: progress_percent(state),
            enabled: state.duration > 0,
        }
    };

    Feedback {
        cover: if show_cover { cover } else { None },
        title,
        artist,
        state: state_line,
        progress,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ytm::RepeatMode;

    fn playing() -> Snapshot {
        Snapshot {
            title: "Song".into(),
            artist: "Artist".into(),
            playing: true,
            volume: 0.5,
            position: 30,
            duration: 120,
            ..Snapshot::default()
        }
    }

    #[test]
    fn the_default_volume_step_is_five_percent() {
        assert_eq!(volume_step(&Settings::default()), 0.05);
        assert_eq!(encoder_volume_step(&Settings::default()), 0.02);
        let settings = Settings {
            volume_step: Some(10.0),
            encoder_volume_step: Some(4.0),
            ..Settings::default()
        };
        assert_eq!(volume_step(&settings), 0.1);
        assert_eq!(encoder_volume_step(&settings), 0.04);
    }

    #[test]
    fn step_settings_accept_strings_and_are_capped() {
        let settings: Settings =
            serde_json::from_str(r#"{"volumeStep":"200","encoderVolumeStep":"1"}"#).unwrap();
        assert_eq!(volume_step(&settings), 0.5);
        assert_eq!(encoder_volume_step(&settings), 0.01);
    }

    #[test]
    fn playlist_ids_and_links_are_accepted() {
        assert_eq!(playlist_target(" PL123 "), Some("PL123".into()));
        assert_eq!(playlist_target("VLPL123"), Some("VLPL123".into()));
        assert_eq!(
            playlist_target("https://music.youtube.com/playlist?list=PL123&si=abc"),
            Some("PL123".into())
        );
        assert_eq!(
            playlist_target("https://music.youtube.com/playlist?list=VLPL123"),
            Some("VLPL123".into())
        );
        assert_eq!(
            playlist_target("https://music.youtube.com/watch?v=abc"),
            None
        );
        assert_eq!(playlist_target("   "), None);
        assert_eq!(playlist_target(""), None);
    }

    #[test]
    fn volume_moves_round_and_stops_at_the_ends() {
        assert_eq!(volume_target(0.5, 0.02), 0.52);
        assert_eq!(volume_target(0.5, -0.75), 0.0);
        assert_eq!(volume_target(0.9, 0.5), 1.0);
    }

    #[test]
    fn key_commands_cover_every_action() {
        let state = playing();
        let settings = Settings::default();
        assert_eq!(
            key_command(ActionKind::PlayPause, &state, &settings, None).command,
            Some(Command::Toggle)
        );
        assert_eq!(
            key_command(ActionKind::Next, &state, &settings, None).command,
            Some(Command::Next)
        );
        assert_eq!(
            key_command(ActionKind::Previous, &state, &settings, None).command,
            Some(Command::Prev)
        );
        assert_eq!(
            key_command(ActionKind::Like, &state, &settings, None).command,
            Some(Command::Like)
        );
        assert_eq!(
            key_command(ActionKind::Dislike, &state, &settings, None).command,
            Some(Command::Dislike)
        );
        assert_eq!(
            key_command(ActionKind::Shuffle, &state, &settings, None).command,
            Some(Command::Shuffle)
        );
        assert_eq!(
            key_command(ActionKind::Repeat, &state, &settings, None).command,
            Some(Command::Repeat)
        );
        assert_eq!(
            key_command(ActionKind::VolumeUp, &state, &settings, None).command,
            Some(Command::SetVolume { value: 0.55 })
        );
        assert_eq!(
            key_command(ActionKind::VolumeDown, &state, &settings, None).command,
            Some(Command::SetVolume { value: 0.45 })
        );
        assert_eq!(
            key_command(ActionKind::TrackInfo, &state, &settings, None).command,
            None
        );
    }

    #[test]
    fn mute_remembers_and_restores_the_volume() {
        let loud = Snapshot {
            volume: 0.4,
            ..playing()
        };
        let muted = key_command(ActionKind::Mute, &loud, &Settings::default(), None);
        assert_eq!(muted.command, Some(Command::SetVolume { value: 0.0 }));
        assert_eq!(muted.remembered_volume, Some(0.4));

        let silent = Snapshot {
            volume: 0.0,
            ..playing()
        };
        let restored = key_command(
            ActionKind::Mute,
            &silent,
            &Settings::default(),
            muted.remembered_volume,
        );
        assert_eq!(restored.command, Some(Command::SetVolume { value: 0.4 }));
        assert_eq!(restored.remembered_volume, Some(0.4));

        let fallback = key_command(ActionKind::Mute, &silent, &Settings::default(), None);
        assert_eq!(fallback.command, Some(Command::SetVolume { value: 0.6 }));
    }

    #[test]
    fn a_playlist_key_without_a_playlist_sends_nothing() {
        let outcome = key_command(
            ActionKind::PlayPlaylist,
            &playing(),
            &Settings::default(),
            None,
        );
        assert_eq!(outcome.command, None);
        let settings = Settings {
            playlist: Some("https://music.youtube.com/playlist?list=PL9".into()),
            ..Settings::default()
        };
        assert_eq!(
            key_command(ActionKind::PlayPlaylist, &playing(), &settings, None).command,
            Some(Command::PlayPlaylist {
                value: "PL9".into()
            })
        );
    }

    #[test]
    fn dials_skip_and_change_the_volume() {
        let state = playing();
        let settings = Settings::default();
        assert_eq!(
            encoder_rotate(ActionKind::Encoder, &state, &settings, None, 2).command,
            Some(Command::Next)
        );
        assert_eq!(
            encoder_rotate(ActionKind::PlayPause, &state, &settings, None, -2).command,
            Some(Command::Prev)
        );
        assert_eq!(
            encoder_rotate(ActionKind::Encoder, &state, &settings, None, 0).command,
            None
        );
        assert_eq!(
            encoder_rotate(ActionKind::VolumeDown, &state, &settings, None, 2).command,
            Some(Command::SetVolume { value: 0.54 })
        );
        assert_eq!(
            encoder_rotate(ActionKind::VolumeUp, &state, &settings, None, -2).command,
            Some(Command::SetVolume { value: 0.46 })
        );
        assert_eq!(
            encoder_press(ActionKind::Encoder, &state, &settings, None).command,
            Some(Command::Toggle)
        );
        assert_eq!(
            encoder_press(ActionKind::VolumeUp, &state, &settings, None).command,
            Some(Command::SetVolume { value: 0.0 })
        );
    }

    #[test]
    fn touch_taps_like_and_holds_dislike() {
        assert_eq!(touch_command(false), Command::Like);
        assert_eq!(touch_command(true), Command::Dislike);
    }

    #[test]
    fn state_index_follows_the_snapshot() {
        let mut state = playing();
        assert_eq!(state_index(ActionKind::PlayPause, &state), Some(1));
        state.playing = false;
        assert_eq!(state_index(ActionKind::PlayPause, &state), Some(0));

        state.liked = true;
        assert_eq!(state_index(ActionKind::Like, &state), Some(1));
        state.liked = false;
        state.disliked = true;
        assert_eq!(state_index(ActionKind::Dislike, &state), Some(1));
        state.disliked = false;

        state.repeat = RepeatMode::Off;
        assert_eq!(state_index(ActionKind::Repeat, &state), Some(0));
        state.repeat = RepeatMode::All;
        assert_eq!(state_index(ActionKind::Repeat, &state), Some(1));
        state.repeat = RepeatMode::One;
        assert_eq!(state_index(ActionKind::Repeat, &state), Some(2));

        state.shuffle = true;
        assert_eq!(state_index(ActionKind::Shuffle, &state), Some(1));
        state.volume = 0.0;
        assert_eq!(state_index(ActionKind::Mute, &state), Some(1));
        assert_eq!(state_index(ActionKind::Next, &state), None);
    }

    #[test]
    fn a_long_line_scrolls_through_a_window() {
        assert_eq!(scroll_line("short", 0, 14), "short");
        assert_eq!(scroll_line("abcdefghijklmnop", 0, 5), "     ");
        assert_eq!(scroll_line("abcdefghijklmnop", 1, 5), "    a");
        assert_eq!(scroll_line("abcdefghijklmnop", 5, 5), "abcde");
        assert_eq!(scroll_line("abcdefghijklmnop", 16, 5), "lmnop");
        assert_eq!(scroll_line("abcdefghijklmnop", 21, 5), "     ");
        assert_eq!(scroll_line("abcdefghijklmnop", 22, 5), "    a");
    }

    #[test]
    fn a_short_track_does_not_scroll() {
        let state = Snapshot {
            title: "Song".into(),
            artist: "Artist".into(),
            ..Snapshot::default()
        };
        assert_eq!(scrolling_title(&state, true, 3), "Song\nArtist");
    }

    #[test]
    fn status_and_track_lines_match_the_keys() {
        let mut state = playing();
        assert_eq!(status_line(&state, true), "Playing");
        assert_eq!(status_line(&state, false), "Not connected");
        state.liked = true;
        state.volume = 0.0;
        assert_eq!(status_line(&state, true), "Playing · Liked · Muted");
        state.liked = false;
        state.disliked = true;
        assert_eq!(status_line(&state, true), "Playing · Disliked · Muted");
        assert_eq!(track_title(&state, true), "Song\nArtist");
        assert_eq!(
            track_title(&Snapshot::default(), true),
            "ytm-rs\nNothing playing"
        );
        assert_eq!(
            track_title(&Snapshot::default(), false),
            "ytm-rs\nNot connected"
        );
    }

    #[test]
    fn encoder_feedback_shows_the_track_or_the_volume() {
        let state = playing();
        let settings = Settings::default();
        let feedback = encoder_feedback(
            ActionKind::Encoder,
            &settings,
            &state,
            true,
            Some("data:x".into()),
        );
        assert_eq!(feedback.title, "Song");
        assert_eq!(feedback.artist, "Artist");
        assert_eq!(feedback.cover.as_deref(), Some("data:x"));
        assert_eq!(feedback.progress.value, 25);
        assert!(feedback.progress.enabled);

        let volume = encoder_feedback(ActionKind::VolumeUp, &settings, &state, true, None);
        assert_eq!(volume.title, "Volume");
        assert_eq!(volume.artist, "50%");
        assert_eq!(volume.state, "Rotate to change");
        assert_eq!(volume.progress.value, 50);
        assert!(volume.progress.enabled);
        assert_eq!(volume.cover, None);

        let disconnected = encoder_feedback(
            ActionKind::Encoder,
            &settings,
            &Snapshot::default(),
            false,
            None,
        );
        assert_eq!(disconnected.title, "ytm-rs");
        assert_eq!(
            disconnected.artist,
            "Turn on Settings › Connections › Stream Deck"
        );
        assert_eq!(disconnected.state, "Not connected");
        assert!(disconnected.json().contains(r#""cover":"""#));
    }

    #[test]
    fn custom_encoder_accepts_both_cw_casings() {
        let camel: EncoderCustom =
            serde_json::from_str(r#"{"rotateCw":"volumeUp","rotateCcw":"volumeDown"}"#).unwrap();
        assert_eq!(camel.rotate_cw, EncoderFunction::VolumeUp);
        assert_eq!(camel.rotate_ccw, EncoderFunction::VolumeDown);

        let upper: EncoderCustom =
            serde_json::from_str(r#"{"rotateCW":"mute","rotateCCW":"shuffle"}"#).unwrap();
        assert_eq!(upper.rotate_cw, EncoderFunction::Mute);
        assert_eq!(upper.rotate_ccw, EncoderFunction::Shuffle);
    }

    #[test]
    fn compact_screen_omits_cover_in_feedback() {
        let state = playing();
        let settings = Settings {
            encoder_screen: EncoderScreen::Compact,
            ..Settings::default()
        };
        let feedback = encoder_feedback(
            ActionKind::Encoder,
            &settings,
            &state,
            true,
            Some("data:x".into()),
        );
        assert_eq!(feedback.cover, None);
        assert_eq!(
            encoder_layout(ActionKind::Encoder, &settings),
            "layout/compact.json"
        );
    }
}
