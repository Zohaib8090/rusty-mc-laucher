# Phase 0 report: can prepare run with no Java? (2026-12-09)

Input: official Minecraft 26.3 `client.jar` (SHA-1 verified, in `.local/`, never committed).
Tool: `tools/phase0/analyze.py` (reads class files, follows references from the startup classes
`Bootstrap`, `SharedConstants`, `Blocks`, `Items`, `EntityType`). Run it with `python3 -I`.

## What was measured (static reading only; nothing was executed)
- The jar has 11,383 classes. 7,232 are reachable by reference from the startup classes. This over-counts what
  really runs, because a reference is not a call.
- Outside the jar, those classes refer to: fastutil (156 classes), Guava (82), DataFixerUpper (71), Brigadier (43),
  Netty (about 50), Mojang Serialization (30), Commons (24), Gson (20), plus 395 Java standard-library classes
  and 1,439 distinct standard-library methods (most used: `Files`, `List`, `Stream`, `Math`, `String`,
  `CompletableFuture`, `Map`, `ByteBuffer`).
- A general Java machine in Rust (approach A in full) would also have to run Guava, fastutil and DataFixerUpper.
  That is a very big project.

## Good news: most of the data is plain files
The jar carries 10,447 ordinary data files (2,044 recipes, 1,882 advancements, 1,710 structures, 1,476 loot tables,
1,234 worldgen, 926 tags, 472 villager trades) and thousands of models, block states and textures.
Rust reads these directly. No Java is involved.

## What really needs the class code
Tables defined in code: block, item and entity-type registries (ids, properties), collision shapes and block
behaviour, command tree, creative tabs, entity models, mob data, data-fix tables.

## Recommendation
Hybrid, built step by step:
1. **Data files:** read straight from the jar in Rust (no interpreter).
2. **Code tables:** a narrow Rust bytecode interpreter that runs only chosen static initialisers and constructors
   (first target: `Blocks`), with hand-written Rust versions of the few library calls they make. It stops loudly on
   anything it does not know, so the list of needed library calls stays small and visible.
3. **Proof without Java:** Starling's `output-versions.txt` holds a digest of the prepared output made from the
   official jar. Our output must match it. That check needs no Java on our side.

## Still unproven
Nothing was executed. The real test is next: can the interpreter run `Blocks` and list every block with the same
ids and states as Starling's output? If the list of library calls it needs grows too large, switch those tables to
approach B (rewrite in Rust, check against the digest).

## Next step
Phase 0b: a small Rust interpreter spike (class reader, stack machine, static init of `Blocks`), kept in `engine/`
as our own code. Start from `engine/fabric-bridge/src/classfile.rs`.

## Phase 0b result (2026-12-09): the interpreter runs real Minecraft code
Crate: `engine/jvm-spike` (about 1,700 lines of Rust, our own code). It reads `client.jar`, reads class files,
and runs the bytecode. Run it with:
`cargo run -p jvm-spike -- .local/minecraft/26.3/client.jar 'net/minecraft/SharedConstants#tryDetectVersion;net/minecraft/server/Bootstrap#bootStrap' <out-dir>`

What was proven (it ran, I read the output):
- It executes Minecraft's own startup code. `Blocks` static init ran 1.7 million steps, then stopped at Minecraft's
  own check "Not bootstrapped", which is the correct order rule. So the interpreter is faithful enough to hit
  real game logic.
- It needs only 66 different library calls to get that far (counted, with placeholder objects for missing library
  classes). About half are Mojang's `Codec` helpers (DataFixerUpper). The rest: a few Guava, fastutil, Gson calls and
  about 15 standard-library calls.
- Real run in order (`SharedConstants.tryDetectVersion`, then `Bootstrap.bootStrap`): it stops after 2,665 steps because
  `tryDetectVersion` reads `version.json` from the jar with Gson. Gson is not in `client.jar`.

What this means:
- Approach A looks feasible, with one change: instead of writing Rust copies of Guava, fastutil, Gson and
  DataFixerUpper, we load those libraries' own class files into the same interpreter. Then only the Java
  standard library (about 15 to 100 methods, simple ones) needs Rust versions.
- Needed libraries (official Mojang library server, hashes in `version.json`): Gson 0.31 MB, Guava 3.1 MB (plus
  failureaccess), fastutil 24 MB, DataFixerUpper 0.75 MB, Brigadier 0.08 MB, commons-lang3 0.7 MB, JOML 0.8 MB,
  Netty common and buffer 1.2 MB, log4j-api, slf4j, Mojang logging and jspecify (under 0.5 MB). About 32 MB in total.

Still unproven: block ids and states match Starling's output; speed (the full bootstrap may take hundreds of
millions of steps; this debug build did 1.7 million in 0.4 s); memory use.

## Phase 0b update (same day, after downloading the 14 official library jars)
The libraries are in `.local/minecraft/26.3/libraries/` (never committed). The interpreter now loads them next to
`client.jar`, so Gson, Guava, fastutil, DataFixerUpper and Brigadier run as bytecode too.

Proven by running it (command in the section above):
- `SharedConstants.tryDetectVersion` runs to the end (it reads `version.json`; JSON text is parsed in Rust).
- `Bootstrap.bootStrap` builds all the built-in registries (`BuiltInRegistries`) and enters `Blocks`.
  It runs about 6.5 million steps in 0.5 s (release build) before stopping.
- About 100 Rust versions of Java standard-library calls exist so far (strings, math, lists, maps, streams,
  comparators, optionals, regex, readers, atomics, thread-locals). The unresolved list shrank to about 45 entries.
- Speed fix that mattered: a hash index for the map shim cut one stage from 468 million steps to 4.5 million.

Where it stops now: while building block `BedBlock`, Minecraft rotates a collision shape
(`Shapes.rotate`) and a value that should exist is empty. The block list is not produced yet (0 blocks registered),
so nothing is compared to Starling's digest yet.

Honest reading: every stop so far was a missing or wrong Java behaviour in my Rust shims, never a limit of the
approach. Each fix is small (minutes), but there is a long tail: Blocks has more than a thousand blocks and each
exercises new library code. I cannot yet say how long the tail is. Next steps are the same loop: find the next stop,
add the missing behaviour, and re-run, then compare the block list with `assets/minecraft/blockstates/*.json`
names and Starling's digest.
