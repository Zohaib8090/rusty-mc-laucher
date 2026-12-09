#!/usr/bin/env bash
# One command: no Java needed on this computer.
# Fetches Mojang's own Java 25 (hash-checked) into .local/mojang-runtime, runs the real
# horizon-prepare on the player's own Minecraft 26.3 files, then deletes that Java again.
# Needs: Rust, Python 3, internet. Result: .local/prepare-out (git-ignored).
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release -q -p mc-java-runtime
exec ./target/release/with-temp-java .local/mojang-runtime 25 -- python3 tools/prepare_test.py "$@"
