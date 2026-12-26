#!/bin/bash
# Builds Rusted BG.app for Apple and Intel processors, and a disk image of it. Runs on a Mac with
# the Xcode command line tools, Rust, and: brew install meson ninja nasm pkg-config
# usage: build-app.sh [OUTPUT_FOLDER]. Without an Apple developer account the app is signed ad hoc.
set -euo pipefail
cd "$(dirname "$0")/../.."
root=$PWD
out=${1:-$root/target/macos}
mkdir -p "$out/downloads" "$out/tools"; out=$(cd "$out" && pwd)
export MACOSX_DEPLOYMENT_TARGET=11.0
FFMPEG=8.1.4 DAV1D=1.5.5 INTER=3.19

cd "$out/downloads"
fetch() { [ -f "$1" ] || curl -fsSL --retry 3 -o "$1" "$2"; }
fetch ffmpeg.tar.xz "https://ffmpeg.org/releases/ffmpeg-$FFMPEG.tar.xz"
fetch dav1d.tar.xz "https://downloads.videolan.org/pub/videolan/dav1d/$DAV1D/dav1d-$DAV1D.tar.xz"
fetch inter.zip "https://github.com/rsms/inter/releases/download/v$INTER/Inter-$INTER.zip"
shasum -a 256 -c "$root/packaging/macos/downloads.sha256"

# The small ffmpeg that plays videos, once for each processor.
tools() {
    local arch=$1 family=$1 work=$out/tools/$1
    [ "$arch" = arm64 ] && family=aarch64
    [ -x "$work/ffprobe" ] && return
    rm -rf "$work"; mkdir -p "$work/ffmpeg" "$work/dav1d"
    tar xf ffmpeg.tar.xz -C "$work/ffmpeg" --strip-components=1
    tar xf dav1d.tar.xz -C "$work/dav1d" --strip-components=1
    cat >"$work/cross.ini" <<INI
[binaries]
c = ['clang', '-arch', '$arch']
ar = 'ar'
strip = 'strip'
pkg-config = 'pkg-config'
[host_machine]
system = 'darwin'
cpu_family = '$family'
cpu = '$family'
endian = 'little'
INI
    meson setup "$work/dav1d/build" "$work/dav1d" --cross-file "$work/cross.ini" --prefix="$work/prefix" --libdir=lib \
        --buildtype=release --default-library=static -Denable_tools=false -Denable_tests=false >/dev/null
    ninja -C "$work/dav1d/build" install >/dev/null
    (cd "$work/ffmpeg"
    PKG_CONFIG_PATH=$work/prefix/lib/pkgconfig ./configure --prefix="$work/prefix" --pkg-config=pkg-config --pkg-config-flags=--static \
        --enable-cross-compile --target-os=darwin --arch="$family" --cc="clang -arch $arch" \
        --disable-autodetect --disable-everything --disable-doc --disable-debug --disable-network --disable-ffplay \
        --disable-swresample --enable-libdav1d --enable-videotoolbox \
        --enable-protocol=file,pipe --enable-demuxer=mov,matroska,avi,rawvideo \
        --enable-decoder=h264,hevc,vp8,vp9,libdav1d,av1,mpeg4,mjpeg,rawvideo \
        --enable-parser=h264,hevc,vp8,vp9,av1,mpeg4video,mjpeg \
        --enable-bsf=extract_extradata,vp9_superframe_split,av1_frame_merge \
        --enable-hwaccel=h264_videotoolbox,hevc_videotoolbox,vp9_videotoolbox,av1_videotoolbox \
        --enable-filter=scale,fps,format,null,transpose,hflip,vflip,rotate \
        --enable-encoder=mpeg4,rawvideo --enable-muxer=mp4,rawvideo >configure.log || { tail -20 configure.log ffbuild/config.log; exit 1; }
    make -j"$(sysctl -n hw.ncpu)" ffmpeg ffprobe >make.log 2>&1 || { tail -30 make.log; exit 1; })
    cp "$work/ffmpeg/ffmpeg" "$work/ffmpeg.bin"
    cp "$work/ffmpeg/ffprobe" "$work/ffprobe"
}
tools arm64
tools x86_64

cd "$root"
target=${CARGO_TARGET_DIR:-$root/target}
# Paths of the build machine do not belong in a published program.
export RUSTFLAGS="--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo --remap-path-prefix=$root=rusted-bg"
cargo build --release --locked -p manager --target aarch64-apple-darwin --target x86_64-apple-darwin

app="$out/Rusted BG.app"
rm -rf "$app"; mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/share/fonts/inter" "$app/Contents/Resources/share/licenses/rusted-bg"
bin=$app/Contents/MacOS share=$app/Contents/Resources/share
lipo -create "$target"/{aarch64,x86_64}-apple-darwin/release/rusted-bg -output "$bin/rusted-bg"
lipo -create "$out"/tools/{arm64,x86_64}/ffmpeg.bin -output "$bin/ffmpeg"
lipo -create "$out"/tools/{arm64,x86_64}/ffprobe -output "$bin/ffprobe"
strip "$bin/ffmpeg" "$bin/ffprobe"
chmod 755 "$bin"/*
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
sed "s/@VERSION@/$version/" packaging/macos/Info.plist >"$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"
cp assets/logo/rusted-bg.icns "$app/Contents/Resources/"
unzip -qoj "$out/downloads/inter.zip" "Inter Desktop/Inter-Regular.otf" "Inter Desktop/Inter-SemiBold.otf" -d "$share/fonts/inter"
unzip -p "$out/downloads/inter.zip" LICENSE.txt >"$share/licenses/rusted-bg/inter.txt"
cp "$out/tools/arm64/ffmpeg/COPYING.LGPLv2.1" "$share/licenses/rusted-bg/ffmpeg.txt"
cp "$out/tools/arm64/dav1d/COPYING" "$share/licenses/rusted-bg/dav1d.txt"

# Only libraries of the system may be needed.
if otool -L "$bin"/* | grep '^[[:space:]]' | grep -vE '^[[:space:]]+/(usr/lib|System/Library)/'; then echo "needs a library that Macs do not have" >&2; exit 1; fi
for f in ffmpeg ffprobe rusted-bg; do codesign --force --options runtime --sign "${SIGN_AS:--}" "$bin/$f"; done
codesign --force --options runtime --sign "${SIGN_AS:--}" "$app"
codesign --verify --strict "$app"

rm -rf "$out/image" "$out/Rusted_BG.dmg"; mkdir "$out/image"
cp -R "$app" "$out/image/"; ln -s /Applications "$out/image/Applications"
hdiutil create -quiet -volname "Rusted BG" -srcfolder "$out/image" -format UDZO "$out/Rusted_BG.dmg"
rm -rf "$out/image"
lipo -info "$bin/rusted-bg"; ls -l "$out/Rusted_BG.dmg"; shasum -a 256 "$out/Rusted_BG.dmg"
