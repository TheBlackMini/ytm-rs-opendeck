//! OpenAction plugin for ytm-rs.
//!
//! The host starts this binary with `-port`, `-pluginUUID`, `-registerEvent`
//! and `-info`. `openaction::run` registers with the host and dispatches
//! events; this file wires those events to the action handlers.

mod actions;
mod app;
mod covers;
mod dispatch;
mod ytm;

use log::info;
use openaction::global_events::{GlobalEventHandler, set_global_event_handler};
use openaction::{Action, ActionUuid, Instance, OpenActionResult, register_action, run};

use crate::actions::{ActionKind, Settings};
use crate::app::APP;

macro_rules! action {
    ($name:ident, $kind:expr) => {
        struct $name;

        #[openaction::async_trait]
        impl Action for $name {
            const UUID: ActionUuid = $kind.uuid();
            type Settings = Settings;

            async fn will_appear(
                &self,
                instance: &Instance,
                settings: &Self::Settings,
            ) -> OpenActionResult<()> {
                dispatch::will_appear($kind, instance, settings).await
            }

            async fn will_disappear(
                &self,
                instance: &Instance,
                _settings: &Self::Settings,
            ) -> OpenActionResult<()> {
                dispatch::will_disappear($kind, instance).await
            }

            async fn key_down(
                &self,
                instance: &Instance,
                settings: &Self::Settings,
            ) -> OpenActionResult<()> {
                dispatch::key_down($kind, instance, settings).await
            }

            async fn dial_rotate(
                &self,
                instance: &Instance,
                settings: &Self::Settings,
                ticks: i16,
                _pressed: bool,
            ) -> OpenActionResult<()> {
                dispatch::dial_rotate($kind, instance, settings, ticks).await
            }

            async fn dial_down(
                &self,
                instance: &Instance,
                _settings: &Self::Settings,
            ) -> OpenActionResult<()> {
                dispatch::dial_down($kind, instance, _settings).await
            }

            async fn touch_tap(
                &self,
                instance: &Instance,
                _settings: &Self::Settings,
                _position: (u16, u16),
                hold: bool,
            ) -> OpenActionResult<()> {
                dispatch::touch_tap($kind, instance, _settings, hold).await
            }

            async fn did_receive_settings(
                &self,
                instance: &Instance,
                settings: &Self::Settings,
            ) -> OpenActionResult<()> {
                dispatch::did_receive_settings($kind, instance, settings).await
            }

            async fn property_inspector_did_appear(
                &self,
                instance: &Instance,
                _settings: &Self::Settings,
            ) -> OpenActionResult<()> {
                dispatch::property_inspector_did_appear($kind, instance).await
            }

            async fn send_to_plugin(
                &self,
                instance: &Instance,
                _settings: &Self::Settings,
                payload: &serde_json::Value,
            ) -> OpenActionResult<()> {
                dispatch::send_to_plugin($kind, instance, payload).await
            }
        }
    };
}

action!(PlayPause, ActionKind::PlayPause);
action!(Next, ActionKind::Next);
action!(Previous, ActionKind::Previous);
action!(Like, ActionKind::Like);
action!(Dislike, ActionKind::Dislike);
action!(Mute, ActionKind::Mute);
action!(VolumeUp, ActionKind::VolumeUp);
action!(VolumeDown, ActionKind::VolumeDown);
action!(TrackInfo, ActionKind::TrackInfo);
action!(PlayPlaylist, ActionKind::PlayPlaylist);
action!(Shuffle, ActionKind::Shuffle);
action!(Repeat, ActionKind::Repeat);
action!(Encoder, ActionKind::Encoder);

struct Ready;

#[openaction::async_trait]
impl GlobalEventHandler for Ready {
    async fn plugin_ready(&self) -> OpenActionResult<()> {
        info!("connected to the OpenAction host");
        APP.get_or_init(app::App::new).start();
        Ok(())
    }
}

static READY: Ready = Ready;

fn init_logging() {
    let _ = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
        .target(env_logger::Target::Stdout)
        .write_style(env_logger::WriteStyle::Never)
        .format_timestamp_millis()
        .try_init();
}

#[tokio::main]
async fn main() -> OpenActionResult<()> {
    init_logging();
    APP.get_or_init(app::App::new);

    register_action(PlayPause).await;
    register_action(Next).await;
    register_action(Previous).await;
    register_action(Like).await;
    register_action(Dislike).await;
    register_action(Mute).await;
    register_action(VolumeUp).await;
    register_action(VolumeDown).await;
    register_action(TrackInfo).await;
    register_action(PlayPlaylist).await;
    register_action(Shuffle).await;
    register_action(Repeat).await;
    register_action(Encoder).await;

    set_global_event_handler(&READY);
    run(std::env::args().collect()).await
}
