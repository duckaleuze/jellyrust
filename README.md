<div align="center">

<img src="assets/jellyrust.svg" width="128" alt="">

# Jellyrust

**Your Jellyfin movies and shows, in a fast and light desktop app.**

<a href="#linux"><img src="assets/button-linux.svg" height="44" alt="Get it for Linux"></a>&nbsp;
<a href="#windows"><img src="assets/button-windows.svg" height="44" alt="Get it for Windows"></a>&nbsp;
<a href="#mac"><img src="assets/button-mac.svg" height="44" alt="Get it for Mac"></a>

<br>

<p><img src="assets/screenshots/home.webp" alt="Home page with Continue watching, and rows of movie posters"></p>

</div>

## What you get

<table>
<tr>
<td width="50%" align="center"><img src="assets/screenshots/player.webp" alt="Playing a film, with a preview picture above the seek bar"><br><b>Original quality</b><br>Hardware decoding, HDR and seek bar previews</td>
<td width="50%" align="center"><img src="assets/screenshots/skip.webp" alt="Skip intro button at the start of an episode"><br><b>Skip the intro</b><br>Recaps and credits too, then the next episode</td>
</tr>
<tr>
<td width="50%" align="center"><img src="assets/screenshots/show.webp" alt="A show with its episodes"><br><b>Always in sync</b><br>Continue on any device, right where you stopped</td>
<td width="50%" align="center"><img src="assets/screenshots/themes.webp" alt="The home page in four themes"><br><b>Make it yours</b><br>24 themes, any accent color, round or square corners</td>
</tr>
</table>

Also: audio tracks, subtitles with size and delay, playback speed, search, favorites, Quick Connect and
[keyboard shortcuts](docs/shortcuts.md). Skip buttons and previews [depend on your server](docs/help.md#skip-buttons-and-previews).
Music, live TV, books and photos aren't supported.

<sub>The pictures show [Blender's free films](docs/credits.md).</sub>

## Light on your computer

<img src="assets/compare.svg" alt="Memory on the home page: Jellyrust 32 MB, Jellyfin Desktop 412 MB. Memory while playing: 104 MB and 580 MB. Time to open: 0.06 and 0.37 seconds.">

Nothing runs in a browser: Jellyrust is written in Rust and plays video with [mpv](https://mpv.io).
[How it was measured](docs/benchmarks.md)

## Install

### Linux

```sh
curl -fsSL https://raw.githubusercontent.com/duckaleuze/jellyrust/main/install.sh | sh
```

<a name="mpv"></a>Videos need [mpv's library](docs/install.md#mpv), which many systems already have. There's also an
[AppImage and a plain program](docs/install.md#other-ways).

### Windows

For Windows 10 or newer. Get the `windows` zip file from the [latest release](https://github.com/duckaleuze/jellyrust/releases/latest), extract it and open
`jellyrust.exe`. If Windows warns you, choose **More info**, then **Run anyway**.

### Mac

For Apple silicon (M1 or newer) and macOS 12 or newer, with [Homebrew](https://brew.sh):

```sh
brew install --cask duckaleuze/tap/jellyrust
```

The app isn't notarized by Apple, so this removes macOS's download mark from it. There's also a
[zip file](docs/install.md#mac).

There are Linux and Windows versions for ARM too. They and the Mac version are new, so please
[say whether they work for you](docs/help.md#help-test-mac-and-arm).

---

<div align="center">

[What's new](CHANGELOG.md) · [Get help](docs/help.md) · [Privacy](docs/privacy.md) · [Build](docs/build.md) · [Credits](docs/credits.md)

Made with the help of AI. Free software under the [GPL-3.0-or-later](LICENSE), not affiliated with Jellyfin.

</div>
