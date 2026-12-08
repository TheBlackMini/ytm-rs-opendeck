//! OpenAction event handlers, shared by every action UUID.

use log::info;
use openaction::{Instance, OpenActionResult};
use serde_json::Value;

use crate::actions::{
    ActionKind, KeyOutcome, Settings, encoder_press, encoder_rotate, encoder_touch, key_command,
};
use crate::app::app;

async fn apply_outcome(instance: &Instance, outcome: KeyOutcome) -> OpenActionResult<()> {
    if let Some(volume) = outcome.remembered_volume {
        app().remember_volume(&instance.instance_id, volume);
    }
    app().send(instance, outcome.command).await
}

pub async fn will_appear(
    kind: ActionKind,
    instance: &Instance,
    settings: &Settings,
) -> OpenActionResult<()> {
    app().set_settings(&instance.instance_id, settings.to_owned());
    app().render_instance(instance).await?;
    info!(
        "added {} ({})",
        kind.label(),
        if instance.controller.is_empty() {
            "Keypad"
        } else {
            &instance.controller
        }
    );
    Ok(())
}

pub async fn will_disappear(_kind: ActionKind, instance: &Instance) -> OpenActionResult<()> {
    app().forget_instance(&instance.instance_id);
    Ok(())
}

pub async fn key_down(
    kind: ActionKind,
    instance: &Instance,
    settings: &Settings,
) -> OpenActionResult<()> {
    let state = app().snapshot().await;
    let remembered = app().remembered_volume(&instance.instance_id);
    let outcome = key_command(kind, &state, settings, remembered);
    if kind == ActionKind::PlayPlaylist && outcome.command.is_none() {
        instance.show_alert().await?;
        return Ok(());
    }
    apply_outcome(instance, outcome).await
}

pub async fn dial_rotate(
    kind: ActionKind,
    instance: &Instance,
    settings: &Settings,
    ticks: i16,
) -> OpenActionResult<()> {
    let state = app().snapshot().await;
    let remembered = app().remembered_volume(&instance.instance_id);
    let outcome = encoder_rotate(kind, &state, settings, remembered, ticks);
    apply_outcome(instance, outcome).await
}

pub async fn dial_down(
    kind: ActionKind,
    instance: &Instance,
    _settings: &Settings,
) -> OpenActionResult<()> {
    let settings = app().get_settings(&instance.instance_id);
    let state = app().snapshot().await;
    let remembered = app().remembered_volume(&instance.instance_id);
    let outcome = encoder_press(kind, &state, &settings, remembered);
    apply_outcome(instance, outcome).await
}

pub async fn touch_tap(
    kind: ActionKind,
    instance: &Instance,
    _settings: &Settings,
    hold: bool,
) -> OpenActionResult<()> {
    let settings = app().get_settings(&instance.instance_id);
    let state = app().snapshot().await;
    let remembered = app().remembered_volume(&instance.instance_id);
    let outcome = encoder_touch(kind, &state, &settings, remembered, hold);
    apply_outcome(instance, outcome).await
}

pub async fn did_receive_settings(
    _kind: ActionKind,
    instance: &Instance,
    settings: &Settings,
) -> OpenActionResult<()> {
    app().set_settings(&instance.instance_id, settings.to_owned());
    app().render_instance(instance).await
}

pub async fn property_inspector_did_appear(
    _kind: ActionKind,
    instance: &Instance,
) -> OpenActionResult<()> {
    app().send_status(instance).await
}

pub async fn send_to_plugin(
    _kind: ActionKind,
    instance: &Instance,
    payload: &Value,
) -> OpenActionResult<()> {
    let wants_status = match payload.get("type").and_then(Value::as_str) {
        Some(kind) => kind == "status",
        None => true,
    };
    if wants_status {
        app().send_status(instance).await?;
    }
    Ok(())
}
