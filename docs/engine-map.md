# `horizon-client` Engine Map (`starling-mit` @ `97dd365553`)

Total scanned in `starling-mit/crates/horizon-client/src`: **1,192,333 lines** across top-level folders and root modules.

## 1. Top-Level Folders (`horizon-client/src/*/`)

| Folder | Files | Lines | Classification | Notes |
|---|---:|---:|---|---|
| `game/` | 1,738 | 680,567 | **keep (engine)** / **unsure** (mixed) | Core simulation, blocks, entities, mobs, world, items, network; see `game/` breakdown below. |
| `mobs/` | 189 | 127,553 | **keep (engine)** | Mob AI, models, animations, and entity behaviors. |
| `lan/` | 87 | 56,879 | **keep (engine)** | Local LAN world server, handshake/login/config/play IO threads. |
| `ha_launcher/` | 42 | 24,377 | **drop (their UI)** | Horizon Android's built-in launcher UI (instances, catalogs, wardrobe, settings). |
| `crafting/` | 50 | 16,606 | **keep (engine)** | Crafting recipe matching and station logic. |
| `title/` | 23 | 10,871 | **drop (their UI)** | Title screen UI. |
| `save/` | 22 | 5,122 | **keep (engine)** | World save/load serialization. |
| `menu/` | 23 | 4,980 | **drop (their UI)** | Main/pause menu screens. |
| `studio/` | 9 | 4,777 | **drop (their UI)** | In-game video studio / `.mcpr` replay timeline UI. |
| `realms/` | 6 | 4,737 | **drop (their UI)** | Mojang Realms client & screens. |
| `recipe_book/` | 24 | 4,494 | **unsure** | Mixes recipe book state (keep) and recipe book screen widgets (drop/replace). |
| `item_render/` | 8 | 3,965 | **keep (engine)** | Item 2D/3D rendering logic. |
| `bin/` | 4 | 3,063 | **drop (their UI)** | Upstream binary entrypoints (our `app-desktop` / `app-android` replace these). |
| `vanillagen/` | 5 | 2,864 | **keep (engine)** | Vanilla worldgen integration. |
| `server_perf/` | 8 | 2,669 | **keep (engine)** | Server tick/chunk performance metrics. |
| `join_seq/` | 7 | 2,210 | **keep (engine)** | Server join / handshake-to-play sequence. |
| `raw_payloads/` | 13 | 2,193 | **keep (engine)** | Custom plugin/payload packet handling. |
| `entities/` | 10 | 2,107 | **keep (engine)** | Entity state, tracking, and rendering hooks. |
| `motion/` | 8 | 1,586 | **keep (engine)** | Player/entity movement and physics. |
| `client_perf/` | 2 | 1,539 | **keep (engine)** | Client frame/tick profiling. |
| `entity_nbt/` | 11 | 930 | **keep (engine)** | Entity NBT serialization/deserialization. |
| `mod_content/` | 5 | 906 | **unsure** | Horizon `.hmod` content loader; review for later Fabric phase. |
| `net/` | 5 | 904 | **keep (engine)** | Client networking glue. |
| `lod_net/` | 2 | 686 | **keep (engine)** | Level-of-detail chunk networking. |
| `server_packs/` | 1 | 600 | **keep (engine)** | Server resource pack download/apply logic. |
| `health/` | 5 | 493 | **keep (engine)** | Player health, damage, and status effects. |
| `perf_net/` | 1 | 480 | **keep (engine)** | Network performance diagnostics. |
| `multiplayer/` | 1 | 467 | **unsure** | Mixes server connection logic (keep) and server list UI (drop). |
| `item_sync/` | 2 | 390 | **keep (engine)** | Inventory/item state synchronization. |
| `mod_registry/` | 1 | 361 | **unsure** | Horizon mod registry client; review for later Fabric phase. |
| `cauldron/` | 2 | 322 | **keep (engine)** | Cauldron block interactions. |
| `diagnostics/` | 1 | 243 | **keep (engine)** | Runtime diagnostics. |
| `entry/` | 2 | 163 | **drop (their UI)** | Upstream app entrypoints. |
| `advancements/` | 1 | 157 | **keep (engine)** | Advancement state tracking. |
| `merchant/` | 1 | 113 | **keep (engine)** | Villager trading state. |
| `recipe_book_screen/` | 1 | 91 | **drop (their UI)** | Recipe book screen UI. |
| `stations/` | 1 | 25 | **keep (engine)** | Crafting/furnace/brewing station state. |
| `api_text/` | 1 | 7 | **keep (engine)** | Text/component formatting helpers. |

