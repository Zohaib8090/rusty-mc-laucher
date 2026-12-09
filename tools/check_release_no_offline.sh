#!/usr/bin/env bash
# Proves that a RELEASE build has no offline-play path, and that the check itself can see one.
#  1. Positive control: the DEBUG binary must contain the offline marker strings (so the check is not vacuous).
#  2. The RELEASE binaries must contain none of them.
#  3. The unit tests also pass in release mode (mc-account's `release_build_has_no_offline_path`).
# Run from the repository root:  bash tools/check_release_no_offline.sh
set -euo pipefail
cd "$(dirname "$0")/.."

# Text that exists only inside the offline code (see mc-account/src/lib.rs).
MARKERS=("OfflinePlayer:" "create_offline_account" "debug_offline" "developer account in use")

count() { # file marker -> number of matches
  grep -a -c -- "$2" "$1" || true
}

echo "== debug build (positive control)"
cargo build -p app-desktop >/dev/null
found=0
for m in "${MARKERS[@]}"; do
  n=$(count target/debug/app-desktop "$m")
  echo "   debug   '$m': $n"
  [ "$n" -gt 0 ] && found=1
done
if [ "$found" -eq 0 ]; then
  echo "FAIL: the debug build shows no offline marker, so this check cannot be trusted"; exit 1
fi

echo "== release build"
cargo build --release -p app-desktop -p app-android >/dev/null
bad=0
for bin in target/release/app-desktop target/release/libapp_android.so; do
  [ -f "$bin" ] || { echo "FAIL: $bin not built"; exit 1; }
  for m in "${MARKERS[@]}"; do
    n=$(count "$bin" "$m")
    echo "   release $(basename "$bin") '$m': $n"
    [ "$n" -gt 0 ] && bad=1
  done
done
if [ "$bad" -ne 0 ]; then
  echo "FAIL: a release binary contains offline-account code"; exit 1
fi

echo "== release-mode unit tests"
cargo test --release -p mc-account -p app-android -p app-desktop 2>&1 | grep -E "^test result|FAILED|panicked"

echo "OK: release builds contain no offline-play path"
