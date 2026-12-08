'use strict';

/* global connectElgatoStreamDeckSocket */

let socket = null;
let context = null;
let action = null;
let controller = null;
let settings = {};

const $ = (id) => document.getElementById(id);

function numberSetting(id, fallback) {
  const value = Number($(id).value);
  return Number.isFinite(value) && value >= 1 && value <= 50 ? Math.round(value) : fallback;
}

function isPlaylistAction() {
  return action === 'com.theblackmini.ytmrs.play-playlist';
}

function isEncoderAction() {
  return action === 'com.theblackmini.ytmrs.encoder';
}

function isVolumeAction() {
  return action === 'com.theblackmini.ytmrs.volume-up' || action === 'com.theblackmini.ytmrs.volume-down';
}

function supportsEncoderAction() {
  return isEncoderAction() || action === 'com.theblackmini.ytmrs.play-pause' || isVolumeAction();
}

function showKeysSection() {
  return isVolumeAction() && controller !== 'Encoder';
}

function showDialsSection() {
  return controller === 'Encoder' || (controller !== 'Keypad' && supportsEncoderAction());
}

function updateVisibility() {
  const dials = showDialsSection();
  $('playlistSection').hidden = !isPlaylistAction();
  $('keysSection').hidden = !showKeysSection();
  $('dialsSection').hidden = !dials;
  $('dialNote').hidden = !dials;
  $('encoderVolumeStepRow').hidden = !(dials && (isEncoderAction() || isVolumeAction()));
  $('encoderModeRow').hidden = !isEncoderAction();
  if (!isEncoderAction()) {
    $('encoderCustomSection').hidden = true;
  } else {
    toggleCustomSection($('encoderMode').value);
  }
}

function applySettings(value) {
  settings = value && typeof value === 'object' ? value : {};
  const keyStep = Number(settings.volumeStep);
  const dialStep = Number(settings.encoderVolumeStep);
  $('volumeStep').value = String(Number.isFinite(keyStep) && keyStep >= 1 ? keyStep : 5);
  $('encoderVolumeStep').value = String(Number.isFinite(dialStep) && dialStep >= 1 ? dialStep : 2);
  $('playlist').value = typeof settings.playlist === 'string' ? settings.playlist : '';
  $('encoderScreen').value = settings.encoderScreen || 'auto';

  if (isEncoderAction()) {
    const mode = settings.encoderMode || 'songs';
    $('encoderMode').value = mode;

    const custom = settings.encoderCustom || {};
    $('rotateCW').value = custom.rotateCw || custom.rotateCW || 'next';
    $('rotateCCW').value = custom.rotateCcw || custom.rotateCCW || 'previous';
    $('push').value = custom.push || 'playPause';
    $('tap').value = custom.tap || 'like';
    $('hold').value = custom.hold || 'dislike';
  }
  updateVisibility();
}

function saveSettings() {
  if (showKeysSection()) {
    settings.volumeStep = numberSetting('volumeStep', 5);
  }
  if (showDialsSection()) {
    if (isEncoderAction() || isVolumeAction()) {
      settings.encoderVolumeStep = numberSetting('encoderVolumeStep', 2);
    }
    const screen = $('encoderScreen').value;
    if (screen !== 'auto') {
      settings.encoderScreen = screen;
    } else {
      delete settings.encoderScreen;
    }
  }
  if (isPlaylistAction()) {
    const playlist = $('playlist').value.trim();
    if (playlist) {
      settings.playlist = playlist;
    } else {
      delete settings.playlist;
    }
  }
  if (isEncoderAction()) {
    settings.encoderMode = $('encoderMode').value;
    const encoderCustom = {};
    const rotateCw = $('rotateCW').value;
    const rotateCcw = $('rotateCCW').value;
    const push = $('push').value;
    const tap = $('tap').value;
    const hold = $('hold').value;
    // Only store non-default values for compactness
    if (rotateCw !== 'next') encoderCustom.rotateCw = rotateCw;
    if (rotateCcw !== 'previous') encoderCustom.rotateCcw = rotateCcw;
    if (push !== 'playPause') encoderCustom.push = push;
    if (tap !== 'like') encoderCustom.tap = tap;
    if (hold !== 'dislike') encoderCustom.hold = hold;
    settings.encoderCustom = Object.keys(encoderCustom).length > 0 ? encoderCustom : {};
  }
  if (socket && socket.readyState === WebSocket.OPEN) {
    socket.send(JSON.stringify({ event: 'setSettings', context, payload: settings }));
  }
}

function toggleCustomSection(mode) {
  const section = $('encoderCustomSection');
  section.hidden = mode !== 'custom';
}

function updateStatus(payload) {
  const status = $('status');
  const now = $('now');
  if (!payload) {
    status.textContent = 'Not checked';
    status.className = 'status offline';
    return;
  }
  if (payload.connected) {
    status.textContent = 'Connected';
    status.className = 'status online';
    now.textContent = payload.title || (payload.playing ? 'Playing' : 'Nothing playing');
  } else {
    status.textContent = 'Not connected';
    status.className = 'status offline';
    now.textContent = 'Turn on Settings › Connections › Stream Deck';
  }
  if (payload.url) {
    $('url').textContent = payload.url;
  }
}

function askStatus() {
  if (socket && socket.readyState === WebSocket.OPEN) {
    socket.send(JSON.stringify({ event: 'sendToPlugin', action, context, payload: { type: 'status' } }));
  }
}

$('test').addEventListener('click', askStatus);
for (const id of ['volumeStep', 'encoderVolumeStep', 'playlist', 'encoderScreen']) {
  $(id).addEventListener('change', saveSettings);
}
$('encoderMode').addEventListener('change', () => {
  toggleCustomSection($('encoderMode').value);
  saveSettings();
});
for (const id of ['rotateCW', 'rotateCCW', 'push', 'tap', 'hold']) {
  $(id).addEventListener('change', saveSettings);
}

window.connectElgatoStreamDeckSocket = function connect(port, uuid, registerEvent, info, actionInfo) {
  let parsed;
  try {
    parsed = JSON.parse(actionInfo);
  } catch {
    parsed = {};
  }
  context = parsed.context || null;
  action = parsed.action || null;
  controller = parsed.payload?.controller || null;
  updateVisibility();

  const portNumber = Number(port);
  if (!Number.isInteger(portNumber) || portNumber < 1 || portNumber > 65535) {
    updateStatus(null);
    return;
  }
  socket = new WebSocket(`ws://127.0.0.1:${portNumber}`);

  socket.addEventListener('open', () => {
    socket.send(JSON.stringify({ event: registerEvent, uuid }));
    socket.send(JSON.stringify({ event: 'getSettings', context }));
    askStatus();
  });

  socket.addEventListener('message', (event) => {
    let message;
    try {
      message = JSON.parse(event.data);
    } catch {
      return;
    }
    if (message.event === 'didReceiveSettings') {
      applySettings(message.payload?.settings);
    } else if (message.event === 'sendToPropertyInspector') {
      updateStatus(message.payload);
    }
  });

  socket.addEventListener('close', () => {
    updateStatus(null);
  });

  socket.addEventListener('error', () => {
    updateStatus(null);
  });
};

applySettings({});
