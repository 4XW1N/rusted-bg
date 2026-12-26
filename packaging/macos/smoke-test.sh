#!/bin/bash
# Runs the finished Rusted BG.app on a Mac with a screen session and saves screenshots.
# It uses a home folder of its own, so the settings of the user stay as they are.
# usage: smoke-test.sh [FOLDER_OF_THE_APP]
set -uo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
built=$(cd "${1:-$root/target/macos}" && pwd)
app="$built/Rusted BG.app/Contents/MacOS/rusted-bg"
out=$built/smoke
rm -rf "$out"; mkdir -p "$out"
# Short, because the path of a socket may have 103 characters at most.
export HOME=$(mktemp -d /tmp/rbg.XXXX)
support="$HOME/Library/Application Support/Rusted BG"
mkdir -p "$support/config"
unset RUSTED_BG_FFMPEG
failed=0
check() { if eval "$2"; then echo "ok      $1"; else echo "FAILED  $1"; failed=1; fi; }
shot() { screencapture -x "$out/$1.png"; }
# Without the menu bar and the Dock, which change by themselves.
desktop() { screencapture -x -R 0,60,1024,600 "$out/$1.png"; }
running() { pgrep -f "$app" >/dev/null; }
finish() { "$app" --stop >/dev/null 2>&1; pkill -f "$app"; cp "$support"/data/*.log "$out/" 2>/dev/null; rm -rf "$HOME"; }
trap finish EXIT
status() { "$app" --status 2>/dev/null; }
playing() { grep -q '"state": "playing"' "$out/$1.json"; }
paused() { grep -q '"state": "paused_by_app"' "$out/$1.json"; }
frames() { sed -n 's/.*"frames": \([0-9]*\).*/\1/p' "$out/$1.json" | head -1; }

shot before
"$app" --demo --page library >"$out/demo.log" 2>&1 &
sleep 12; shot window
check "the window runs" running
check "the window changes the screen" '! cmp -s "$out/before.png" "$out/window.png"'
pkill -f "$app"; sleep 2
check "the window closes" '! running'

# The first start tells the name of the display.
printf '{"assignments":{},"paused":false}' >"$support/config/session.json"
"$app" --renderer >"$out/first.log" 2>&1 &
sleep 4; status >"$out/first.json"
screen=$(python3 -c 'import json,sys; s=json.load(open(sys.argv[1])); s=s.get("status",s); print(s["monitors"][0]["id"])' "$out/first.json")
check "a display is found" '[ -n "$screen" ]'
"$app" --stop; sleep 2

video=$(ls "$root"/examples/catalog/wallpapers/*.mp4 | head -1)
printf '{"assignments":{"%s":{"wallpaper_id":"test","name":"Test","content":{"type":"video","path":"%s"},"scale":"fill"}},"paused":false}' \
    "$screen" "$video" >"$support/config/session.json"
"$app" --restore >"$out/video.log" 2>&1 &
sleep 5
check "the renderer and its decoder run" 'running && pgrep -f "Rusted BG.app/Contents/MacOS/ffmpeg" >/dev/null'
# A Finder window is an app in use. Finder without a window is the desktop.
open -a Finder "$HOME"; sleep 4; status >"$out/paused.json"; desktop paused; sleep 2; desktop paused2; shot finder
check "a window in front pauses it" 'paused paused'
check "the paused picture stands still" 'cmp -s "$out/paused.png" "$out/paused2.png"'
osascript -e 'tell application "Finder" to close every window'
osascript -e 'tell application "Finder" to activate'
sleep 4; status >"$out/video.json"; desktop video
sleep 2; status >"$out/video2.json"; desktop video2; shot playing
check "a video plays on the desktop" 'playing video && [ "$(frames video2)" -gt "$(frames video)" ]'
check "the picture moves on the screen" '! cmp -s "$out/video.png" "$out/video2.png"'
"$app" --stop; sleep 2
check "it stops cleanly" '! running'
shot stopped
cat "$out/video2.json"
exit $failed
