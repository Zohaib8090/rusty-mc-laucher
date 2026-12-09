#!/usr/bin/env bash
# Build and package Rusty Launcher as a debug-signed arm64 APK.
#
# Route: cargo-ndk builds libapp_android.so, then the Android SDK build-tools
# (aapt2, zipalign, apksigner) wrap it into an APK. No Gradle, no extra installs.
#
# Usage: app-android/package-apk.sh [--skip-build]
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/.." && pwd)"

SDK="${ANDROID_HOME:-$HOME/Android/Sdk}"
NDK="${ANDROID_NDK_HOME:-$SDK/ndk/28.2.13676358}"
# Keep platform 35: other platform folders (36.1, 37.2) confuse Slint.
JAR="${ANDROID_JAR:-$SDK/platforms/android-35/android.jar}"
BT="$SDK/build-tools/35.0.0"
KS="${ANDROID_DEBUG_KEYSTORE:-$HOME/.android/debug.keystore}"
KS_PASS="android"          # standard Android debug keystore password (public, not a secret)
KEY_ALIAS="androiddebugkey"

OUT="$ROOT/target/android-apk"
STAGE="$OUT/stage"
APK_UNSIGNED="$OUT/unsigned.apk"
APK_ALIGNED="$OUT/aligned.apk"
APK_FINAL="$OUT/rusty-launcher-debug.apk"
SO_NAME="libapp_android.so"
SO_BUILT="$ROOT/target/aarch64-linux-android/android/$SO_NAME"

if [[ "${1:-}" != "--skip-build" ]]; then
  echo "==> Building $SO_NAME (profile: android, arm64-v8a)"
  (
    cd "$ROOT"
    ANDROID_JAR="$JAR" ANDROID_HOME="$SDK" ANDROID_NDK_HOME="$NDK" \
      cargo ndk -t arm64-v8a build --profile android -p app-android
  )
fi

[[ -f "$SO_BUILT" ]] || { echo "missing $SO_BUILT (run without --skip-build)"; exit 1; }

for tool in "$BT/aapt2" "$BT/zipalign" "$BT/apksigner"; do
  [[ -x "$tool" ]] || { echo "missing build tool: $tool"; exit 1; }
done

if [[ ! -f "$KS" ]]; then
  echo "==> Creating local debug keystore at $KS (not committed)"
  mkdir -p "$(dirname "$KS")"
  keytool -genkeypair -v -keystore "$KS" -storepass "$KS_PASS" -keypass "$KS_PASS" \
    -alias "$KEY_ALIAS" -keyalg RSA -keysize 2048 -validity 10000 \
    -dname "CN=Android Debug,O=Android,C=US"
fi

echo "==> Linking manifest (aapt2)"
rm -rf "$OUT" && mkdir -p "$STAGE/lib/arm64-v8a"
"$BT/aapt2" link -o "$APK_UNSIGNED" -I "$JAR" \
  --manifest "$HERE/android/AndroidManifest.xml" \
  --min-sdk-version 24 --target-sdk-version 35

echo "==> Adding native library"
cp "$SO_BUILT" "$STAGE/lib/arm64-v8a/$SO_NAME"
(cd "$STAGE" && zip -q -X -r "$APK_UNSIGNED" lib)

echo "==> Aligning (16 KB pages)"
"$BT/zipalign" -f -P 16 4 "$APK_UNSIGNED" "$APK_ALIGNED"

echo "==> Signing with debug key"
"$BT/apksigner" sign --ks "$KS" --ks-pass "pass:$KS_PASS" \
  --key-pass "pass:$KS_PASS" --ks-key-alias "$KEY_ALIAS" \
  --out "$APK_FINAL" "$APK_ALIGNED"
"$BT/apksigner" verify --verbose "$APK_FINAL"

echo "==> Done: $APK_FINAL ($(du -h "$APK_FINAL" | cut -f1))"
