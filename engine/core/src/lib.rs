//! Headless Rust Minecraft engine: ECS world, 20 TPS tick loop,
//! deterministic terrain generation, voxel raycasting, AABB player physics,
//! and Fabric-first registries.

use std::collections::{HashMap, HashSet};

use mc_proto::{blocks, BlockId, BlockPos, Chunk, ChunkPos, Direction, ItemId, MIN_Y};

/// Target simulation rate in ticks per second.
pub const TICKS_PER_SECOND: u32 = 20;
/// Fixed tick duration in seconds (`1 / 20`).
pub const TICK_DT: f64 = 1.0 / (TICKS_PER_SECOND as f64);

/// Properties for a registered block type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockProps {
    pub name: String,
    pub solid: bool,
    pub opaque: bool,
}

/// Core registry holding blocks and items registered by the engine and Fabric mods.
#[derive(Debug, Default)]
pub struct Registry {
    blocks: Vec<BlockProps>,
    items: Vec<String>,
}

impl Registry {
    /// Creates an empty registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a registry pre-populated with canonical vanilla blocks.
    pub fn with_vanilla_defaults() -> Self {
        let mut reg = Self::new();
        reg.register_block_with_props("minecraft:air", false, false); // 0
        reg.register_block_with_props("minecraft:stone", true, true); // 1
        reg.register_block_with_props("minecraft:dirt", true, true); // 2
        reg.register_block_with_props("minecraft:grass_block", true, true); // 3
        reg.register_block_with_props("minecraft:cobblestone", true, true); // 4
        reg.register_block_with_props("minecraft:oak_planks", true, true); // 5
        reg.register_block_with_props("minecraft:bedrock", true, true); // 6
        reg.register_block_with_props("minecraft:water", false, false); // 7
        reg.register_block_with_props("minecraft:sand", true, true); // 8
        reg.register_block_with_props("minecraft:oak_log", true, true); // 9
        reg.register_block_with_props("minecraft:oak_leaves", true, false); // 10
        reg
    }

    /// Registers a solid opaque block and returns its `BlockId`.
    pub fn register_block(&mut self, id: impl Into<String>) -> BlockId {
        self.register_block_with_props(id, true, true)
    }

    /// Registers a block with explicit `solid` and `opaque` flags.
    pub fn register_block_with_props(
        &mut self,
        id: impl Into<String>,
        solid: bool,
        opaque: bool,
    ) -> BlockId {
        let idx = self.blocks.len() as u32;
        self.blocks.push(BlockProps {
            name: id.into(),
            solid,
            opaque,
        });
        BlockId(idx)
    }

    /// Registers a namespaced item identifier (e.g. `"minecraft:stick"`).
    pub fn register_item(&mut self, id: impl Into<String>) -> ItemId {
        let idx = self.items.len() as u32;
        self.items.push(id.into());
        ItemId(idx)
    }

    /// Returns `true` if `block` has collision.
    pub fn is_solid(&self, block: BlockId) -> bool {
        self.blocks
            .get(block.0 as usize)
            .map(|b| b.solid)
            .unwrap_or(false)
    }

    /// Returns `true` if `block` occludes neighboring faces.
    pub fn is_opaque(&self, block: BlockId) -> bool {
        self.blocks
            .get(block.0 as usize)
            .map(|b| b.opaque)
            .unwrap_or(false)
    }

    /// Returns the number of registered blocks.
    pub fn block_count(&self) -> usize {
        self.blocks.len()
    }

    /// Returns the number of registered items.
    pub fn item_count(&self) -> usize {
        self.items.len()
    }
}

/// Deterministic seeded terrain generator.
#[derive(Debug, Clone, Copy)]
pub struct TerrainGenerator {
    pub seed: u64,
    pub sea_level: i32,
}

impl Default for TerrainGenerator {
    fn default() -> Self {
        Self {
            seed: 0x5255_5354_594D_43u64,
            sea_level: 62,
        }
    }
}

