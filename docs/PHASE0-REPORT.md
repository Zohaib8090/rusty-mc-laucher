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
