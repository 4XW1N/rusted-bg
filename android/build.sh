#!/bin/bash
# Builds the Android app without Gradle (Git Bash on Windows, or Linux).
# Needs a JDK 17 or newer, and ANDROID_SDK with platforms/android-36 and build-tools/36.0.0.
# KEYSTORE is the signing key; it is made on first use, with KEYSTORE_PASSWORD. Keep both: updates need the same key.
set -euo pipefail
cd "$(dirname "$0")"
: "${ANDROID_SDK:?set ANDROID_SDK}" "${KEYSTORE:?set KEYSTORE}" "${KEYSTORE_PASSWORD:?set KEYSTORE_PASSWORD}" "${OUT:?set OUT to a folder for build files}"
tools=$ANDROID_SDK/build-tools/36.0.0; jar=$ANDROID_SDK/platforms/android-36/android.jar
export KEYSTORE_PASSWORD
rm -rf "$OUT/work"; mkdir -p "$OUT/work/gen" "$OUT/work/classes" "$OUT/work/dex"
"$tools/aapt2" compile --dir res -o "$OUT/work/res.zip"
"$tools/aapt2" link -I "$jar" --manifest AndroidManifest.xml --java "$OUT/work/gen" -o "$OUT/work/app.apk" "$OUT/work/res.zip"
find src "$OUT/work/gen" -name '*.java' > "$OUT/work/sources"
javac -nowarn -encoding UTF-8 --release 17 -cp "$jar" -d "$OUT/work/classes" "@$OUT/work/sources"
find "$OUT/work/classes" -name '*.class' > "$OUT/work/list"
java -cp "$tools/lib/d8.jar" com.android.tools.r8.D8 --release --min-api 26 --lib "$jar" --output "$OUT/work/dex" "@$OUT/work/list"
(cd "$OUT/work/dex" && "$tools/aapt" add ../app.apk classes.dex > /dev/null)
# Added here and not by aapt2, which on Windows stores names with backslashes that Android cannot open.
find assets -type f | sort | xargs "$tools/aapt" add "$OUT/work/app.apk" > /dev/null
if "$tools/aapt" list "$OUT/work/app.apk" | grep -F '\\'; then echo "bad file names in the APK" >&2; exit 1; fi
"$tools/zipalign" -f -p 4 "$OUT/work/app.apk" "$OUT/work/aligned.apk"
[ -f "$KEYSTORE" ] || keytool -genkeypair -keystore "$KEYSTORE" -storepass:env KEYSTORE_PASSWORD -alias rusted-bg \
    -dname "CN=Rusted BG" -keyalg RSA -keysize 3072 -validity 10000
java -jar "$tools/lib/apksigner.jar" sign --ks "$KEYSTORE" --ks-pass env:KEYSTORE_PASSWORD --out "$OUT/Rusted_BG.apk" "$OUT/work/aligned.apk"
java -jar "$tools/lib/apksigner.jar" verify --min-sdk-version 26 "$OUT/Rusted_BG.apk"
ls -l "$OUT/Rusted_BG.apk"
