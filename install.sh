#!/bin/sh
# Install Jellyrust under /usr/local, or update it to the latest release:
#
#   curl -fsSL https://raw.githubusercontent.com/duckaleuze/jellyrust/main/install.sh | sh
#
#   ... | sh -s -- --remove    uninstall
#   ./install.sh --build       build from this source code instead of downloading
set -eu

releases=${JELLYRUST_RELEASES:-https://github.com/duckaleuze/jellyrust/releases}
entry=/usr/local/share/applications/jellyrust.desktop
files="/usr/local/bin/jellyrust
$entry
/usr/local/share/icons/hicolor/scalable/apps/jellyrust.svg"

fail() {
    echo "$1" >&2
    exit 1
}

root() {
    if [ "$(id -u)" = 0 ]; then "$@"
    elif command -v sudo >/dev/null; then sudo "$@"
    else doas "$@"; fi
}

remove() {
    echo "$files" | while read -r f; do
        if [ -e "$f" ]; then root rm -f "$f" </dev/null; fi
    done
    echo "Removed. Your sign-in and settings are still in ~/.config/jellyrust"
}

# Leaves the files to install in $from.
download() {
    arch=$(uname -m)
    case $arch in
    x86_64 | aarch64) ;;
    arm64) arch=aarch64 ;;
    *) fail "There is no download for $arch. Get the source code and run ./install.sh --build" ;;
    esac
    libc=$(getconf GNU_LIBC_VERSION 2>/dev/null | cut -d' ' -f2) || true
    musl=
    if [ -z "$libc" ] && [ -e "/lib/ld-musl-$arch.so.1" ]; then
        musl=-musl # Alpine Linux, which has its own download.
    elif [ -z "$libc" ] || [ "$(printf '%s\n' 2.35 "$libc" | sort -V | head -n 1)" != 2.35 ]; then
        fail "The download needs glibc 2.35 or newer. This system has ${libc:-another C library}.
Get the source code and run ./install.sh --build"
    fi

    new=${JELLYRUST_VERSION:-$(curl -fsSLI -o /dev/null -w '%{url_effective}' "$releases/latest" | sed -n 's|.*/v||p')}
    [ -n "$new" ] || fail "Could not find the latest version."
    if [ "$old" = "$new" ]; then
        echo "Jellyrust $old is already the latest version."
        check_mpv
        exit
    fi

    name="Jellyrust-$new-$arch$musl"
    echo "Downloading Jellyrust $new..."
    cd "$tmp"
    curl -fsSLO "$releases/download/v$new/$name.tar.gz"
    curl -fsSLO "$releases/download/v$new/$name.tar.gz.sha256"
    sha256sum -c "$name.tar.gz.sha256" >/dev/null || fail "The download is damaged. Please try again."
    tar -xzof "$name.tar.gz"
    from="$tmp/$name"
}

build() {
    cd "$(dirname "$0")"
    [ -f Cargo.toml ] || fail "--build only works from the source code."
    cargo build --release --locked
    cp "${CARGO_TARGET_DIR:-target}/release/jellyrust" assets/jellyrust.desktop assets/jellyrust.svg "$tmp/"
    from=$tmp
    new=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
}

# Jellyrust starts without mpv, but can't play anything.
check_mpv() {
    if PATH="$PATH:/sbin:/usr/sbin" ldconfig -p 2>/dev/null | grep -q 'libmpv\.so\.2 '; then return; fi
    if [ -e /etc/alpine-release ] && [ -e /usr/lib/libmpv.so.2 ]; then return; fi
    if command -v pacman >/dev/null; then how="sudo pacman -S mpv"
    elif command -v apt >/dev/null; then how="sudo apt install libmpv2"
    elif command -v dnf >/dev/null; then how="sudo dnf install mpv-libs"
    elif command -v apk >/dev/null; then how="doas apk add mpv-libs"
    else how="install mpv 0.35 or newer"; fi
    echo "
One thing is missing: playing video needs mpv's library. To get it:

    $how"
}

# Everything is in functions, so nothing runs if only part of this arrives.
main() {
    if [ "${1:-}" = --remove ]; then
        remove
        exit
    fi
    case ${1:-} in
    "" | --build) ;;
    *) fail "Unknown option: $1. There are --build and --remove." ;;
    esac
    [ "$(id -u)" = 0 ] || command -v sudo >/dev/null || command -v doas >/dev/null || fail "This needs sudo or doas."
    old=
    if [ -e /usr/local/bin/jellyrust ]; then
        [ -e "$entry" ] || fail "/usr/local/bin/jellyrust wasn't installed by this script. Nothing was changed."
        old=$(/usr/local/bin/jellyrust --version 2>/dev/null | cut -d' ' -f2) || true
    fi
    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT
    if [ "${1:-}" = --build ]; then build; else download; fi
    if [ -n "${musl:-}" ] && ! "$from/jellyrust" --version >/dev/null 2>&1; then
        fail "Nothing was installed, because Jellyrust needs a few libraries first. To get them:

    doas apk add libgcc mpv-libs"
    fi
    out=$("$from/jellyrust" --version 2>&1) || fail "Nothing was installed, because Jellyrust doesn't run on this system:
$out"

    root install -Dm755 "$from/jellyrust" /usr/local/bin/jellyrust ||
        fail "Could not write to /usr/local. If this system is read-only, use the AppImage: $releases/latest"
    root install -Dm644 "$from/jellyrust.desktop" "$entry"
    root install -Dm644 "$from/jellyrust.svg" /usr/local/share/icons/hicolor/scalable/apps/jellyrust.svg
    root gtk-update-icon-cache -qtf /usr/local/share/icons/hicolor 2>/dev/null || true

    if [ -n "$old" ] && [ "$old" != "$new" ]; then
        echo "Updated Jellyrust from $old to $new. If it is open, close it and open it again."
    else
        echo "Installed Jellyrust $new. Start it from the menu or run: jellyrust"
    fi
    check_mpv
}

main "$@"
