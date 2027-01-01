# Jellyrust

A fast, native Jellyfin client for Linux, written in Rust with
[egui](https://github.com/emilk/egui) and [libmpv](https://mpv.io). There is no
embedded browser: the interface is drawn with OpenGL, and mpv renders video
directly into the same window.

## Features

- Sign in with a server address, username and password
- Home page with Continue watching, Next up and recent additions
- Movie and show libraries with sorting, plus search
- Seasons and episodes, watched and favorite toggles
- Plays original files with hardware decoding, HDR tone mapping and embedded or
  external subtitles
- Optional bitrate limit, which makes the server transcode
- Audio and subtitle selection, resume, and automatic next episode
- Progress is synced with the server

Music, live TV, books and photos aren't supported.

## Build

You need Rust 1.92 or later and a C compiler. To play video you also need
libmpv 2, which is loaded when the first video starts:

| Distribution  | Packages                         |
| ------------- | -------------------------------- |
| Arch          | `mpv base-devel`                 |
| Fedora        | `mpv-libs gcc`                   |
| Debian/Ubuntu | `libmpv2 build-essential`        |

```sh
cargo build --release
./target/release/jellyrust
```

Add `--features accessibility` for screen reader support.

## Player shortcuts

| Key                  | Action               |
| -------------------- | -------------------- |
| Space, K, click      | Play or pause        |
| Left / Right         | Seek 10 seconds      |
| J / L                | Seek 30 seconds      |
| Up / Down, scroll    | Volume               |
| F, double-click      | Full screen          |
| N                    | Next episode         |
| Esc                  | Leave                |

Elsewhere, `/` or Ctrl+F searches, Esc goes back and F5 refreshes. The side
buttons of a mouse, or Alt+Left and Alt+Right, go back and forward.

## Security

- The password is never stored. The access token is kept in
  `~/.config/jellyrust/config.json`, readable only by your user (mode 0600) but
  not encrypted. Signing out revokes it on the server.
- TLS certificates are always verified, for both the API and video. To use a
  private certificate authority, add it to the system's trust store.
- Addresses without a scheme use HTTPS unless they're on the local network, and
  the sign-in page warns before sending a password over plain HTTP to a remote
  server.
- Credentials are only sent to the server you signed in to. Redirects aren't
  followed once you're signed in, for the API or for video, and stream addresses
  pointing elsewhere are refused.
- mpv ignores your own mpv configuration and runs without scripts or yt-dlp.
  Streams can't refer to local files.
- IDs from the server are validated before being used in URLs or file names, and
  response and image sizes are limited.

## How it stays light

- Nothing is redrawn unless something changes, so an idle window uses no CPU.
- Only visible images are loaded. They're scaled by the server to the size on
  screen, decoded on worker threads and cached on disk (up to 256 MB).
- Libraries load a page at a time, and only visible rows are laid out.
- Video is drawn once per video frame, without copies through system memory on
  Wayland with VA-API.
- mpv and its 200 or so libraries are loaded for the first video, and the player
  is freed 10 seconds after the last one.
- Freed memory goes back to the system right away. See `src/memory.rs`.

Memory used by the app alone, with an AMD graphics card and a 1080p film:

| State                 | RAM   |
| --------------------- | ----- |
| Browsing              | 28 MB |
| Playing               | 94 MB |
| After closing a video | 58 MB |

Most of the 28 MB belongs to the OpenGL driver.

## Known limits

- Linux only.
- The screen is kept awake during playback on Wayland, but not on X11.

## Development

```sh
cargo test
cargo clippy --all-targets --all-features
cargo audit
```

`--features e2e` adds a scripted UI driver, described in `src/e2e.rs`. It also
disables sound. Don't ship builds that have it.
