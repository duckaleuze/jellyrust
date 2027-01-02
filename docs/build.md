# Build Jellyrust

[Back to Jellyrust](../README.md)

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

## Development

```sh
cargo test
cargo clippy --all-targets --all-features
cargo audit
```

`--features e2e` adds a scripted UI driver, described in `src/e2e.rs`. It also
disables sound. Don't ship builds that have it.
