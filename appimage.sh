#!/bin/sh
# Build dist/Jellyrust-VERSION-ARCH.AppImage, a .tar.gz with the plain program
# (which install.sh downloads) and their SHA-256 files, for this computer's
# architecture. Needs what building needs, plus appimagetool (set APPIMAGETOOL to
# its path, and RUNTIME to a runtime file to work offline).
# The result runs on systems with the same or a newer glibc than this one, so
# build it on an old distribution. libmpv isn't included.
set -eu
cd "$(dirname "$0")"

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
arch=$(uname -m)
name="Jellyrust-$version-$arch"
target=${CARGO_TARGET_DIR:-target}
dir="$target/AppDir"

cargo build --release --locked

rm -rf "$dir"
install -Dm755 "$target/release/jellyrust" "$dir/usr/bin/jellyrust"
install -Dm644 assets/jellyrust.desktop "$dir/usr/share/applications/jellyrust.desktop"
install -Dm644 assets/jellyrust.svg "$dir/usr/share/icons/hicolor/scalable/apps/jellyrust.svg"
install -Dm644 LICENSE "$dir/usr/share/doc/jellyrust/LICENSE"
install -Dm644 assets/fonts/OFL.txt "$dir/usr/share/doc/jellyrust/libraries/NotoSans/OFL.txt"
cp assets/jellyrust.desktop assets/jellyrust.svg "$dir/"
ln -s jellyrust.svg "$dir/.DirIcon"
ln -s usr/bin/jellyrust "$dir/AppRun"

# Licences of the libraries and fonts built in.
cargo tree --locked -e normal --prefix none --format '{p}' | sort -u | while read -r crate ver _; do
    ver=${ver#v}
    for f in "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/"$crate-$ver"/LICEN[SC]E* \
        "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/"$crate-$ver"/COPYING* \
        "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/"$crate-$ver"/fonts/*.txt; do
        if [ -f "$f" ]; then
            install -Dm644 "$f" "$dir/usr/share/doc/jellyrust/libraries/$crate-$ver/$(basename "$f")"
        fi
    done
done

# The plain program, for install.sh and by hand. Without "linux" in the name, so that stores that look for
# a Linux download keep taking the AppImage.
rm -rf "${target:?}/$name"
mkdir -p "$target/$name" dist
cp "$dir/usr/bin/jellyrust" LICENSE assets/jellyrust.desktop assets/jellyrust.svg "$target/$name/"
cp -r "$dir/usr/share/doc/jellyrust/libraries" "$target/$name/licenses"
tar -czf "dist/$name.tar.gz" --owner=0 --group=0 -C "$target" "$name"

ARCH="$arch" "${APPIMAGETOOL:-appimagetool}" --no-appstream ${RUNTIME:+--runtime-file "$RUNTIME"} "$dir" "dist/$name.AppImage"
cd dist
for f in "$name.AppImage" "$name.tar.gz"; do
    sha256sum "$f" > "$f.sha256"
    cat "$f.sha256"
done