## 2. Top-Level `game/` Subfolders (680,567 lines total)

| Subfolder | Files | Lines | Classification | Notes |
|---|---:|---:|---|---|
| `game/modding/` | 375 | 143,050 | **unsure** | Horizon `.hmod`/WASM mod API; defer to Milestone 7 (Fabric phase). |
| `game/interface/` | 170 | 88,678 | **unsure** | Mixes in-game HUD/containers (keep) with menus/screens (drop/review). |
| `game/network/` | 144 | 74,864 | **keep (engine)** | Client/server packet handlers and world state sync. |
| `game/mobs/` | 117 | 54,119 | **keep (engine)** | Mob simulation and AI. |
| `game/blocks/` | 106 | 53,671 | **keep (engine)** | Block behaviors, states, and interactions. |
| `game/entities/` | 94 | 49,910 | **keep (engine)** | Entity simulation. |
| `game/administration/` | 70 | 42,778 | **keep (engine)** | Commands, game rules, and server admin logic. |
| `game/world/` | 77 | 41,746 | **keep (engine)** | World ticks, chunks, lighting, and updates. |
| `game/items/` | 80 | 36,298 | **keep (engine)** | Item behaviors and tools. |
| `game/native_hooks/` | 388 | 32,426 | **unsure** | Horizon native-mod hooks; defer or drop if not needed. |
| `game/runtime/` | 70 | 31,465 | **keep (engine)** | Main game loop and runtime lifecycle. |
| `game/starling/` | 39 | 27,754 | **unsure** | Starling Android glue (keep touch/Android runtime, drop store/accounts/launcher). |
| `game/creatures/` | 5 | 3,336 | **keep (engine)** | Creature attributes and spawning. |
| `game/host/` | 3 | 472 | **keep (engine)** | Integrated host glue. |

## 3. Largest Root `.rs` Files in `horizon-client/src/` (Selected)

- **keep (engine):** `game.rs` (12,127), `entity_nbt.rs` (11,030), `save.rs` (10,342), `mobs.rs` (7,454), `motion.rs` (6,811), `entities.rs` (5,557), `advancements.rs` (3,750), `crafting.rs` (3,363), `projectiles.rs` (3,351), `item_sync.rs` (3,169), `net.rs` (3,165), `touch.rs` (2,908), `health.rs` (2,695), `stations.rs` (2,484), `join_seq.rs` (2,429), `animate_tick.rs` (2,183), `item_render.rs` (2,153), `android.rs` (1,754), `first_person.rs` (1,631), `vanillagen.rs` (1,380), `control.rs` (1,041).
- **drop (their UI):** `realms.rs` (12,900), `menu.rs` (5,549), `title.rs` (4,343), `ui_theme.rs` (1,101), `game_rules_screen.rs` (920), `landing.rs` (906), `social_screen.rs` (683), `accounts.rs` (656), `dialog_screen.rs` (643), `container_screen.rs` (532), `confirm_screen.rs` (371), `desktop.rs` (216).
- **unsure:** `android_control_ui.rs` (8,827 — in-game touch overlay, keep if using their touch controls), `android_control_theme.rs` (2,873), `mod_content.rs` (3,471), `carrier_store.rs` (2,077), `starling_store.rs` (721), `starling_releases.rs` (386).
