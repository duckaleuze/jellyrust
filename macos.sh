#!/bin/sh
# Build dist/Jellyrust-VERSION-macos-arm64.zip, with the app and mpv's library inside,
# and its SHA-256 file. Run it on a Mac with Apple silicon, with Rust and Xcode.
set -eu
cd "$(dirname "$0")"

[ "$(uname -sm)" = "Darwin arm64" ] || { echo "This only works on Macs with Apple silicon." >&2; exit 1; }
export MACOSX_DEPLOYMENT_TARGET=12.0

version=$(sed -n 's/^version = "\(.*\)".*/\1/p' Cargo.toml | head -n 1)
name="Jellyrust-$version-macos-arm64"
dir="target/$name"
app="$dir/Jellyrust.app"
mpv=target/mpv
mkdir -p "$mpv/parts" dist

# mpv 0.42.0 from MPVKit 1.1.1, in the variant licensed under the LGPL. It comes as
# separate static libraries, with a SHA-256 for each.
parts=$(cat <<'EOF'
593283be2a90f7fd66f6e6ed331b2f099cf403e0926fe3b4ac09a7062b793965 openssl-build/releases/download/3.3.5/Libcrypto.xcframework.zip
ff5ffd43d015d7285fd37e4a3145b25cbd8d2842740bd629a711c299a20e226a openssl-build/releases/download/3.3.5/Libssl.xcframework.zip
ad33c7a08f4cdcb9924c8f0e6d9a054dad33d7794b97667bf8b6fb2b236ae585 gnutls-build/releases/download/3.8.11/gmp.xcframework.zip
0fdf3ebf8bd7b8bc8eee837cf27261cb4c52ae520b6576a2f468656aa1691e02 gnutls-build/releases/download/3.8.11/nettle.xcframework.zip
25727c9fa67287fa0a4f4722f88bb8be669b23cd7e837e2d00870eb8a25d3f27 gnutls-build/releases/download/3.8.11/hogweed.xcframework.zip
3dbec5809339189bf9679e218c6cff387ebf8fb72745927835afc2678f5c9f4d gnutls-build/releases/download/3.8.11/gnutls.xcframework.zip
940d9833cf4477d0a260d9f2b4066125bc0ff7bbc111ac3c90e774765b77a559 libass-build/releases/download/0.17.5/Libunibreak.xcframework.zip
496ca62488530e14b1e4624d20ee2b237c0bd675cd70c19da578a5768302d02d libass-build/releases/download/0.17.5/Libfreetype.xcframework.zip
bc15e097b892f2f90424e4a27ba287070cc2f98a74a4da10e6d2481d15cf5ff9 libass-build/releases/download/0.17.5/Libfribidi.xcframework.zip
aa8e0b9ca0387dac74e3e93c86e34d11982bb013b28022d0e6966a8427a35b2e libass-build/releases/download/0.17.5/Libharfbuzz.xcframework.zip
3f4c576d2818ceb4544aa2a20e1f55846511c5e706fd19adc3ea9fd842270498 libass-build/releases/download/0.17.5/Libass.xcframework.zip
bc037d34e2b0b5ab7f202fb371f5fb298136cc66fdf406c2172185d06f53f18d libbluray-build/releases/download/1.4.0/Libbluray.xcframework.zip
bd5256081486d16c51c868d755bf70266c424b54c895269580de44ec6707f789 libuavs3d-build/releases/download/1.2.1-fix/Libuavs3d.xcframework.zip
e693e239808350868e79c5448ef9f02e2716bc822dd8632a41a368a1eae5ca7d libdovi-build/releases/download/3.3.2/Libdovi.xcframework.zip
758047b615708575b580eb960a2d083f760a29dc462d6eaa360416c946ce433b libshaderc-build/releases/download/2025.5.0/Libshaderc_combined.xcframework.zip
dc0dce0606f6ab6841a8ec5a6bd4448e2f3ef00661a050460f806c9393dc6982 lcms2-build/releases/download/2.17.0/lcms2.xcframework.zip
91ac15e77a4c26e69234c0f5e6c727a900c157fdcb62504eb8ec2f800dde627f libplacebo-build/releases/download/7.387.0/Libplacebo.xcframework.zip
d1a32ae6a1f0193e9f05c44c9176844af7f6d2a58cb33843f6f1b8dfd9224083 libdav1d-build/releases/download/1.5.3/Libdav1d.xcframework.zip
e597b100ea857e45dacad62672009a6370b0964ce1c39d0af79863708934b985 MPVKit/releases/download/1.1.1/Libavcodec.xcframework.zip
dacf84b1f6f7254ed73913b7d5db6f4ee6bfae3a8f6b0c49480cd76db47749eb MPVKit/releases/download/1.1.1/Libavdevice.xcframework.zip
1cfb7753d4b22a6e16ad25e575a3ad1d6c8198bd853d5b91e41e356bd35551f9 MPVKit/releases/download/1.1.1/Libavformat.xcframework.zip
aebc37aa113344c4f153614e6f54ca605343b936f56dde4caaa4179be21a5091 MPVKit/releases/download/1.1.1/Libavfilter.xcframework.zip
116a9a04bd6b5ff806bf81bfbf9522d9574a22fe734f79b9091afc1ae3c41e36 MPVKit/releases/download/1.1.1/Libavutil.xcframework.zip
5bce241b231e006c31abb3023082b7b7474f8201bb126dfa93fc929ddf3aaef4 MPVKit/releases/download/1.1.1/Libswresample.xcframework.zip
d81d4604a1020d4748e348d5316b4ab94efa04dced90a20fdd82a31ec99cd197 MPVKit/releases/download/1.1.1/Libswscale.xcframework.zip
ea4f548a230a755e059144657cc9e2ff563c1cdeae03974c38f8b6e1a40303fb libuchardet-build/releases/download/0.0.8/Libuchardet.xcframework.zip
3a171ef1627fb88260893dc452f989bd93dd8510814771ba3aff7753470d3f3e libluajit-build/releases/download/2.1.0-fix/Libluajit.xcframework.zip
260b538f948e077afc1516b44ae3a4849651ceb4ee501392c54108b748398305 MPVKit/releases/download/1.1.1/Libmpv.xcframework.zip
EOF
)
if [ ! -e "$mpv/libmpv.2.dylib" ]; then
    echo "$parts" | while read -r sum path; do
        file="$mpv/parts/${path##*/}"
        [ -e "$file" ] || curl -fsSL --retry 3 -o "$file" "https://github.com/mpvkit/$path"
        echo "$sum  $file" | shasum -a 256 -c - >/dev/null
        unzip -qo "$file" '*/macos-*' -d "$mpv/parts"
    done
    set --
    for framework in "$mpv"/parts/*.xcframework/macos-*/*.framework; do
        library=$(basename "$framework" .framework)
        set -- "$@" "$framework/$library"
    done
    # One library with only mpv's own functions visible. What they don't use is left out.
    swift="$(dirname "$(xcrun -f swiftc)")/../lib/swift/macosx"
    sdk=$(xcrun --show-sdk-path)
    for framework in AppKit AudioToolbox AudioUnit AVFoundation Carbon Cocoa CoreAudio CoreFoundation CoreGraphics \
        CoreMedia CoreText CoreVideo Foundation IOKit IOSurface MediaPlayer Metal OpenGL QuartzCore Security \
        SystemConfiguration VideoToolbox; do
        set -- "$@" -framework "$framework"
    done
    # Jellyrust has mpv draw with OpenGL, so Vulkan and its 10 MB translator stay out. These
    # take its place, and only say that there is no Vulkan.
    cat > "$mpv/parts/no-vulkan.c" <<'EOF'
