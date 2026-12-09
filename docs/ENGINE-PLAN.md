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

## Decision (Zohaib, 2026-12-09): NO Java at all, from the start
No temporary Java runtime, not even inside prepare. So the Java-free prepare step comes first, before the game.

### What the 19 exporters really are (measured)
- Only about 2,600 lines of Java in total, because they are thin wrappers. The real work happens inside Mojang's own
  code in the player's jar (block shapes, registries, command trees, mob data). Starling just calls it.
- Plus the vanilla data generator (`net.minecraft.data.Main`), which writes the big reports (registries, blocks, commands).
- Biggest wrappers: command parsing (426 lines), data-fix tables (292), block behaviour (274), block landing (218),
  mob data (197), collision (179), simple blocks (178), heightmaps (145).
- Several are "Oracles" used only to test the Rust port against vanilla, not to play. A first job is to split
  "needed to play" from "only for testing" (check `exporters.rs` and the manifest).

### Ways to do it with no JVM (to decide with a small test)
- **A. Rust class-file reader plus a small bytecode interpreter** that runs Mojang's static initialisers from the player's
  own jar. Most faithful, large but bounded: no graphics or window classes are needed. Biggest unknown: how much of the
  Java standard library the code touches.
- **B. Rust reimplementation** of each table, reading JSON data, class constants and block-state files from the jar.
  Simpler per table, but behaviour that lives in code (collision, block behaviour) must be rewritten and checked.
- **C. Prebuilt community data.** Rejected: unclear licence and not from the player's own jar.
- Every replacement must give output identical to the Java exporter. Starling has comparison tools
  (`tools/compare_prepare.py`, `output-versions.txt`) to check this. `engine/fabric-bridge/src/classfile.rs` is a start.

## Plan (updated)
**Phase 0 – Java-free prepare spike. (Part a done, see [PHASE0-REPORT.md](PHASE0-REPORT.md); part b, the running interpreter test, next.)** Using the player's own jar, load it in Rust and answer: can approach A boot
Minecraft's `Bootstrap` and dump the block registry? Which tables are needed to play, and which only for testing?
Result: a decision between A, B or a mix, with a size estimate. Needs one copy of the game jar (see questions).

**Phase 1 – Java-free `horizon-prepare`.** Adopt `horizon-prepare` (Rust parts: download, hashing, copying, sounds,
fonts, languages) and replace the Java exporters with the Phase 0 approach, table by table, with identical-output checks.

**Phase 2 – Measure and play on Linux.** Build `horizon-client` and the renderer from `starling-mit/` in a VM, record idle
RAM, CPU, size and startup. Adopt what is needed. Our Slint launcher prepares the files and starts the Rust game.
Goal: title screen, create world, walk around, save and load.

**Phase 3 – Other platforms.** Android (APK packaging already works), Windows, macOS.

**Phase 4 – Fabric mods.** Convert Fabric `.jar` mods to run on the Rust engine (WASM, as in `ARCHITECTURE.md`).
Starts only after the game plays.

## Rules (unchanged)
- Copy only from the MIT snapshots (Horizon `59dff1a36b`, Starling `97dd365553`). Keep every `LICENSE-MIT`.
  Never copy later commits (Horizon is LGPL now, Starling is PolyForm Shield).
- Our UI stays our own (Slint). No Microsoft login until Mojang approves the app.
- Measure idle RAM and CPU before adopting more.

## Open questions for Zohaib
1. Which Minecraft version do we target? Starling's snapshot is built for 26.3.
2. For Phase 0 I need a copy of that version's `client.jar`. Do you already have it on this computer, or may I download it
   from Mojang's servers (official download, a few tens of MB)?
