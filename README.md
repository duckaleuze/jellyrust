<img src="assets/jellyrust.svg" width="112" alt="Jellyrust icon">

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

## Benchmarks

Compared with the official [Jellyfin Desktop](https://github.com/jellyfin/jellyfin-desktop)
2.1.0-pre2, installed natively.

![Speed: the window appears in 0.06 s instead of 0.37, the home page is loaded in 0.33 s instead of 1.52, video starts in 0.45 s instead of 0.49 and exits in 0.04 s instead of 0.11, and the app closes in 0.01 s instead of 0.06](assets/benchmark-speed.svg)

![Memory: 32 MB of RAM instead of 412 on the home page, 104 MB instead of 580 while playing, 67 MB instead of 562 after a video, and 142 MB of video memory instead of 231 while playing](assets/benchmark-memory.svg)

![Processor: 2.4% of a core instead of 8.6% while playing, 0.0% instead of 0.2% when idle, and 0.06 s of CPU time instead of 1.67 to open](assets/benchmark-cpu.svg)

<details>
<summary>How this was measured</summary>

- Averages of three runs on January 1, 2027, with an Intel i7-12700KF, a Radeon
  RX 9060 XT, CachyOS and a server on the local network.
- Both apps ran in the same 1280x800 virtual KWin session and resumed the same
  1080p HEVC HDR film at the same position, in its original quality.
- Opening, starting and exiting are timed from recordings of the screen, to
  within about 20 ms. Closing is timed until every process has ended.
- RAM is the proportional set size (PSS) of all the app's processes. "After a
  video" is 15 seconds after leaving it.
- Both had been opened before, so files were already cached. A first start after
  booting takes longer.
- Settings were left at their defaults. The official app then copies decoded
  video through system memory, which explains part of its CPU use.
- Sound was off for both, and Jellyrust was built with `--features e2e` to
  script it.

</details>

## Install

### 1. Install script (recommended)

    curl -fsSL https://raw.githubusercontent.com/duckaleuze/jellyrust/main/install.sh | sh

It downloads the latest release, checks it and installs it to `/usr/local`, so it asks for
your password. **To update, run the same command again.** To uninstall:

    curl -fsSL https://raw.githubusercontent.com/duckaleuze/jellyrust/main/install.sh | sh -s -- --remove

### 2. AppImage

Nothing to install, so it is also the one for read-only systems. Get it from the
[latest release](https://github.com/duckaleuze/jellyrust/releases/latest), make it executable and run it.
Not for Alpine Linux.

### 3. Binary

Get `Jellyrust-*.tar.gz` from the [latest release](https://github.com/duckaleuze/jellyrust/releases/latest),
unpack it and run `jellyrust`. On Alpine Linux, take the one ending in `-musl`.

### mpv

Playing video needs mpv's library, whichever way you install. It isn't included, which keeps the
download small and lets video use your system's own graphics drivers and codecs. Many systems have it already:

| | |
| --- | --- |
| Arch, CachyOS | `sudo pacman -S mpv` |
| Debian 12, Ubuntu 24.04 or newer | `sudo apt install libmpv2` |
| Fedora | `sudo dnf install mpv-libs` |
| Alpine Linux | `doas apk add mpv-libs` |

### Which file?

`x86_64` is for normal PCs (Intel and AMD). `aarch64` is for 64-bit ARM, such as a Raspberry Pi 4
or 5 with a 64-bit system (**needs testing**, see below). Both need glibc 2.35 or newer and OpenGL.
Wayland and X11 both work.

**Alpine Linux** has its own builds, for both kinds of computer, because it uses musl instead of glibc.
The install script picks the right one; it needs `curl` and `libgcc` (`doas apk add curl libgcc`).

GitHub builds and signs the releases from the code here ([how](.github/workflows/release.yml)).
To check a file you downloaded: `gh attestation verify FILE --repo duckaleuze/jellyrust`

### ARM users: please help test

The ARM version passes automatic tests on an ARM server, where its window opens, but nobody has
used it or played a video with it on a real ARM device yet. If you run it, please
[open an issue](https://github.com/duckaleuze/jellyrust/issues) and say whether it works, even if
everything is fine. Useful to include: your device, your distribution and desktop, whether the window
opens, whether video plays smoothly, and how much CPU it uses meanwhile. Hardware decoding is the
most likely to be missing.

## Build

Building needs Rust 1.92 or newer and a C compiler:

| | |
| --- | --- |
| Arch, CachyOS | `sudo pacman -S --needed git base-devel rust` |
| Debian 13, Ubuntu 24.04 | `sudo apt install git gcc libc6-dev rustup && rustup default stable` |
| Fedora | `sudo dnf install git gcc cargo` |
| Alpine Linux 3.25 | `doas apk add git build-base cargo` |

Then, in the source code:

    cargo run --release      try it without installing
    ./install.sh --build     build it and install that
    ./appimage.sh            make an AppImage (needs appimagetool)

Add `--features accessibility` to cargo for screen reader support.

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

Most of what's left on the home page belongs to the OpenGL driver.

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

## Credits

The Jellyfin logo in the benchmark charts belongs to the
[Jellyfin project](https://github.com/jellyfin/jellyfin-ux) and is licensed under
[CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). Jellyrust isn't
affiliated with Jellyfin.

## License

[GPL-3.0-or-later](LICENSE). This program comes with no warranty.