impl TerrainGenerator {
    fn hash2d(&self, x: i32, z: i32) -> f64 {
        let mut h = self
            .seed
            .wrapping_add((x as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))
            ^ (z as i64 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        h ^= h >> 31;
        ((h >> 11) as f64) / ((1u64 << 53) as f64)
    }

    fn value_noise(&self, x: f64, z: f64) -> f64 {
        let ix = x.floor() as i32;
        let iz = z.floor() as i32;
        let fx = x - (ix as f64);
        let fz = z - (iz as f64);
        let ux = fx * fx * (3.0 - 2.0 * fx);
        let uz = fz * fz * (3.0 - 2.0 * fz);

        let a = self.hash2d(ix, iz);
        let b = self.hash2d(ix + 1, iz);
        let c = self.hash2d(ix, iz + 1);
        let d = self.hash2d(ix + 1, iz + 1);

        let ab = a + (b - a) * ux;
        let cd = c + (d - c) * ux;
        ab + (cd - ab) * uz
    }

    /// Computes surface height at world `(wx, wz)`.
    pub fn surface_height(&self, wx: i32, wz: i32) -> i32 {
        let n1 = self.value_noise(wx as f64 * 0.025, wz as f64 * 0.025);
        let n2 = self.value_noise(wx as f64 * 0.08, wz as f64 * 0.08) * 0.35;
        let combined = (n1 + n2) / 1.35;
        56 + (combined * 20.0).round() as i32
    }

    /// Generates a full 16×384×16 chunk column at `pos`.
    pub fn generate_chunk(&self, pos: ChunkPos) -> Chunk {
        let mut chunk = Chunk::new(pos);
        let base_x = pos.x * 16;
        let base_z = pos.z * 16;

        for lx in 0..16 {
            for lz in 0..16 {
                let wx = base_x + lx as i32;
                let wz = base_z + lz as i32;
                let top = self.surface_height(wx, wz);

                chunk.set_block(lx, MIN_Y, lz, blocks::BEDROCK);
                for y in (MIN_Y + 1)..top {
                    let block = if y >= top - 3 {
                        if top <= self.sea_level + 1 {
                            blocks::SAND
                        } else {
                            blocks::DIRT
                        }
                    } else {
                        blocks::STONE
                    };
                    chunk.set_block(lx, y, lz, block);
                }

                let surface_block = if top <= self.sea_level + 1 {
                    blocks::SAND
                } else {
                    blocks::GRASS_BLOCK
                };
                chunk.set_block(lx, top, lz, surface_block);

                if top < self.sea_level {
                    for y in (top + 1)..=self.sea_level {
                        chunk.set_block(lx, y, lz, blocks::WATER);
                    }
                }
            }
        }

        // Deterministic sparse oak tree in chunk interior if dry land.
        if (pos.x + pos.z).rem_euclid(3) == 0 && self.hash2d(pos.x * 17, pos.z * 31) > 0.45 {
            let tx = 8usize;
            let tz = 8usize;
            let ground = self.surface_height(base_x + tx as i32, base_z + tz as i32);
            if ground > self.sea_level + 1 {
                for dy in 1..=4 {
                    chunk.set_block(tx, ground + dy, tz, blocks::OAK_LOG);
                }
                for dx in -2i32..=2 {
                    for dz in -2i32..=2 {
                        for dy in 3i32..=5 {
                            if dx.abs() + dz.abs() <= 3 {
                                let lx = (tx as i32 + dx) as usize;
                                let lz = (tz as i32 + dz) as usize;
                                if chunk.get_block(lx, ground + dy, lz) == blocks::AIR {
                                    chunk.set_block(lx, ground + dy, lz, blocks::OAK_LEAVES);
                                }
                            }
                        }
                    }
                }
            }
        }

        chunk
    }
}

/// Result of a DDA voxel raycast into the world.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RaycastHit {
    pub block_pos: BlockPos,
    pub adjacent_pos: BlockPos,
    pub face: Direction,
    pub distance: f64,
}

