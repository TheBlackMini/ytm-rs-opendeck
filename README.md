# ytm-rs for Stream Deck and OpenDeck

A plug-in that controls [ytm-rs](https://github.com/grapedjuice/ytm-rs) from an
Elgato Stream Deck, a Stream Deck+, or [OpenDeck](https://github.com/nekename/OpenDeck).
It is a from-scratch replacement for
[XeroxDev/YTMD-StreamDeck](https://github.com/XeroxDev/YTMD-StreamDeck) and
[levindecaro/streamdeck-ytmd-remote](https://github.com/levindecaro/streamdeck-ytmd-remote),
speaking ytm-rs's own remote-control socket instead of YTMD's companion server.

The plug-in is written in Rust on top of
[`openaction-rs`](https://github.com/OpenActionAPI/rust), the modern OpenAction
API crate. The same binary runs under OpenDeck and Elgato's Stream Deck software;
there is no Node.js runtime to install.

## What it does

| Action | Keypad | Stream Deck+ dial |
| --- | --- | --- |
| Play / Pause | Toggle playback | Push to toggle, tap to like, hold to dislike |
| Next | Next song | Rotate clockwise |
| Previous | Previous song | Rotate counter-clockwise |
| Like | Like or unlike | Tap the touch screen |
| Dislike | Dislike or remove the dislike | Hold the touch screen |
| Mute | Mute or restore the volume | Push a Volume dial |
| Volume | Volume up | Rotate; push to mute |
| Volume Down | Volume down | Rotate; push to mute |
| Track Info | Cover, title and artist | — |
| Play Playlist | Start a playlist by ID or link | — |
| Shuffle | Toggle shuffle | — |
| Repeat | Off → all → one | — |
| Encoder Control | — | Mode: Songs (skip), Volume (±), or Custom (full mapping) |

The dial touch screen shows the cover, title, artist, playback and like state, and
the song's progress. A Volume dial shows the level instead. A Track Info key shows
the cover with the title and artist over it, scrolling when they are too long to
fit.

## Requirements

- ytm-rs with the Stream Deck remote (the `play_playlist` command needs a recent
  build).
- OpenDeck, or Elgato's Stream Deck software 6.4 or newer.
- Rust 1.88 or newer to build the plug-in. The built binary has no runtime
  dependency on Rust or Node.js.

## Build

From this directory:

```sh
cargo build --release --locked
```

The binary is `target/release/ytm-rs-streamdeck` (`ytm-rs-streamdeck.exe` on
Windows).

## Install

1. In ytm-rs, open **Settings › Connections** and turn on **Stream Deck**. The
   remote listens on `ws://127.0.0.1:26540` and only accepts local connections.
2. Put the binary where the manifest expects it:
   ```sh
   mkdir -p com.theblackmini.ytmrs.sdPlugin/bin
   cp target/release/ytm-rs-streamdeck com.theblackmini.ytmrs.sdPlugin/bin/
   ```
3. Put the plug-in folder in the host's plug-ins folder:
   - OpenDeck: **Settings › Plugins › Open plugin folder**, then copy
     `com.theblackmini.ytmrs.sdPlugin` into it.
   - Stream Deck: copy the same folder (or the packaged
     `com.theblackmini.ytmrs.streamDeckPlugin`) into the plug-ins folder and
     restart the app.
4. Add the actions to a profile from the **ytm-rs** category.

To build the installable archive instead, run:

```sh
python3 tools/package.py
```

It writes `dist/com.theblackmini.ytmrs.streamDeckPlugin`, a zip with the
`.sdPlugin` folder at its root and the release binary under `bin/`.

The plug-in connects out to ytm-rs; it does not open a port or accept
connections, and there is no token or sign-in.

## Settings

Open any action's property inspector to see the connection state and set:

- **Keys › Volume step**: how much a Volume key changes the level, in percent
  (default 5).
- **Dials › Volume step**: how much one detent changes the level, in percent
  (default 2).
- **Dials › Mode**: how the dial behaves – **Songs** (rotate to skip, push
  play/pause, tap/like, hold/dislike), **Volume** (rotate to adjust volume,
  push to mute), or **Custom** (set each gesture individually).
- **Dials › Custom gestures** (Custom mode only): per-gesture dropdowns for
  rotate clockwise / counter-clockwise, push, tap, and hold. Each can be set to
  None, Play / Pause, Next / Previous song, Like, Dislike, Mute / restore,
  Volume up / down, Toggle shuffle, or Cycle repeat.
- **Playlist › ID or link** (Play Playlist only): a playlist ID such as
  `PL…`, or a YouTube Music link containing `list=`.

Mute is done with `set_volume`: the plug-in remembers the last level and puts it
back. Seek and progress are display-only because the remote has no seek command.

## Development

```sh
cargo test --locked                                  # unit and fake-host tests
cargo clippy --locked --all-targets -- -D warnings   # lints
python3 tools/check_license.py                       # license consistency
python3 tools/check_version.py                       # version consistency
python3 tools/make_icons.py                          # regenerate the SVG icons
```

`tests/plugin.rs` runs the compiled binary against a fake OpenDeck host and a
fake ytm-rs WebSocket, covering key presses, dial rotation, dial pushes, touch
taps, covers, track rendering, settings and snapshot updates.

The Rust side of the remote lives in [`src/remote.rs`](../src/remote.rs).

## Limitations

- The remote only exposes the current song's snapshot and a fixed set of
  commands. There is no browse tree, so Play Playlist needs an ID or link rather
  than a picker.
- Progress and seek position cannot be changed from the deck.
- The remote is off by default and is local-only; there is no authentication on
  the loopback socket.

## Releasing

Bump `version` in `Cargo.toml` and `Version` in the plug-in manifest to the same
number (the manifest uses a fourth component, so `1.2.3` becomes `1.2.3.0`),
then push a matching tag:

```sh
git commit -am "Release 1.2.3"
git tag v1.2.3
git push origin main v1.2.3
```

The Release workflow checks the versions, builds the plug-in for Linux, Windows,
macOS Intel and macOS Apple Silicon, and attaches the `.streamDeckPlugin`
archives plus checksums to the GitHub release. Dependabot keeps Cargo crates and
GitHub Actions up to date every week.

## License

Copyright (C) 2026 TheBlackMini.

GPL-3.0-only. See [LICENSE](LICENSE). The plug-in is distributed as a
compiled binary from tagged releases; the corresponding source is available in
this repository at the same tag.
