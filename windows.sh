#!/bin/sh
# Build dist/Jellyrust-VERSION-windows-ARCH.zip, with the program and mpv's library,
# and its SHA-256 file. Run it on Windows in Git Bash, with Rust and Visual Studio's
# C++ tools. ARCH is this computer's architecture.
set -eu
cd "$(dirname "$0")"

# The official library, in the variant licensed under the LGPL.
mpv=0.42.0
case $(rustc -vV | sed -n 's/^host: //p') in
    x86_64-pc-windows-*)
        arch=x86_64 mpv_arch=x86_64
        sum=8e5f77430efc53ef175804ba6618527e3af0448a0dcabf04d3cc72659d1a6fce ;;
    aarch64-pc-windows-*)
        arch=arm64 mpv_arch=aarch64
        sum=e5092a8ec0878127fcac2c33d15c566c569bd9dcf13cee4829ae91a2770abbcb ;;
    *) echo "This only works on Windows." >&2; exit 1 ;;
esac

version=$(sed -n 's/^version = "\(.*\)".*/\1/p' Cargo.toml | head -n 1)
name="Jellyrust-$version-windows-$arch"
dir="target/$name"

# Windows' own tar, which can read and write zip files.
tar="$(cygpath -u "$SYSTEMROOT")/System32/tar.exe"

mkdir -p target/mpv dist
zip="libmpv-v$mpv-$mpv_arch-w64-mingw32-lgpl.zip"
[ -e "target/mpv/$zip" ] ||
    curl -fsSL -o "target/mpv/$zip" "https://github.com/mpv-player/mpv/releases/download/v$mpv/$zip"
echo "$sum  target/mpv/$zip" | sha256sum -c
"$tar" -xf "target/mpv/$zip" -C target/mpv libmpv-2.dll LICENSE.LGPL

cargo build --release --locked

rm -rf "$dir"
mkdir -p "$dir/licenses/mpv" "$dir/licenses/NotoSans"
cp assets/fonts/OFL.txt "$dir/licenses/NotoSans/"
cp target/release/jellyrust.exe target/mpv/libmpv-2.dll "$dir/"
cp LICENSE "$dir/LICENSE.txt"
cp target/mpv/LICENSE.LGPL "$dir/licenses/mpv/LICENSE.LGPL.txt"
cat > "$dir/README.txt" <<EOF
Jellyrust $version for Windows

Extract the whole folder, then open jellyrust.exe. Keep libmpv-2.dll next to it.
To update, replace this folder with the new one. Your sign-in and settings are kept.
To uninstall, delete this folder, %APPDATA%\\jellyrust and %LOCALAPPDATA%\\jellyrust.

Problems and source code: https://github.com/duckaleuze/jellyrust

libmpv-2.dll is mpv $mpv, unmodified, under the GNU LGPL. It includes FFmpeg and other
libraries. Its source code and how it's built:
https://github.com/mpv-player/mpv/releases/tag/v$mpv
EOF

# Licences of the libraries and fonts built in.
cargo=$(cygpath -u "${CARGO_HOME:-$USERPROFILE/.cargo}")
cargo tree --locked -e normal --prefix none --format '{p}' | tr -d '\r' | sort -u | while read -r crate ver _; do
    ver=${ver#v}
    for f in "$cargo"/registry/src/*/"$crate-$ver"/LICEN[SC]E* "$cargo"/registry/src/*/"$crate-$ver"/COPYING* \
        "$cargo"/registry/src/*/"$crate-$ver"/fonts/*.txt; do
        if [ -f "$f" ]; then
            mkdir -p "$dir/licenses/$crate-$ver"
            cp "$f" "$dir/licenses/$crate-$ver/"
        fi
    done
done

rm -f "dist/$name.zip"
"$tar" -a -cf "dist/$name.zip" -C target "$name"
cd dist
sha256sum "$name.zip" | sed 's/ \*/  /' | tee "$name.zip.sha256"