/// Headless Minecraft world state driving terrain, blocks, and simulation ticks.
#[derive(Debug)]
pub struct World {
    pub tick: u64,
    pub registry: Registry,
    pub generator: TerrainGenerator,
    chunks: HashMap<ChunkPos, Chunk>,
    dirty_chunks: HashSet<ChunkPos>,
}

impl Default for World {
    fn default() -> Self {
        Self::new()
    }
}

impl World {
    /// Creates a new world with vanilla block registries and terrain generator.
    pub fn new() -> Self {
        Self {
            tick: 0,
            registry: Registry::with_vanilla_defaults(),
            generator: TerrainGenerator::default(),
            chunks: HashMap::new(),
            dirty_chunks: HashSet::new(),
        }
    }

    /// Ensures the chunk at `pos` is generated and loaded.
    pub fn ensure_chunk(&mut self, pos: ChunkPos) -> &Chunk {
        if !self.chunks.contains_key(&pos) {
            let chunk = self.generator.generate_chunk(pos);
            self.chunks.insert(pos, chunk);
            self.dirty_chunks.insert(pos);
        }
        self.chunks.get(&pos).expect("just inserted")
    }

    /// Generates all chunks within `radius` chunks of `center`.
    pub fn generate_radius(&mut self, center: ChunkPos, radius: i32) {
        for dx in -radius..=radius {
            for dz in -radius..=radius {
                self.ensure_chunk(ChunkPos {
                    x: center.x + dx,
                    z: center.z + dz,
                });
            }
        }
    }

    /// Returns a reference to a loaded chunk, if present.
    pub fn get_chunk(&self, pos: ChunkPos) -> Option<&Chunk> {
        self.chunks.get(&pos)
    }

    /// Returns the number of loaded chunks.
    pub fn loaded_chunk_count(&self) -> usize {
        self.chunks.len()
    }

    /// Drains chunk positions whose meshes need rebuilding.
    pub fn take_dirty_chunks(&mut self) -> Vec<ChunkPos> {
        self.dirty_chunks.drain().collect()
    }

    /// Gets the block at `pos`, returning `blocks::AIR` if the chunk is unloaded.
    pub fn get_block(&self, pos: BlockPos) -> BlockId {
        let cp = pos.chunk_pos();
        let Some(chunk) = self.chunks.get(&cp) else {
            return blocks::AIR;
        };
        let (lx, y, lz) = pos.local_coords();
        chunk.get_block(lx, y, lz)
    }

    /// Sets the block at `pos` (loading the chunk if needed) and marks affected chunks dirty.
    pub fn set_block(&mut self, pos: BlockPos, block: BlockId) -> bool {
        let cp = pos.chunk_pos();
        if !self.chunks.contains_key(&cp) {
            self.ensure_chunk(cp);
        }
        let (lx, y, lz) = pos.local_coords();
        if let Some(chunk) = self.chunks.get_mut(&cp) {
            chunk.set_block(lx, y, lz, block);
            self.dirty_chunks.insert(cp);
            if lx == 0 {
                self.dirty_chunks.insert(ChunkPos { x: cp.x - 1, z: cp.z });
            } else if lx == 15 {
                self.dirty_chunks.insert(ChunkPos { x: cp.x + 1, z: cp.z });
            }
            if lz == 0 {
                self.dirty_chunks.insert(ChunkPos { x: cp.x, z: cp.z - 1 });
            } else if lz == 15 {
                self.dirty_chunks.insert(ChunkPos { x: cp.x, z: cp.z + 1 });
            }
            return true;
        }
        false
    }

