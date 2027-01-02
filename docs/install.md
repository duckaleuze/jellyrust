# Install Jellyrust

[Back to Jellyrust](../README.md)

**[Linux](#linux)** · **[Windows](#windows)** · **[Mac](#mac)** · **[Which file, and how to check it](#which-file-and-how-to-check-it)**

There are versions for normal PCs (Intel and AMD) and 64-bit ARM, and for Macs with Apple silicon. The Mac
and ARM versions are new and [need testing](help.md#help-test-mac-and-arm).

## Linux

**1. Install Jellyrust.** To update later, run the same command again.

    curl -fsSL https://raw.githubusercontent.com/duckaleuze/jellyrust/main/install.sh | sh

It downloads the latest release, checks it and installs it to `/usr/local`, so it asks for your password.
On Alpine Linux, run `doas apk add curl libgcc mpv-libs` first.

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

### Other ways

Both are in the [latest release](https://github.com/duckaleuze/jellyrust/releases/latest), and need
[mpv's library](#mpv) too.

- **AppImage:** nothing to install, so it's also the one for read-only systems. Make it executable and
  run it. Not for Alpine Linux.
- **Binary:** unpack `Jellyrust-*.tar.gz` and run `jellyrust`. On Alpine Linux, take the one ending in `-musl`.

You can also [build it yourself](build.md).

## Windows

For Windows 10 or newer.

1. Get the `windows` zip file from the [latest release](https://github.com/duckaleuze/jellyrust/releases/latest):
   `x86_64` for normal PCs, `arm64` for ARM ones, like those with a Snapdragon.
2. Right-click it and choose **Extract All**.
3. Open `jellyrust.exe` in the extracted folder.

Windows may say that it "protected your PC", because it doesn't know the program yet. Choose
**More info**, then **Run anyway**.

Everything is included, mpv too. To update, download the new version and replace the folder.

## Mac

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

## Which file, and how to check it

- On Linux, `x86_64` is for normal PCs (Intel and AMD). `aarch64` is for 64-bit ARM, such as a Raspberry Pi 4 or 5
  with a 64-bit system.
- The Linux versions need OpenGL and glibc 2.35 or newer. Wayland and X11 both work.
- Alpine Linux has its own builds because it uses musl instead of glibc. The install script picks the
  right one.
- GitHub builds and signs the releases from the code here ([how](../.github/workflows/release.yml)). To check
  a file you downloaded, on any system: `gh attestation verify FILE --repo duckaleuze/jellyrust`
