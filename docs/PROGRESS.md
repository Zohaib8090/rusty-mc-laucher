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
- **Android APK build (`app-android` / Starling):** Missing local `cargo-ndk`, `aarch64-linux-android` rustup target, and Android SDK/NDK `28.2.13676358` (`ANDROID_HOME` / `ANDROID_NDK_HOME`).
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
