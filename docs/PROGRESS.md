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

## Direction (2026-12-09)
- Goal confirmed: Minecraft Rust Edition, no Java at play time. The Java launch path was removed from master.
- Decision: no Java at all, not even inside prepare. Full plan: [docs/ENGINE-PLAN.md](ENGINE-PLAN.md). Next: Phase 0, a Java-free prepare spike.
- Phase 0a done: static measurement of the jar, report in [docs/PHASE0-REPORT.md](PHASE0-REPORT.md). Next: Phase 0b, a Rust interpreter spike on `Blocks`.

## horizon-prepare adopted (2026-12-09)
- Copied `horizon-prepare` from the Starling MIT snapshot into `engine/horizon-prepare` (with `LICENSE-MIT`). It builds, and its tests pass (55 passed, 12 ignored upstream). One test that read `horizon-client` source was removed.
- The Java step is the only part we replace. Call sites in `engine/horizon-prepare/src/lib.rs`: `java::find_runtime` (about line 679), `worker::Worker::new` (about 581) and the exporter run (about 638); `exporters.rs` lists the 19 exporters, `java.rs` runs the JDK.
- Next: add a Java-free path next to the Java one (our `engine/jvm-spike` interpreter), keep the Java path only to compare outputs during development, then check our output against `output-versions.txt`.

## Real test of horizon-prepare (2026-12-09)
- Script: `tools/prepare_test.py` (downloads with SHA-1 checks into `.local/`, builds and runs `horizon-prepare`, then `--check`). `--dry-run` only counts. Needs about 256 MB of official Mojang files (server jar 62 MB, 66 libraries, 4,000-plus asset files without sounds).
- Java here: JDK 27 at `/usr/lib/jvm/java-27-openjdk` (prepare accepts 25 or newer). Not yet run.
- Possible stop: our `version.json` hash is newer than the ones in `research-lock.json`'s accepted list (Mojang republished it).

## Roadmap: the app gets Java by itself (decision 2026-12-09)
- On first prepare the app looks for Java 25 or newer; if none, it downloads Mojang's official runtime for the platform (`java-runtime-epsilon`, listed in `research-lock.json`) into its own folder and removes it afterwards. Starling already does this on Android (OpenJDK 25 fetched once, hash-checked).
- Open point: the exporters need a compiler (`javac`) when run from source; a release ships them pre-compiled so only a runtime is needed.
- Stable track: Java-based prepare. Experimental track: Java-free interpreter. Switch only when outputs match.

## Result: horizon-prepare real run (2026-12-09)
- Ran `python3 tools/prepare_test.py --java-home /usr/lib/jvm/java-27-openjdk` on the 26.3 files (256 MB downloaded, all SHA-1 checked). Needed Starling's pinned version file (`research-lock.json` `manifest_sha1`); the newer republished one is refused on purpose.
- Prepare exit code 0, 15.6 s, 23,218 files, 315 MB in `.local/prepare-out` (git-ignored). `--check` exit 1 only because the optional sounds are missing.
- Digest check: `tools/prepare_output.py digest` gave `7af9521a...`, but `output-versions.txt` expects `e175f8c6...`. Not equal. Cause unknown. Suspect: JDK 27 here, upstream records with Java 25. Not yet proven either way.
- Next: repeat with JDK 25 (not installed here) to see whether the digest matches.

## horizon-prepare with JDK 25 (2026-12-09)
- Downloaded Temurin JDK 25.0.5.1 (141 MB, SHA-256 checked) into `.local/jdk25/` (git-ignored). Reran prepare from a clean state: exit 0, 17 s, 23,218 files.
- The digest is `7af9521a...` with JDK 25 and with JDK 27: identical, so the Java version is NOT the cause of the mismatch with `output-versions.txt` (`e175f8c6...`). Preparation is deterministic here.
- Likely cause (not proven): Starling's CI seeds extras first (sounds, extra languages; `tools/ci/seed_prepared_extras.py`), and the manifest's scalar `resource_files` (ours: 21489) counts files, so it differs without them. Our run has no sounds.
- Next: add the sounds (about 377 MB official download, `python3 tools/prepare_test.py --with-sounds`, then `horizon-prepare sounds`) and compare again.

## Ownership gate, debug-only offline accounts, one-page site (2026-12-09)
- Play is allowed only for a Microsoft sign-in whose entitlements show Minecraft: Java Edition (`mc-account` `AccountSession::play_gate`). Otherwise the Launch button shows "Play disabled" and a red message explains why (not signed in, does not own the game, or sign-in not available yet / not approved by Mojang). The launch click is checked again in code, not only by the disabled button.
- Release builds start signed out (Microsoft login stays off until Mojang approves the app), so Play is disabled there for now.
- Offline accounts (`create_offline_account`, `AccountKind::Offline`, `AccountSession::debug_offline`) are compiled only with `cfg(debug_assertions)`. `[profile.release]` pins `debug-assertions = false`.
- Test: `bash tools/check_release_no_offline.sh` builds debug (must contain the offline marker strings) and release (must contain none) for app-desktop and app-android, then runs the release-mode tests, including `release_build_has_no_offline_path`. Passed on this laptop.
- Not done: Microsoft sign-in screens and the real entitlements network call (the gate takes the entitlement names; the HTTP flow is still scaffolding). The Android release check used the host-built library, not the Android APK build.
- Site: `website/` is a simple one-page site (what it is, roadmap, license, repo link, clear not-affiliated notice). `.nojekyll` and `.github/workflows/pages.yml` (Settings > Pages > Source: GitHub Actions) make it ready for GitHub Pages. Checked in the browser pane at desktop and phone width.

