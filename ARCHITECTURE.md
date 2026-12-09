# Rusty-Launcher — Architecture & Engineering Specification

## 1. Project Overview
**Rusty-Launcher** is a clean-room, native Rust Minecraft engine, cross-platform launcher (Linux, Windows, Android), and ahead-of-time (AOT) **Fabric mod converter**.
- **Zero Runtime JVM:** Unlike traditional launchers, Minecraft runs as a native Rust engine (`wgpu` Vulkan renderer + custom ECS).
- **Fabric-First Architecture:** Built from the ground up around Fabric's lifecycle, registry model, and event hooks—no Forge legacy bloat.
- **Target Platforms:**
  - **Linux (`x86_64`):** Primary dev & native build target.
  - **Windows (`x86_64`):** Cross-compiled (`x86_64-pc-windows-gnu`) and verified via Proton/Wine + native builds.
  - **Android (`aarch64-linux-android`):** Native Kotlin (Jetpack Compose) shell bridged to the Rust core via `uniffi` / JNI.

---

## 2. UI & Design System Rules (Figma / Google Stitch -> Code)
When generating or implementing UI for Desktop (`iced` / `egui` / Tauri) and Android (Jetpack Compose):
- **Aesthetic:** Clean, sophisticated, flat/minimalist modern interface with crisp typography, high-contrast surfaces, and subtle functional motion.
- **Strictly Forbidden:** NO glassmorphism / backdrop-blur effects, NO purple neon gradients, and NO cluttered "vibe-coded" visual noise.
- **UX Priority:** Fast cold start, responsive Modrinth search/install flow, clear conversion status badges (`Native Ready`, `AOT Converted`, `Assets Only`, `Unsupported Mixin`), and clean instance management.

---

## 3. Workspace Structure (Cargo Monorepo)

```text
rusty-launcher/
├── Cargo.toml                  # Workspace root
├── ARCHITECTURE.md             # Master spec for AI agents (agy)
├── crates/
│   ├── mc-proto/               # Shared protocol, NBT, chunk format, block/item IDs (client + server)
│   ├── mc-core/                # Headless Rust game engine (ECS world, tick loop, physics, registries)
│   ├── mc-render/              # Vulkan renderer via `wgpu` (chunks, entities, UI overlay, cross-platform)
│   ├── mc-server/              # Integrated local & dedicated Rust server sharing `mc-core` & `mc-proto`
│   ├── asset-extractor/        # Step 1 pipeline: extracts official Minecraft client.jar textures/models/sounds
│   ├── fabric-bridge/          # Step 2 pipeline: parses Fabric .jar, remaps Tiny v2, converts Mixins & bytecode -> WASM
│   ├── wasm-runtime/           # Embedded `wasmi` host executing converted Fabric mods against `mc-core`
│   └── launcher-core/          # Modrinth API client, profile manager, downloader, FFI exports (`uniffi`)
├── apps/
│   ├── desktop/                # Native Rust desktop launcher (Linux & Windows)
│   └── android/                # Native Kotlin + Jetpack Compose Android app calling `launcher-core` via JNI
└── website/                    # Static HTML/CSS/JS site (hosted on Cloudflare Pages / GitHub Pages)
```