#include <stddef.h>
int vkCreateMetalSurfaceEXT(void) { return -3; }
int vkEnumeratePhysicalDevices(void) { return -3; }
void *vkGetInstanceProcAddr(void) { return NULL; }
void vkGetPhysicalDeviceProperties2(void) {}
void vkGetPhysicalDeviceQueueFamilyProperties2(void) {}
EOF
    clang -arch arm64 -O2 -c -o "$mpv/parts/no-vulkan.o" "$mpv/parts/no-vulkan.c"
    set -- "$mpv/parts/no-vulkan.o" "$@"
    clang++ -arch arm64 -dynamiclib -o "$mpv/libmpv.2.dylib" -install_name @rpath/libmpv.2.dylib \
        -Wl,-dead_strip -Wl,-x -Wl,-exported_symbol,'_mpv_*' -Wl,-u,_mpv_create -Wl,-u,_mpv_render_context_create \
        $(nm -gjU "$mpv"/parts/Libmpv.xcframework/macos-*/Libmpv.framework/Libmpv -arch arm64 2>/dev/null |
            grep '^_mpv_' | sort -u | sed 's/^/-Wl,-u,/') \
        "$@" -L"$swift" -L"$sdk/usr/lib/swift" -lbz2 -liconv -lexpat -lresolv -lxml2 -lz