    /// Performs a DDA voxel raycast from `origin` along unit vector `dir` up to `max_dist`.
    pub fn raycast(&self, origin: [f64; 3], dir: [f64; 3], max_dist: f64) -> Option<RaycastHit> {
        let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
        if len < 1e-9 {
            return None;
        }
        let dx = dir[0] / len;
        let dy = dir[1] / len;
        let dz = dir[2] / len;

        let mut bx = origin[0].floor() as i32;
        let mut by = origin[1].floor() as i32;
        let mut bz = origin[2].floor() as i32;

        let step_x = if dx > 0.0 { 1 } else { -1 };
        let step_y = if dy > 0.0 { 1 } else { -1 };
        let step_z = if dz > 0.0 { 1 } else { -1 };

        let t_delta_x = if dx.abs() < 1e-12 { f64::INFINITY } else { (1.0 / dx).abs() };
        let t_delta_y = if dy.abs() < 1e-12 { f64::INFINITY } else { (1.0 / dy).abs() };
        let t_delta_z = if dz.abs() < 1e-12 { f64::INFINITY } else { (1.0 / dz).abs() };

        let mut t_max_x = if dx > 0.0 {
            ((bx as f64 + 1.0) - origin[0]) * t_delta_x
        } else {
            (origin[0] - bx as f64) * t_delta_x
        };
        let mut t_max_y = if dy > 0.0 {
            ((by as f64 + 1.0) - origin[1]) * t_delta_y
        } else {
            (origin[1] - by as f64) * t_delta_y
        };
        let mut t_max_z = if dz > 0.0 {
            ((bz as f64 + 1.0) - origin[2]) * t_delta_z
        } else {
            (origin[2] - bz as f64) * t_delta_z
        };

        let mut dist = 0.0;
        let mut hit_face = Direction::Up;

        while dist <= max_dist {
            let pos = BlockPos::new(bx, by, bz);
            let block = self.get_block(pos);
            if block != blocks::AIR && block != blocks::WATER {
                return Some(RaycastHit {
                    block_pos: pos,
                    adjacent_pos: pos.offset(hit_face),
                    face: hit_face,
                    distance: dist,
                });
            }

            if t_max_x < t_max_y && t_max_x < t_max_z {
                dist = t_max_x;
                t_max_x += t_delta_x;
                bx += step_x;
                hit_face = if step_x > 0 { Direction::West } else { Direction::East };
            } else if t_max_y < t_max_z {
                dist = t_max_y;
                t_max_y += t_delta_y;
                by += step_y;
                hit_face = if step_y > 0 { Direction::Down } else { Direction::Up };
            } else {
                dist = t_max_z;
                t_max_z += t_delta_z;
                bz += step_z;
                hit_face = if step_z > 0 { Direction::North } else { Direction::South };
            }
        }

        None
    }

    /// Advances the simulation by a single game tick.
    pub fn step_tick(&mut self) {
        self.tick += 1;
    }
}

/// First-person player state with AABB collision against solid blocks.
#[derive(Debug, Clone)]
pub struct Player {
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    pub selected_block: BlockId,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            position: [8.5, 80.0, 8.5],
            velocity: [0.0, 0.0, 0.0],
            yaw: 0.0,
            pitch: 0.0,
            on_ground: false,
            selected_block: blocks::COBBLESTONE,
        }
    }
}

impl Player {
    const HALF_WIDTH: f64 = 0.3;
    const HEIGHT: f64 = 1.8;
    const EYE_HEIGHT: f64 = 1.62;
    const GRAVITY: f64 = -28.0;
    const JUMP_SPEED: f64 = 9.0;
    const MOVE_SPEED: f64 = 5.5;

    /// Returns world-space eye coordinates for camera and raycasting.
    pub fn eye_position(&self) -> [f64; 3] {
        [
            self.position[0],
            self.position[1] + Self::EYE_HEIGHT,
            self.position[2],
        ]
    }

    /// Returns the normalized look direction vector from `yaw` and `pitch` (radians).
    pub fn look_direction(&self) -> [f64; 3] {
        let cy = (self.yaw as f64).cos();
        let sy = (self.yaw as f64).sin();
        let cp = (self.pitch as f64).cos();
        let sp = (self.pitch as f64).sin();
        [sy * cp, sp, -cy * cp]
    }

