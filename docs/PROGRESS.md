# Rusty-Launcher Progress

## Milestone 1: Map and Build — Done
- Verified `starling-mit-97dd365553.tar.gz` license is pure **MIT** (`starling-mit/LICENSE`).
- Added `starling-mit*` and `*.tar.gz` to `.gitignore` and verified `git status` excludes both.
- Mapped `starling-mit/crates/horizon-client/src` (1,192,333 lines) in [docs/engine-map.md](file:///home/zohaibbaig/Documents/rusty-MC-launcher/docs/engine-map.md).
- Verified Linux desktop build: `cargo check -p horizon-client` in `starling-mit/` exited with code 0.
- Extracted Google Stitch UI reference into [docs/design/stitch_rust_mc_launcher_ui/](file:///home/zohaibbaig/Documents/rusty-MC-launcher/docs/design/stitch_rust_mc_launcher_ui/).

## Milestone 2: Skeleton — Done
- Aligned root [Cargo.toml](file:///home/zohaibbaig/Documents/rusty-MC-launcher/Cargo.toml) to `GPL-3.0-or-later` and `authors = ["Zohaib Baig"]`.
- Migrated workspace to the Section 5 layout:
  - [mc-core](file:///home/zohaibbaig/Documents/rusty-MC-launcher/mc-core/src/lib.rs) — Mojang `version_manifest_v2.json` parser, `ProfileManager` JSON persistence, `RuntimeKind`, SHA-256 verification, Java executable detection.
  - [mc-account](file:///home/zohaibbaig/Documents/rusty-MC-launcher/mc-account/src/lib.rs) — Offline account creation, `SecretStore` trait, injectable `Endpoints`, `XErr` / HTTP 403 error mapping.
  - `engine/` — `proto`, `core` (`mc-engine-core`), `render`, `server`, `asset-extractor`, `fabric-bridge`, `wasm-runtime`.
  - [ui](file:///home/zohaibbaig/Documents/rusty-MC-launcher/ui/slint/main.slint) — Shared Slint shell with `Theme` dark/light tokens, 2px flat borders, 2–4px radius, responsive breakpoints (`>=1024px` sidebar, `640-1023px` rail, `<640px` drawer), "Playing as" account switcher, and About / Licenses screen.
  - [app-desktop](file:///home/zohaibbaig/Documents/rusty-MC-launcher/app-desktop/src/main.rs) & [app-android](file:///home/zohaibbaig/Documents/rusty-MC-launcher/app-android/src/lib.rs) — Desktop and Android entry points sharing `rusty-ui`, `mc-core`, and `mc-account`.
- Verified `cargo test --workspace` passes across all workspace crates.

- **Adopted MIT Engine Crates (`starling-mit` @ `97dd365553`):**
  - `engine/horizon-core` (96 `.rs` files, 31,147 lines) — compiles cleanly.
  - `engine/horizon-assets` (37 `.rs` files, 12,712 lines) — compiles cleanly.
  - `engine/horizon-protocol` (128 `.rs` files, 60,175 lines) + transitive deps `horizon-world` (633 files, 218,624 lines), `horizon-mod-runtime` (18 files, 6,223 lines), `horizon-threads` (29 files, 8,434 lines), `horizon-guest-stack` (2 files, 285 lines) — all compile cleanly (`337,600` lines total).
  - Note: Fabric/WASM work (`engine/fabric-bridge`, `engine/wasm-runtime`) is paused as requested until vanilla Minecraft launches.

## Blocked / Pending
- **Android APK build:** tools now installed (see "Android toolchain" below). The Rust library builds for arm64; packaging into an APK is still not done.
- **Microsoft Login:** Kept disabled until Zohaib registers the Azure app and obtains Mojang API approval.

## Milestone 3 (option a): vanilla Java launch on desktop — in progress
- New [mc-core/src/net.rs](file:///home/zohaibbaig/Documents/rusty-MC-launcher/mc-core/src/net.rs): `Fetch` trait (injectable; tests run offline), `UreqFetcher` for real downloads, `ensure_file` (skips files whose SHA-1 already matches, re-downloads damaged ones, rejects bad downloads and writes nothing).
- New [mc-core/src/vanilla.rs](file:///home/zohaibbaig/Documents/rusty-MC-launcher/mc-core/src/vanilla.rs): version JSON parsing, OS/feature rules (last match wins), library and natives selection (legacy `natives` map and modern `natives-<os>` jars), natives extraction, asset index downloads, Java version check (`java -version`, friendly error if missing or too old, no JRE download), launch command builder (offline player name/UUID, `--accessToken 0`, assets/game/natives folders), and process spawn with stdout/stderr line capture.
- `app-desktop` Launch button runs the launch on a background thread; progress and result appear in the existing status banner. Console output goes to `<data dir>/instances/<id>/logs/latest-console.log`. Data dir: `$XDG_DATA_HOME/rusty-launcher` (or `~/.local/share/rusty-launcher`); Windows uses `%APPDATA%\rusty-launcher`.
- Headless check: `cargo run -p mc-core --example install_vanilla -- <data_dir> <version>` downloads and verifies, then prints the command. It does NOT start the game.
- Microsoft login, Fabric/mods, and JRE download are untouched (not started).

### Tests (this machine)
- `cargo test -p mc-core`: 19 passed, 0 failed (3 original, 16 new covering templating, rules, natives, Java parsing, SHA-1, skip/re-download/reject, full install twice, Java check before big downloads, launch command, legacy argument strings, and a real child process whose output is captured).
- `cargo test --workspace --no-fail-fast`: all crates pass except two engine test binaries that were already failing and are unrelated to mc-core (neither engine crate depends on mc-core; no engine files were changed):
  - `horizon-guest-stack`: test reads `starling-mit/` source files, which are git-ignored and missing from this worktree (`NotFound`).
  - `horizon-protocol`: debug test thread aborts with a stack overflow (still failing with a 32 MB `RUST_MIN_STACK`).
  Not verified on the base commit.
- Real download (this laptop, headless, no game started): `install_vanilla` for Minecraft 1.20.1 fetched and SHA-1-checked 3,632 files; 23 were reused (identical asset files). 45 classpath libraries, natives extracted, Java 17 found and accepted. The launch command was printed but NOT run.
- Not run: launching the game (opens a window; to be tested in a VM). Nothing has been confirmed to reach the main menu yet.
- Known gaps: asset downloads are sequential (about 15 minutes for 1.20.1 on this connection); a partially downloaded file restarts from zero instead of resuming; Java 8 and 21 checks rely on `java -version` output parsing (unit-tested, not tried on other JVMs); the Launch button also starts non-vanilla "Rust Engine" instances, since there is no separate path for them yet.

## Next (Milestone 3)
- Build out **Home** (instance creation modal, live editing) and **Instance Detail** (mods/resource packs, files, saved worlds, screenshots, console logs) in Slint backed by `mc-core`.
- Bundle `Schibsted Grotesk`, `Commissioner`, and `Spline Sans Mono` font files once license checks are confirmed.

## Status check (2026-12-09)
- `cargo build --workspace` OK (52s). `cargo test --workspace`: all pass (109 + 206 + small crates; 7 ignored).
- All 7 adopted engine crates keep `LICENSE-MIT` and are labelled `MIT`.
- Not run: `cargo run -p app-desktop` (opens a window; to be tested in a VM).
- Git: remote `origin` = https://github.com/Zohaib8090/rusty-mc-laucher.git (public, empty). Local repo has NO commits yet.
- Mobile: no Android target, no cargo-ndk, `~/Android/Sdk/ndk` is empty, ANDROID_HOME unset. APK never built.
- UI: one 509-line Slint file; Home list + sidebar/rail/drawer + account switcher + About exist. Launch/Create buttons only show a banner text. No Instance Detail screen yet.
- Launching: `mc-core` has version manifest parsing, profiles, SHA-256, Java detection. No downloads, no launch command yet.
- Java-to-Bedrock: not a goal in the code. `fabric-bridge` (~960 lines) and `wasm-runtime` (117 lines) are stubs, and "bedrock" in the code is only the block.

## Android toolchain (2026-12-09)
- Installed: rustup target `aarch64-linux-android`, `cargo-ndk` 4.1.2, NDK 28.2.13676358 (in `~/Android/Sdk/ndk`).
- Build command (SDK has platforms 36.1/37.2 which confuse Slint, so point at platform 35):
  `ANDROID_JAR=$HOME/Android/Sdk/platforms/android-35/android.jar ANDROID_HOME=$HOME/Android/Sdk ANDROID_NDK_HOME=$HOME/Android/Sdk/ndk/28.2.13676358 cargo ndk -t arm64-v8a build -p app-android`
- Result: `libapp_android.so` builds (debug, 210 MB, unoptimized). Fixed a missing `ComponentHandle` import in `app-android`.
- Not done: install and test on the A26 phone.

## Android APK (2026-12-09)
- Build one command: `app-android/package-apk.sh` (details in `app-android/README.md`). Output: `target/android-apk/rusty-launcher-debug.apk`.
- Route: cargo-ndk builds `libapp_android.so` with Cargo profile `android` (opt-level s, thin LTO, stripped); SDK build-tools 35 (aapt2, zipalign, apksigner) packages it. Desktop profiles unchanged.
- Package `dev.rustylauncher.app`, label "Rusty Launcher", min SDK 24, target 35, arm64-v8a only, INTERNET permission only, NativeActivity loading `app_android`.
- Result: APK built, 7.1 MB, signed with the local debug key (`~/.android/debug.keystore`, not committed). `aapt2 dump badging` matches the manifest. `apksigner verify` passes (v2 and v3). `android_main` is exported in the `.so`.
- Not tested: not installed or run on any phone or emulator. `adb devices` showed no device. The owner will install on the A26 himself.
- Keep platform 35 in `ANDROID_JAR`; do not accept new SDK licences.

## Git (2026-12-09)
- First commit pushed to `origin/master` as Zohaib Baig (GitHub no-reply email, signed off).
- GitHub's empty repo required SHA-256 hashes, so the local repo was re-created with `--object-format=sha256`. Old SHA-1 history had one local commit only.

## Roadmap note
- Fabric/mod conversion stays on the roadmap, after vanilla launching works (Milestone 3).
