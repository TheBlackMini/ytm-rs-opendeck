//! Shared plugin state: the ytm-rs snapshot, cover cache and per-instance
//! render bookkeeping.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use log::warn;
use openaction::{Instance, OpenActionResult, visible_instances};
use serde::Serialize;
use tokio::sync::{Notify, RwLock, mpsc};

use crate::actions::{
    ActionKind, EncoderScreen, Settings, encoder_feedback, encoder_layout, is_scrolling,
    screen_style, scrolling_title, state_index,
};
use crate::covers::CoverCache;
use crate::ytm::{Command, Snapshot};

const PLACEHOLDER: &str = "assets/track";
const MARQUEE_INTERVAL: Duration = Duration::from_millis(500);

pub static APP: OnceLock<App> = OnceLock::new();

pub fn app() -> &'static App {
    APP.get()
        .expect("the plugin state is initialized before run")
}

#[derive(Clone, Default)]
struct State {
    connected: bool,
    snapshot: Snapshot,
}

#[derive(Default)]
struct LastRender {
    state: Option<u16>,
    title: Option<String>,
    image: Option<String>,
    layout: Option<&'static str>,
    feedback: Option<String>,
}

#[derive(Default)]
struct Scroll {
    key: String,
    index: u64,
}

pub struct App {
    commands: mpsc::Sender<Command>,
    command_rx: Mutex<Option<mpsc::Receiver<Command>>>,
    state: RwLock<State>,
    covers: Arc<CoverCache>,
    renders: Mutex<HashMap<String, LastRender>>,
    settings: Mutex<HashMap<String, Settings>>,
    volume_memory: Mutex<HashMap<String, f32>>,
    scroll: Mutex<Scroll>,
    refresh: Notify,
    ytm_url: String,
}

impl App {
    pub fn new() -> Self {
        let (commands, command_rx) = mpsc::channel(64);
        Self {
            commands,
            command_rx: Mutex::new(Some(command_rx)),
            state: RwLock::new(State::default()),
            covers: Arc::new(CoverCache::new()),
            renders: Mutex::new(HashMap::new()),
            settings: Mutex::new(HashMap::new()),
            volume_memory: Mutex::new(HashMap::new()),
            scroll: Mutex::new(Scroll::default()),
            refresh: Notify::new(),
            ytm_url: std::env::var("YTM_RS_REMOTE_URL")
                .ok()
                .filter(|url| !url.is_empty())
                .unwrap_or_else(|| crate::ytm::DEFAULT_URL.to_owned()),
        }
    }

