# Rust Minecraft engine plan (2026-12-09)

**Goal:** Minecraft Rust Edition. The game runs as a native Rust program on Android, Linux, Windows and macOS.
No Java is used to play. Our own launcher (Slint UI) wraps it. Fabric mod support comes after the game runs.

## What Starling / Horizon already is (measured from `starling-mit/`, MIT snapshot `97dd365553`)
- Horizon is Minecraft Java Edition rewritten in Rust. Starling is its Android fork. Both run with no JVM at play time.
- Neither ships Minecraft files. The player's own copy of the game (downloaded from Mojang) is turned into
  "prepared resources" by `horizon-prepare`. After that the game reads only those files.
- 75 crates. Biggest, by Rust lines:

| Crate | Lines | What it is | Status here |
|---|---|---|---|
| horizon-client | 1,223,719 | the full game client | not adopted (too big to take whole) |
| horizon-client-render | 320,311 | renderer | not adopted |
| horizon-world | 218,624 | world, terrain, rules | adopted |
| launcher (their GPUI app) | 135,177 | their launcher | not used (we use Slint) |
| horizon-protocol | 60,175 | network and data formats | adopted |
| horizon-core | 31,147 | core game logic | adopted |
| horizon-mod-* (many) | about 200,000 | mod system (Horizon's own, not Fabric) | not adopted |
| horizon-assets | 12,712 | asset loading | adopted |
| horizon-prepare | 8,610 | builds the prepared resources | not adopted yet |

## The one place Java still appears: `horizon-prepare`
- It runs about 19 small Java programs ("exporters", about 405 Java files in the tree) that call Mojang's own code to
  produce tables: block behaviour, collision shapes, entity models and types, command trees, creative tabs, data
  fixes, and the vanilla data generator.
- Starling downloads a Java 25 runtime for this once, then deletes it. Prepared on a phone in 79 s.
- So "no Java at play time" is already true. "No Java ever" needs these exporters rewritten in Rust.

## Plan
**Phase 0 – Measure (do first).** Build `horizon-client` and `horizon-client-render` from `starling-mit/` on Linux,
run it headless or in a VM, record idle RAM and CPU, binary size and startup time. Decide what we adopt whole and
what we trim. No window on the laptop desktop: use a VM.

**Phase 1 – Rust game on desktop (Linux first).**
1. Adopt `horizon-prepare`, `horizon-client-core`, then the client and renderer (as measured in Phase 0).
2. Our Slint launcher calls prepare, then starts the Rust game. Java is used only inside prepare, with a downloaded
   temporary runtime, exactly as Starling does.
3. Reach: title screen, create world, walk around, save and load.

**Phase 2 – Remove Java from prepare.** Replace the exporters one at a time with Rust code that reads the player's
own jar (class files, JSON data). Each replacement must produce byte-identical output to the Java exporter. Starling's
own comparison tools (`tools/compare_prepare.py`) show how to check this. `engine/fabric-bridge/src/classfile.rs`
is a start for the class-file reader. This is the largest piece of original work.

**Phase 3 – Other platforms.** Android (APK packaging already works), then Windows and macOS.

**Phase 4 – Fabric mods.** Load Fabric `.jar` mods on the Rust engine (convert to WASM, as planned in
`ARCHITECTURE.md`). Starts only after Phase 1 works.

## Rules (unchanged)
- Copy only from the MIT snapshots (Horizon `59dff1a36b`, Starling `97dd365553`). Keep every `LICENSE-MIT`.
  Never copy later commits (Horizon is LGPL now, Starling is PolyForm Shield).
- Our UI stays our own (Slint). No Microsoft login until Mojang approves the app.
- Measure idle RAM and CPU before adopting more.

## Open questions for Zohaib
1. Is a one-time temporary Java runtime inside prepare acceptable for Phase 1 (removed in Phase 2)?
2. Which Minecraft version do we target? Starling's snapshot is built for 26.3.
