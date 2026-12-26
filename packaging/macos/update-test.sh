#!/bin/bash
# A real update of the app, 1.0.9 to 1.2.0, first with a damaged file. Run build-app.sh before it.
# usage: update-test.sh [FOLDER_OF_THE_APP]. Clicks with the mouse, so leave the Mac alone meanwhile.
set -uo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
built=$(cd "${1:-$root/target/macos}" && pwd)
out=$built/update; work=$built/update-work
rm -rf "$out" "$work"; mkdir -p "$out" "$work/www" "$work/Applications"
arch=$(uname -m); [ "$arch" = arm64 ] && arch=aarch64
target=${CARGO_TARGET_DIR:-$root/target}
video=$(ls "$root"/examples/catalog/wallpapers/*.mp4 | head -1)

# Two versions that ask this computer for updates. The same flags as in build-app.sh, to reuse its work.
export MACOSX_DEPLOYMENT_TARGET=11.0 RUSTED_BG_UPDATE_URL=http://127.0.0.1:8765/latest.json
export RUSTFLAGS="--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo --remap-path-prefix=$root=rusted-bg"
mkdir "$work/src"; (cd "$root" && git ls-files -z | xargs -0 tar cf -) | tar xf - -C "$work/src"
version_of() { sed -n 's/^version = "\(.*\)"/\1/p' "$work/src/Cargo.toml" | head -1; }
for v in 1.0.9 1.2.0; do
    sed -i '' "s/^version = \"$(version_of)\"/version = \"$v\"/" "$work/src/Cargo.toml"
    (cd "$work/src" && CARGO_TARGET_DIR=$target cargo build --release --offline -p manager --target "$arch-apple-darwin") >"$out/build-$v.log" 2>&1 \
        || { tail -30 "$out/build-$v.log"; exit 1; }
    app="$work/$v/Rusted BG.app"; mkdir "$work/$v"; cp -R "$built/Rusted BG.app" "$app"
    cp "$target/$arch-apple-darwin/release/rusted-bg" "$app/Contents/MacOS/rusted-bg"
    plutil -replace CFBundleShortVersionString -string "$v" "$app/Contents/Info.plist"
    codesign --force --options runtime --sign - "$app/Contents/MacOS/rusted-bg" && codesign --force --options runtime --sign - "$app" || exit 1
done 2>"$out/sign.log"
hdiutil create -quiet -volname "Rusted BG" -srcfolder "$work/1.2.0" -format UDZO "$work/new.dmg" || exit 1
mv "$work/new.dmg" "$work/www/good"; cp "$work/www/good" "$work/www/bad"
printf 'X' | dd of="$work/www/bad" bs=1 seek=9000000 conv=notrunc 2>/dev/null
swiftc -O "$root/packaging/macos/click.swift" -o "$work/click" || exit 1

# The real Applications folder only on a machine that is thrown away afterwards.
place=$work/Applications
[ -n "${CI:-}" ] && [ ! -e "/Applications/Rusted BG.app" ] && place=/Applications
installed="$place/Rusted BG.app"; program="$installed/Contents/MacOS/rusted-bg"
export HOME=$(mktemp -d /tmp/rbg.XXXX)
support="$HOME/Library/Application Support/Rusted BG"; mkdir -p "$support/config"
unset RUSTED_BG_FFMPEG
failed=0; check() { if eval "$2"; then echo "ok      $1"; else echo "FAILED  $1"; failed=1; fi; }
until_ok() { local end=$((SECONDS + $1)); while [ $SECONDS -lt $end ]; do eval "$2" && return 0; sleep 0.3; done; return 1; }
shot() { screencapture -x "$out/$1.png"; }
version() { [ "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$installed/Contents/Info.plist" 2>/dev/null)" = "$1" ]; }
window() { "$work/click" >/dev/null; }
renderer() { pgrep -f "$program --re(nderer|store)" | head -1; }
finish() {
    "$program" --stop >/dev/null 2>&1; pkill -f "$program"; kill $(jobs -p) 2>/dev/null
    cp "$support"/data/*.log "$out/" 2>/dev/null
    rm -rf "$installed" "$place/.rusted-bg-update" "$HOME" "$work"
}
trap finish EXIT
sum=$(shasum -a 256 "$work/www/good" | cut -d' ' -f1); size=$(stat -f %z "$work/www/good")
release() { printf '{"tag_name":"v1.2.0","draft":false,"prerelease":false,"assets":[{"name":"Rusted_BG.dmg","size":%s,"digest":"sha256:%s","browser_download_url":"http://127.0.0.1:8765/%s"}]}' "$size" "$sum" "$1" >"$work/www/latest.json"; }
python3 -u -m http.server 8765 --bind 127.0.0.1 -d "$work/www" >"$out/server.log" 2>&1 &
cp -R "$work/1.0.9/Rusted BG.app" "$installed"

# A wallpaper runs during the update.
printf '{"assignments":{},"paused":false}' >"$support/config/session.json"
"$program" --renderer >"$out/first.log" 2>&1 &
until_ok 15 '"$program" --status >"$out/first.json" 2>/dev/null'
screen=$(python3 -c 'import json,sys; s=json.load(open(sys.argv[1])); s=s.get("status",s); print(s["monitors"][0]["id"])' "$out/first.json")
"$program" --stop; sleep 2
printf '{"assignments":{"%s":{"wallpaper_id":"test","name":"Test","content":{"type":"video","path":"%s"},"scale":"fill"}},"paused":false}' \
    "$screen" "$video" >"$support/config/session.json"
"$program" --restore >"$out/video.log" 2>&1 &
until_ok 10 '[ -n "$(renderer)" ]'; before=$(renderer)
check "a wallpaper of 1.0.9 runs" '[ -n "$before" ]'

release bad
"$program" >"$out/manager.log" 2>&1 &
check "1.0.9 opens" 'until_ok 30 window'
sleep 6; shot 1-offer; "$work/click" 90 157; sleep 5; shot 2-damaged
check "the damaged file was really downloaded" 'grep -q "GET /bad " "$out/server.log"'
check "a damaged download is refused" 'window && version 1.0.9 && codesign --verify --strict "$installed"'
release good; pkill -f "$program\$"; sleep 2
"$program" >>"$out/manager.log" 2>&1 &
until_ok 30 window; sleep 6; "$work/click" 90 157; began=$SECONDS
check "1.2.0 replaces the app" 'until_ok 60 "version 1.2.0"'
check "the new version opens" 'until_ok 30 "grep -q \"updated to version 1.2.0\" \"\$support/data/manager.log\" && window"'
echo "        $((SECONDS - began)) s from the click to the new app"
sleep 6; shot 3-after; "$program" --status >"$out/after.json" 2>&1
check "only one window process is left" '[ "$(pgrep -f "$program( --update)?\$" | wc -l)" -eq 1 ]'
check "the wallpaper runs on in the new version" '[ -n "$(renderer)" ] && [ "$(renderer)" != "$before" ] && grep -q "renderer 1.2.0 starting" "$support/data/renderer.log" && grep -q "\"wallpaper_id\": \"test\"\|\"state\": \"p" "$out/after.json"'
check "the signature of the new app is whole" 'codesign --verify --deep --strict "$installed"'
check "macOS does not treat it as a downloaded app" '! xattr -r "$installed" | grep -q com.apple.quarantine'
check "nothing is left behind" '[ ! -e "$place/.rusted-bg-update" ] && [ -z "$(find "$HOME" -name "update-*")" ] && ! mount | grep -q rusted-bg-update'
exit $failed
