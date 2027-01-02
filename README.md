<img src="assets/jellyrust.svg" width="112" alt="Jellyrust icon">

# Jellyrust

A fast, native Jellyfin client for Linux, Windows and Mac, written in Rust with
[egui](https://github.com/emilk/egui) and [libmpv](https://mpv.io). There is no
embedded browser: the interface is drawn with OpenGL, or Direct3D on Windows, and
mpv renders video directly into the same window.

![Home page with Continue watching, and rows of movie posters](assets/screenshots/home.webp)

**[Install](#install)** · **[Screenshots](#screenshots)** · **[Features](#features)** · **[Shortcuts](#shortcuts)** · **[Something wrong?](#something-wrong)** · **[Benchmarks](#benchmarks)** · **[Privacy and security](#privacy-and-security)** · **[Build](#build)** · **[What's new](CHANGELOG.md)**

## Install

| Your system | What to do |
| --- | --- |
| **Linux** | [Run the install script](#linux), or get the [AppImage](#other-ways-to-install-on-linux) |
| **Alpine Linux** | [Run the install script](#linux) too, after `doas apk add curl libgcc mpv-libs` |
| **Windows** 10 or newer | [Download the zip file](#windows) |
| **Mac** with Apple silicon, macOS 12 or newer | [Install with Homebrew, or download the zip file](#mac) |

On Linux and Windows there are versions for normal PCs (Intel and AMD) and 64-bit ARM. The Mac and ARM
versions are new and [need testing](#help-test-mac-and-arm).

### Linux

**1. Install Jellyrust.** To update later, run the same command again.

    curl -fsSL https://raw.githubusercontent.com/duckaleuze/jellyrust/main/install.sh | sh

It downloads the latest release, checks it and installs it to `/usr/local`, so it asks for your password.

<a name="mpv"></a>**2. Install mpv's library**, which plays the videos. Many systems have it already:

| | |
| --- | --- |
| Arch, CachyOS | `sudo pacman -S mpv` |
| Debian 12, Ubuntu 24.04 or newer | `sudo apt install libmpv2` |
| Fedora | `sudo dnf install mpv-libs` |
| Alpine Linux | `doas apk add mpv-libs` |

It isn't included, which keeps the download small and lets video use your system's own graphics
drivers and codecs.

**To uninstall:**

    curl -fsSL https://raw.githubusercontent.com/duckaleuze/jellyrust/main/install.sh | sh -s -- --remove

### Windows

1. Get the `windows` zip file from the [latest release](https://github.com/duckaleuze/jellyrust/releases/latest):
   `x86_64` for normal PCs, `arm64` for ARM ones, like those with a Snapdragon.
2. Right-click it and choose **Extract All**.
3. Open `jellyrust.exe` in the extracted folder.

Windows may say that it "protected your PC", because it doesn't know the program yet. Choose
**More info**, then **Run anyway**.

Everything is included, mpv too. To update, download the new version and replace the folder.

### Mac

Only for Macs with Apple silicon (M1 or newer). Everything is included, mpv too.

With [Homebrew](https://brew.sh):

```sh
brew install --cask duckaleuze/tap/jellyrust
```

Then open Jellyrust from your Applications folder. To update, run `brew upgrade --cask jellyrust`.

> [!NOTE]
> Jellyrust isn't notarized, which means that Apple hasn't checked it. So that it opens without a warning,
> [the Homebrew version](https://github.com/duckaleuze/homebrew-tap/blob/main/Casks/jellyrust.rb) removes the
> `com.apple.quarantine` mark that macOS puts on downloaded apps. If you'd rather approve the app yourself,
> use the zip file.

Without Homebrew:

1. Get the `macos` zip file from the [latest release](https://github.com/duckaleuze/jellyrust/releases/latest),
   open it and move Jellyrust to your Applications folder.
2. Open it. macOS will say that it can't verify Jellyrust, because the app isn't registered with Apple.
   Go to **System Settings > Privacy & Security**, scroll down and choose **Open Anyway**. You only have to
   do this once per version. Before macOS 15, right-click the app and choose **Open** instead.

To update, replace the app with the new one.

Either way, if macOS asks whether Jellyrust may find devices on your local network, choose **Allow**.
Otherwise it can't reach a server at home.

### Other ways to install on Linux

Both are in the [latest release](https://github.com/duckaleuze/jellyrust/releases/latest), and need
[mpv's library](#mpv) too.

- **AppImage:** nothing to install, so it's also the one for read-only systems. Make it executable and
  run it. Not for Alpine Linux.
- **Binary:** unpack `Jellyrust-*.tar.gz` and run `jellyrust`. On Alpine Linux, take the one ending in `-musl`.

<details>
<summary>Which file, what it needs, and how to check it</summary>

- `x86_64` is for normal PCs (Intel and AMD). `aarch64` is for 64-bit ARM, such as a Raspberry Pi 4 or 5
  with a 64-bit system.
- They need OpenGL and glibc 2.35 or newer. Wayland and X11 both work.
- Alpine Linux has its own builds because it uses musl instead of glibc. The install script picks the
  right one.
- GitHub builds and signs the releases from the code here ([how](.github/workflows/release.yml)). To check
  a file you downloaded, on any system: `gh attestation verify FILE --repo duckaleuze/jellyrust`

</details>

## Screenshots

![Playing a film, with a preview picture above the seek bar](assets/screenshots/player.webp)

| | |
| --- | --- |
| ![A show with its episodes](assets/screenshots/show.webp) | ![Skip intro button at the start of an episode](assets/screenshots/skip.webp) |
| ![The settings window, with themes, accent color and rounded corners](assets/screenshots/settings.webp) | ![The home page in four themes: Tokyo Night, Rosé Pine Dawn, Gruvbox and Dracula](assets/screenshots/themes.webp) |

They show [Blender's free films](#credits-and-license).

## Features

**Library**

- Continue watching, Next up and recent additions
- Movies and shows with search, sorting, and watched and favorite toggles
- Sign in with your password or [Quick Connect](https://jellyfin.org/docs/general/server/quick-connect/)
- 24 themes, including Catppuccin, Tokyo Night, Dracula, Gruvbox, Rosé Pine and Nord, with any accent
  color, and round or square corners

**Player**

- Plays original files with hardware decoding and HDR tone mapping, or transcoded by the
  server with a bitrate limit
- Audio and subtitle selection, with embedded or external subtitles
- Playback speed, subtitle size and subtitle delay
- Resume, automatic next episode, and progress synced with the server
- Buttons to skip intros, recaps and credits, and preview pictures on the seek bar

Skip buttons and previews depend on your server. Skipping needs a plugin that finds the intros, such as
Intro Skipper, and previews need trickplay images, which you can turn on for each library.

Music, live TV, books and photos aren't supported.

## Shortcuts

| While watching | |
| --- | --- |
| Space, K, click | Play or pause |
| Left / Right | Seek 10 seconds |
| J / L | Seek 30 seconds |
| Up / Down, scroll | Volume |
| F, double-click | Full screen |
| S | Skip intro, recap or credits |
| N | Next episode |
| `[` / `]` | Slower or faster |
| Z / X | Subtitles earlier or later |
| Esc | Leave |

| Elsewhere | |
| --- | --- |
| `/`, Ctrl+F | Search |
| Esc | Go back |
| Alt+Left / Alt+Right, side buttons of a mouse | Back and forward |
| F5 | Refresh |

## Something wrong?

1. Use Jellyrust until the problem happens. If it crashed, just open it again.
2. Open the settings, at the bottom left, go to **About** and choose **Save report**. It writes a text file to your
   downloads folder.
3. [Open an issue](https://github.com/duckaleuze/jellyrust/issues), say what happened and attach the file.

The report has memory and processor use, your system and graphics card, how the latest video was decoded,
recent problems and the last crash. Addresses, user names, titles and sign-in tokens are left out. Have a
look before sharing it; Jellyrust never sends it by itself.

### Help test Mac and ARM

Both pass automatic tests, but have hardly been used on real devices. If you run one, please
[open an issue](https://github.com/duckaleuze/jellyrust/issues) and say whether it works, even if
everything is fine. Useful to include: your device, whether video plays smoothly and with sound, and a
report saved after watching something for a few minutes.

### Known limits

- On Linux, the screen is kept awake during playback on Wayland, but not on X11.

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

<details>
<summary>How it stays light</summary>

- Nothing is redrawn unless something changes, so an idle window uses no CPU.
- Only visible images are loaded. They're scaled by the server to the size on
  screen, decoded on worker threads and cached on disk (up to 256 MB).
- Libraries load a page at a time, and only visible rows are laid out.
- Video is drawn once per video frame, without copies through system memory on
  Windows, and on Wayland with VA-API.
- mpv and its 200 or so libraries are loaded for the first video, and the player
  is freed 10 seconds after the last one.
- Freed memory goes back to the system right away. See `src/memory.rs`.

Most of what's left on the home page belongs to the graphics driver.

</details>

## Privacy and security

- Jellyrust only talks to your server, and once a day to GitHub, to ask for the newest version number.
  Nothing about you or your server is sent. To turn that off, turn off **Tell me about new versions** in the
  settings, under **About**.
- The password is never stored. The access token is kept in
  `~/.config/jellyrust/config.json`, readable only by your user (mode 0600) but
  not encrypted. On Windows it's in `%APPDATA%\jellyrust`, inside your user
  profile, and on a Mac in `~/Library/Application Support/jellyrust`. Signing out revokes it on the server.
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

## Build

Building needs Rust 1.95 or newer and a C compiler:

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

On Windows, install [Rust](https://rustup.rs) and [Git](https://git-scm.com), and run `./windows.sh` in
Git Bash. It makes the zip file.

On a Mac, install [Rust](https://rustup.rs) and Xcode, and run `./macos.sh`, which makes the zip file.

On Linux, add `--features accessibility` to cargo for screen reader support.

### Development

```sh
cargo test
cargo clippy --all-targets --all-features
cargo audit
```

`--features e2e` adds a scripted UI driver, described in `src/e2e.rs`. It also
disables sound. Don't ship builds that have it.

## How it was made

Jellyrust was made with the help of AI. It's tested against a real Jellyfin server, and the
code is all here to read. If something looks wrong, please
[open an issue](https://github.com/duckaleuze/jellyrust/issues).

## Credits and license

Jellyrust is licensed under [GPL-3.0-or-later](LICENSE) and comes with no warranty.

The Jellyfin logo in the benchmark charts belongs to the
[Jellyfin project](https://github.com/jellyfin/jellyfin-ux) and is licensed under
[CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). Jellyrust isn't
affiliated with Jellyfin.

The text is in [Noto Sans](https://github.com/notofonts/latin-greek-cyrillic), licensed under the
[SIL Open Font License](assets/fonts/OFL.txt).

The screenshots show films by the [Blender Foundation](https://studio.blender.org/films/), cropped and
resized: Big Buck Bunny, Sintel, Tears of Steel and Caminandes
([CC BY 3.0](https://creativecommons.org/licenses/by/3.0/)), and Elephants Dream, Cosmos Laundromat, Spring,
Coffee Run and Wing It! ([CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)). They aren't included
with Jellyrust.