fi

cargo build --release --locked

rm -rf "$dir"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Frameworks" "$app/Contents/Resources/licenses/NotoSans"
cp assets/fonts/OFL.txt "$app/Contents/Resources/licenses/NotoSans/"
cp target/release/jellyrust "$app/Contents/MacOS/"
cp "$mpv/libmpv.2.dylib" "$app/Contents/Frameworks/"
cp assets/jellyrust.icns "$app/Contents/Resources/"
cp LICENSE "$app/Contents/Resources/LICENSE.txt"
cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>Jellyrust</string>
    <key>CFBundleDisplayName</key><string>Jellyrust</string>
    <key>CFBundleIdentifier</key><string>io.github.duckaleuze.jellyrust</string>
    <key>CFBundleExecutable</key><string>jellyrust</string>
    <key>CFBundleIconFile</key><string>jellyrust</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>LSMinimumSystemVersion</key><string>$MACOSX_DEPLOYMENT_TARGET</string>
    <key>LSApplicationCategoryType</key><string>public.app-category.video</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSLocalNetworkUsageDescription</key>
    <string>Jellyrust connects to your Jellyfin server, which may be on your network.</string>
</dict>
</plist>
EOF
plutil -lint "$app/Contents/Info.plist"

# Licences of the libraries and fonts built in.
cargo tree --locked -e normal --prefix none --format '{p}' | sort -u | while read -r crate ver _; do
    ver=${ver#v}
    for f in "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/"$crate-$ver"/LICEN[SC]E* \
        "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/"$crate-$ver"/COPYING* \
        "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/"$crate-$ver"/fonts/*.txt; do
        if [ -f "$f" ]; then
            mkdir -p "$app/Contents/Resources/licenses/$crate-$ver"
            cp "$f" "$app/Contents/Resources/licenses/$crate-$ver/"
        fi
    done
done
cat > "$app/Contents/Resources/licenses/mpv.txt" <<EOF
libmpv.2.dylib is mpv 0.42.0, unmodified but without Vulkan, with FFmpeg and other libraries, under the
GNU LGPL version 3 or later. It's linked from the libraries of MPVKit 1.1.1, which also
has the source code and how they're built: https://github.com/mpvkit/MPVKit/tree/1.1.1
macos.sh in Jellyrust's source code puts them together.
EOF

# Apple silicon only runs signed programs. This signature says nothing about who made it.
codesign --force --sign - "$app/Contents/Frameworks/libmpv.2.dylib"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"

cat > "$dir/READ ME FIRST.txt" <<EOF
Jellyrust $version for Macs with Apple silicon (macOS 12 or newer)

1. Move Jellyrust to your Applications folder and open it.
2. macOS will say that it can't verify Jellyrust, because the app isn't registered with
   Apple. Open System Settings > Privacy & Security, scroll down and choose Open Anyway.
   You only have to do this once. (Before macOS 15: right-click the app and choose Open.)
3. If macOS asks whether Jellyrust may find devices on your local network, choose Allow.
   Otherwise it can't reach a Jellyfin server at home.

To uninstall, delete the app, ~/Library/Application Support/jellyrust and
~/Library/Caches/jellyrust.

Problems and source code: https://github.com/duckaleuze/jellyrust
EOF

rm -f "dist/$name.zip"
ditto -c -k --norsrc --keepParent "$dir" "dist/$name.zip"
cd dist
shasum -a 256 "$name.zip" | tee "$name.zip.sha256"