    /// Applies horizontal movement and optional jump impulse.
    pub fn apply_input(&mut self, forward: f64, strafe: f64, jump: bool) {
        let sy = (self.yaw as f64).sin();
        let cy = (self.yaw as f64).cos();

        let mut mx = sy * forward + cy * strafe;
        let mut mz = -cy * forward + sy * strafe;
        let mag = (mx * mx + mz * mz).sqrt();
        if mag > 1e-6 {
            mx = (mx / mag) * Self::MOVE_SPEED;
            mz = (mz / mag) * Self::MOVE_SPEED;
        }
        self.velocity[0] = mx;
        self.velocity[2] = mz;

        if jump && self.on_ground {
            self.velocity[1] = Self::JUMP_SPEED;
            self.on_ground = false;
        }
    }

    fn collides(&self, world: &World, pos: [f64; 3]) -> bool {
        let min_x = (pos[0] - Self::HALF_WIDTH).floor() as i32;
        let max_x = (pos[0] + Self::HALF_WIDTH).floor() as i32;
        let min_y = pos[1].floor() as i32;
        let max_y = (pos[1] + Self::HEIGHT - 1e-4).floor() as i32;
        let min_z = (pos[2] - Self::HALF_WIDTH).floor() as i32;
        let max_z = (pos[2] + Self::HALF_WIDTH).floor() as i32;

        for bx in min_x..=max_x {
            for by in min_y..=max_y {
                for bz in min_z..=max_z {
                    let block = world.get_block(BlockPos::new(bx, by, bz));
                    if world.registry.is_solid(block) {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Steps player gravity and AABB collision resolution by `dt` seconds.
    pub fn step_physics(&mut self, world: &World, dt: f64) {
        self.velocity[1] += Self::GRAVITY * dt;

        // X axis
        let next_x = [
            self.position[0] + self.velocity[0] * dt,
            self.position[1],
            self.position[2],
        ];
        if !self.collides(world, next_x) {
            self.position[0] = next_x[0];
        } else {
            self.velocity[0] = 0.0;
        }

        // Z axis
        let next_z = [
            self.position[0],
            self.position[1],
            self.position[2] + self.velocity[2] * dt,
        ];
        if !self.collides(world, next_z) {
            self.position[2] = next_z[2];
        } else {
            self.velocity[2] = 0.0;
        }

        // Y axis
        let next_y = [
            self.position[0],
            self.position[1] + self.velocity[1] * dt,
            self.position[2],
        ];
        if !self.collides(world, next_y) {
            self.position[1] = next_y[1];
            self.on_ground = false;
        } else {
            if self.velocity[1] < 0.0 {
                self.on_ground = true;
            }
            self.velocity[1] = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn world_advances_ticks_and_registers_entries() {
        let mut world = World::new();
        let custom = world.registry.register_block("example:ruby_ore");
        assert!(custom.0 >= 11);
        world.step_tick();
        assert_eq!(world.tick, 1);
    }

    #[test]
    fn raycast_hits_placed_block_and_reports_adjacent_face() {
        let mut world = World::new();
        world.ensure_chunk(ChunkPos { x: 0, z: 0 });
        world.set_block(BlockPos::new(5, 90, 5), blocks::STONE);

        let hit = world
            .raycast([5.5, 90.5, 1.5], [0.0, 0.0, 1.0], 8.0)
            .expect("should hit stone");
        assert_eq!(hit.block_pos, BlockPos::new(5, 90, 5));
        assert_eq!(hit.face, Direction::North);
        assert_eq!(hit.adjacent_pos, BlockPos::new(5, 90, 4));
    }

    #[test]
    fn player_falls_and_lands_on_generated_terrain() {
        let mut world = World::new();
        world.ensure_chunk(ChunkPos { x: 0, z: 0 });
        let ground_y = world.generator.surface_height(8, 8).max(world.generator.sea_level);

        let mut player = Player {
            position: [8.5, (ground_y as f64) + 4.0, 8.5],
            ..Default::default()
        };

        for _ in 0..60 {
            player.step_physics(&world, TICK_DT);
        }
        assert!(player.on_ground);
        assert!(player.position[1] >= ground_y as f64);
    }
}