    /// Start the ytm-rs connection and the marquee ticker. Called once, after
    /// the host socket is connected.
    pub fn start(&'static self) {
        let receiver = self
            .command_rx
            .lock()
            .expect("the command receiver lock is never poisoned")
            .take();
        if let Some(receiver) = receiver {
            tokio::spawn(crate::ytm::run(self.ytm_url.clone(), receiver));
        }
        tokio::spawn(async move {
            loop {
                self.refresh.notified().await;
                self.render_all().await;
            }
        });
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(MARQUEE_INTERVAL);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            ticker.tick().await;
            loop {
                ticker.tick().await;
                let instances = visible_instances(ActionKind::TrackInfo.uuid()).await;
                if instances.is_empty() {
                    continue;
                }
                let should_scroll = {
                    let state = self.state.read().await;
                    is_scrolling(&state.snapshot, state.connected)
                };
                if !should_scroll {
                    continue;
                }
                {
                    let mut scroll = self
                        .scroll
                        .lock()
                        .expect("the scroll lock is never poisoned");
                    scroll.index = scroll.index.wrapping_add(1);
                }
                for instance in instances {
                    if let Err(error) = self.render_instance(&instance).await {
                        warn!("could not render track info: {error}");
                    }
                }
            }
        });
    }

    /// Ask the background renderer to redraw after a cover arrives.
    pub fn request_render(&self) {
        self.refresh.notify_one();
    }

    pub async fn is_connected(&self) -> bool {
        self.state.read().await.connected
    }

    pub async fn snapshot(&self) -> Snapshot {
        self.state.read().await.snapshot.clone()
    }

    pub async fn set_connected(&self, connected: bool) {
        if !connected {
            self.set_disconnected().await;
            return;
        }
        let changed = {
            let mut state = self.state.write().await;
            let changed = !state.connected;
            state.connected = true;
            changed
        };
        if changed {
            let (snapshot, connected) = {
                let state = self.state.read().await;
                (state.snapshot.clone(), state.connected)
            };
            self.reset_scroll(&snapshot, connected);
            self.render_all().await;
            self.status_all().await;
        }
    }

    pub async fn set_disconnected(&self) {
        let changed = {
            let mut state = self.state.write().await;
            let changed = state.connected || state.snapshot != Snapshot::default();
            state.connected = false;
            state.snapshot = Snapshot::default();
            changed
        };
        if changed {
            let (snapshot, connected) = {
                let state = self.state.read().await;
                (state.snapshot.clone(), state.connected)
            };
            self.reset_scroll(&snapshot, connected);
            self.render_all().await;
            self.status_all().await;
        }
    }

    pub async fn update_snapshot(&self, snapshot: Snapshot) {
        let key = snapshot.track_key(true);
        let status_changed = {
            let mut state = self.state.write().await;
            let status_changed = state.snapshot.title != snapshot.title
                || state.snapshot.playing != snapshot.playing;
            state.snapshot = snapshot;
            status_changed
        };
        {
            let mut scroll = self
                .scroll
                .lock()
                .expect("the scroll lock is never poisoned");
            if scroll.key != key {
                scroll.key = key;
                scroll.index = 0;
            }
        }
        self.render_all().await;
        if status_changed {
            self.status_all().await;
        }
    }

    fn reset_scroll(&self, snapshot: &Snapshot, connected: bool) {
        let key = snapshot.track_key(connected);
        let mut scroll = self
            .scroll
            .lock()
            .expect("the scroll lock is never poisoned");
        if scroll.key != key {
            scroll.key = key;
            scroll.index = 0;
        }
    }

    pub fn remember_volume(&self, instance_id: &str, volume: f32) {
        let mut memory = self
            .volume_memory
            .lock()
            .expect("the volume memory lock is never poisoned");
        memory.insert(instance_id.to_owned(), volume);
        memory.insert(String::new(), volume);
    }

    pub fn remembered_volume(&self, instance_id: &str) -> Option<f32> {
        let memory = self
            .volume_memory
            .lock()
            .expect("the volume memory lock is never poisoned");
        memory
            .get(instance_id)
            .copied()
            .or_else(|| memory.get("").copied())
    }

    pub fn get_settings(&self, instance_id: &str) -> Settings {
        self.settings
            .lock()
            .expect("the settings lock is never poisoned")
            .get(instance_id)
            .cloned()
            .unwrap_or_default()
    }

    pub fn set_settings(&self, instance_id: &str, settings: Settings) {
        self.settings
            .lock()
            .expect("the settings lock is never poisoned")
            .insert(instance_id.to_owned(), settings);
    }

    pub fn forget_instance(&self, instance_id: &str) {
        self.renders
            .lock()
            .expect("the render lock is never poisoned")
            .remove(instance_id);
        self.settings
            .lock()
            .expect("the settings lock is never poisoned")
            .remove(instance_id);
        self.volume_memory
            .lock()
            .expect("the volume memory lock is never poisoned")
            .remove(instance_id);
    }

    pub async fn send(
        &self,
        instance: &Instance,
        command: Option<Command>,
    ) -> OpenActionResult<()> {
        let Some(command) = command else {
            return Ok(());
        };
        if !self.is_connected().await {
            instance.show_alert().await?;
            return Ok(());
        }
        if self.commands.send(command).await.is_err() {
            instance.show_alert().await?;
        }
        Ok(())
    }

    pub async fn render_instance(&self, instance: &Instance) -> OpenActionResult<()> {
        let Some(kind) = ActionKind::from_uuid(&instance.action_uuid) else {
            warn!("unknown action {}", instance.action_uuid);
            return Ok(());
        };
        let state = self.state.read().await.clone();

        if kind == ActionKind::TrackInfo {
            return self.render_track_info(instance, &state).await;
        }
        if instance.controller == "Encoder" && kind.supports_encoder() {
            return self.render_encoder(instance, kind, &state).await;
        }
        self.render_key(instance, kind, &state).await
    }

    pub async fn render_all(&self) {
        for kind in ActionKind::ALL {
            for instance in visible_instances(kind.uuid()).await {
                if let Err(error) = self.render_instance(&instance).await {
                    warn!("could not render {}: {error}", kind.label());
                }
            }
        }
    }

    async fn render_key(
        &self,
        instance: &Instance,
        kind: ActionKind,
        state: &State,
    ) -> OpenActionResult<()> {
        if let Some(index) = state_index(kind, &state.snapshot)
            && self.take_state(&instance.instance_id, index)
        {
            instance.set_state(index).await?;
        }
        Ok(())
    }

    async fn render_track_info(&self, instance: &Instance, state: &State) -> OpenActionResult<()> {
        let index = {
            let scroll = self
                .scroll
                .lock()
                .expect("the scroll lock is never poisoned");
            scroll.index
        };
        let title = scrolling_title(&state.snapshot, state.connected, index);
        if self.take_title(&instance.instance_id, &title) {
            instance.set_title(Some(title), Some(0)).await?;
        }

        let cover = match state.snapshot.cover_url.as_deref() {
            Some(url) => self.covers.get_or_fetch(url).await,
            None => None,
        };
        let image = cover.as_deref().map(String::as_str).unwrap_or(PLACEHOLDER);
        if self.take_image(&instance.instance_id, image) {
            instance.set_image(Some(image.to_owned()), Some(0)).await?;
        }
        Ok(())
    }

    async fn render_encoder(
        &self,
        instance: &Instance,
        kind: ActionKind,
        state: &State,
    ) -> OpenActionResult<()> {
        let settings = self.get_settings(&instance.instance_id);
        let layout = encoder_layout(kind, &settings);
        if self.take_layout(&instance.instance_id, layout) {
            instance.set_feedback_layout(layout.to_owned()).await?;
        }

        let cover = if state.connected
            && !state.snapshot.title.is_empty()
            && screen_style(kind, &settings) == EncoderScreen::Track
        {
            match state.snapshot.cover_url.as_deref() {
                Some(url) => self.covers.get_or_fetch(url).await.map(|s| (*s).clone()),
                None => None,
            }
        } else {
            None
        };
        let feedback = encoder_feedback(kind, &settings, &state.snapshot, state.connected, cover);
        let json = feedback.json();
        if self.take_feedback(&instance.instance_id, &json) {
            instance.set_feedback(&feedback).await?;
        }

        if kind == ActionKind::PlayPause {
            let index = u16::from(state.snapshot.playing);
            if self.take_state(&instance.instance_id, index) {
                instance.set_state(index).await?;
            }
        }
        Ok(())
    }

    fn take_state(&self, instance_id: &str, value: u16) -> bool {
        let mut renders = self
            .renders
            .lock()
            .expect("the render lock is never poisoned");
        let last = renders.entry(instance_id.to_owned()).or_default();
        if last.state == Some(value) {
            return false;
        }
        last.state = Some(value);
        true
    }

    fn take_title(&self, instance_id: &str, value: &str) -> bool {
        let mut renders = self
            .renders
            .lock()
            .expect("the render lock is never poisoned");
        let last = renders.entry(instance_id.to_owned()).or_default();
        if last.title.as_deref() == Some(value) {
            return false;
        }
        last.title = Some(value.to_owned());
        true
    }

    fn take_image(&self, instance_id: &str, value: &str) -> bool {
        let mut renders = self
            .renders
            .lock()
            .expect("the render lock is never poisoned");
        let last = renders.entry(instance_id.to_owned()).or_default();
        if last.image.as_deref() == Some(value) {
            return false;
        }
        last.image = Some(value.to_owned());
        true
    }

    fn take_layout(&self, instance_id: &str, value: &'static str) -> bool {
        let mut renders = self
            .renders
            .lock()
            .expect("the render lock is never poisoned");
        let last = renders.entry(instance_id.to_owned()).or_default();
        if last.layout == Some(value) {
            return false;
        }
        last.layout = Some(value);
        true
    }

    fn take_feedback(&self, instance_id: &str, value: &str) -> bool {
        let mut renders = self
            .renders
            .lock()
            .expect("the render lock is never poisoned");
        let last = renders.entry(instance_id.to_owned()).or_default();
        if last.feedback.as_deref() == Some(value) {
            return false;
        }
        last.feedback = Some(value.to_owned());
        true
    }

    async fn status(&self, instance: &Instance) -> OpenActionResult<()> {
        let state = self.state.read().await.clone();
        send_status(instance, &state, &self.ytm_url).await
    }

    async fn status_all(&self) {
        for kind in ActionKind::ALL {
            for instance in visible_instances(kind.uuid()).await {
                if let Err(error) = self.status(&instance).await {
                    warn!("could not send status to the property inspector: {error}");
                }
            }
        }
    }

    pub async fn send_status(&self, instance: &Instance) -> OpenActionResult<()> {
        self.status(instance).await
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Serialize)]
struct Status<'a> {
    r#type: &'static str,
    connected: bool,
    title: &'a str,
    playing: bool,
    url: &'a str,
}

async fn send_status(instance: &Instance, state: &State, url: &str) -> OpenActionResult<()> {
    instance
        .send_to_property_inspector(&Status {
            r#type: "status",
            connected: state.connected,
            title: &state.snapshot.title,
            playing: state.snapshot.playing,
            url,
        })
        .await
}
