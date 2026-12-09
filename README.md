# Rusty-Launcher

A Minecraft launcher and lightweight Rust game engine, built to bring the full Java Edition experience to a native Rust edition of Minecraft. One interface, written once, for Linux, Windows and Android.

> **Status: early development.** The launcher shell runs and tests pass, but the game itself does not launch yet. Nothing here is ready for everyday play.

## Goals

- **Light on resources.** Low idle RAM and CPU. We measure before we adopt more code.
- **One UI everywhere.** A single Slint interface (native renderer, no webview) with three layouts: sidebar on desktop, rail on tablets, drawer on phones.
- **No Java while you play.** The game runs as a native Rust program. Java is used only once, during setup, to convert your own Minecraft files, and then it is deleted.
- **Open source, for good.** GPL-3.0-or-later with additional terms. No closed forks, no ads, no microtransactions.

## How it works

1. You sign in, or use an offline account.
2. The launcher downloads your own copy of the game from Mojang. Nothing from Mojang is shipped in this repository.
3. A one-time "prepare" step converts those files into resources the Rust engine reads. This step briefly uses a temporary Java runtime.
4. The Rust engine starts the game.

## Roadmap

| Phase | What | Status |
|---|---|---|
| 1 | Skeleton: Slint shell, theme (dark and light), three responsive layouts, offline accounts, About and Licenses screen | Done |
| 2 | Measure: build the engine on Linux in a VM and record idle RAM, CPU, binary size and startup time | Next |
| 3 | Rust game on desktop (Linux first): prepare step, title screen, create world, walk around, save and load | Planned |
| 4 | Microsoft sign-in: wired up but switched off until Mojang approves the app | Waiting on approval |
| 5 | Remove Java from the prepare step: rewrite the small Java tools in Rust, checked to give identical output | Planned |
| 6 | More platforms: Android, then Windows and macOS | Planned |
| 7 | Fabric mod support: load Fabric `.jar` mods on the Rust engine | Planned, risky, comes last |
| Later | Track upstream changes and reimplement fixes independently | Ongoing |

Dates are not promised. This is a solo project and the order matters more than the calendar.

## Repository layout

| Folder | Purpose |
|---|---|
| `mc-core` | Versions, downloads, launching |
| `mc-account` | Accounts and secret storage (Microsoft login off by default) |
| `engine/` | The Rust engine crates adopted under their MIT license |
| `ui/` | The Slint interface |
| `app-desktop`, `app-android` | Platform apps |
| `docs/` | Progress notes and design files |
| `website/` | Project website |

## Build and run

```
cargo build
cargo test
cargo run -p app-desktop
```

You need a recent stable Rust toolchain.

## License and credits

Rusty-Launcher is licensed under **GPL-3.0-or-later with the Additional Terms in [LICENSE](LICENSE)**. If you fork or redistribute it, you must keep the attribution line, mark your changes as modified, and not pass your fork off as the original. See [TRADEMARK.md](TRADEMARK.md) for the name and logo policy.

The engine builds on the MIT-licensed early versions of **Horizon** and **Starling**, taken at their last MIT commits. Their copyright notices and license texts are kept with that code and listed in [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md). Later versions of those projects are under different licenses, and we do not copy from them.

Rusty-Launcher is not affiliated with Mojang or Microsoft. Minecraft is a trademark of Mojang Studios.

## Contributing

Contributions are welcome: bug reports, fixes, features, translations and docs. Read [CONTRIBUTING.md](CONTRIBUTING.md) first. Every commit needs a sign-off (`git commit -s`), and code from restricted sources, such as later Horizon or Starling commits, decompiled Minecraft code or Mojang assets, cannot be accepted.

Copyright (c) Zohaib Baig and the Rusty-Launcher contributors.