## Focus change (2026-12-09): the auto-installed temporary Java comes first
- Main track: the app fetches Java by itself for the prepare step and removes it afterwards (also on mobile). The Java-free interpreter (`engine/jvm-spike`) is side work, to be continued later.
- Interpreter state when paused: it stops in `BedBlock.<clinit>`. `Shapes.or(...)` returns a stand-in `java/lang/Object` instead of a `VoxelShape` (an unimplemented varargs call), so `Shapes.rotate` then hits a null `shape`. 0 blocks registered, 6.5 M steps in 0.6 s.
- New crate `engine/mc-java-runtime` (written again from the MIT Starling launcher's `mojang::java_runtime`): fetches Mojang's own runtime (`java-runtime-epsilon` for Java 25) into `<dir>/<component>/<platform>/<component>/`, checks every file's sha1, refuses unsafe paths and links, keeps whole files so a stopped download resumes, and removes the folder again (`Installed::remove` or drop; a runtime that was already there is never deleted).
- `with-temp-java <dir> <major> -- <command>` runs any command with `JAVA_HOME` set to that runtime and removes it afterwards.
- Tested (6 unit tests, offline, fake Mojang index): install, hash mismatch refused with nothing left behind, drop-removes-only-ours, unsafe paths and links refused, cancel. NOT yet tested: a real download from Mojang, and a real `horizon-prepare` run with it. Needs the owner's OK for the download (about 50 to 100 MB).
- Not done: Android (the runtime must be an Android-compatible one there; Mojang's list has no Android build), a progress display in the app, and wiring it into the launcher UI.

## Result: prepare with an auto-fetched, auto-removed Java (2026-12-09)
- Command: `bash tools/prepare_with_temp_java.sh` (builds `mc-java-runtime`, fetches Mojang's `java-runtime-epsilon`, 148 files, runs `tools/prepare_test.py`, removes the Java).
- Real run on a clean output folder: all exporters ran (structure blocks, entity models, mob data, gameplay facts, creative inventory, entity types, block behaviours, datafix tables), prepare exit 0 in 12 s, 23,218 files. Digest `7af9521a...`, identical to the runs with system JDK 25 and 27, so the fetched Java gives the same output. `--check` exits 1 only because the optional sounds are not in this output folder.
- Afterwards `.local/mojang-runtime` was empty again (Java removed). Whole run about 49 s including the download.
- Still true: the digest differs from Starling's recorded `e175f8c6...` (cause unknown). Not done: Android, the launcher UI, progress display.

## Linux: the app prepares the game with no Java installed (2026-12-09)
- New crate `engine/mc-prepare`: `prepare_game(config, cancel, log, progress)` = download the pinned Minecraft files from Mojang (version file, client/server jars, this system's libraries, asset index and files, all sha1-checked) -> fetch Mojang's Java ([[mc-java-runtime]]) -> `horizon_prepare::prepare_with_progress` -> remove the Java (also on failure). No Python, no installed Java.
- Command-line driver: `target/release/prepare-game <root> <data-dir> <output> [--with-sounds]`.
- Real run from an empty data folder with `JAVA_HOME` unset: exit 0, 23,218 files, same digest `7af9521a...` as every earlier run; the temporary Java folder was empty afterwards. First (cold) run 2 min including about 250 MB of downloads; a repeat with files cached took 54 s.
- Note: the fetched Java is put first by setting `JAVA_HOME` for the run (horizon-prepare tries it before PATH and installed JDKs); the old value is restored. I did not separately prove that no installed JDK was used, but the order guarantees ours is tried first.
- `app-desktop`: after the ownership gate allows Play, the launch button now starts `prepare_job::start` on a worker thread; the status banner shows "Preparing the game files: N%" and the result. Engine files come from `RUSTY_ENGINE_ROOT`, `engine-root` beside the program, or `starling-mit` in the source tree; data goes to `~/.local/share/rusty-launcher`. Only the job helpers are unit-tested (4 app-desktop tests pass); the window was NOT run (GUI test belongs in the VM). In release builds Play is still disabled until Microsoft sign-in works, so this path is reachable only in debug builds today.
- `tools/check_release_no_offline.sh` still prints OK with the new crates.
- Not done: the game itself still cannot start (client and renderer not adopted), Android, macOS and Windows runs of this, cancel button and a real progress bar.
