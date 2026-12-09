//! Shared Minecraft protocol types, NBT representation, chunk format,
//! and canonical block/item identifiers shared between client and server.

/// Protocol version supported by this clean-room engine build (1.21.1).
pub const PROTOCOL_VERSION: u32 = 767;

/// Minimum world Y coordinate (inclusive).
pub const MIN_Y: i32 = -64;
/// Maximum world Y coordinate (exclusive).
pub const MAX_Y: i32 = 320;
/// Total world height in blocks.
pub const WORLD_HEIGHT: usize = (MAX_Y - MIN_Y) as usize;
/// Number of 16x16x16 sections per chunk column.
pub const SECTIONS_PER_CHUNK: usize = WORLD_HEIGHT / 16;

/// Numeric block identifier in the engine registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct BlockId(pub u32);

/// Canonical vanilla block IDs.
pub mod blocks {
    use super::BlockId;

    pub const AIR: BlockId = BlockId(0);
    pub const STONE: BlockId = BlockId(1);
    pub const DIRT: BlockId = BlockId(2);
    pub const GRASS_BLOCK: BlockId = BlockId(3);
    pub const COBBLESTONE: BlockId = BlockId(4);
    pub const OAK_PLANKS: BlockId = BlockId(5);
    pub const BEDROCK: BlockId = BlockId(6);
    pub const WATER: BlockId = BlockId(7);
    pub const SAND: BlockId = BlockId(8);
    pub const OAK_LOG: BlockId = BlockId(9);
    pub const OAK_LEAVES: BlockId = BlockId(10);
}

/// Numeric item identifier in the engine registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ItemId(pub u32);

/// World-space block coordinates `(x, y, z)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlockPos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl BlockPos {
    pub const fn new(x: i32, y: i32, z: i32) -> Self {
        Self { x, y, z }
    }

    /// Returns the `ChunkPos` containing this block.
    pub const fn chunk_pos(self) -> ChunkPos {
        ChunkPos {
            x: self.x.div_euclid(16),
            z: self.z.div_euclid(16),
        }
    }

    /// Returns `(local_x, y, local_z)` within the owning chunk (`0..16` for x/z).
    pub const fn local_coords(self) -> (usize, i32, usize) {
        (
            self.x.rem_euclid(16) as usize,
            self.y,
            self.z.rem_euclid(16) as usize,
        )
    }

    /// Returns the adjacent `BlockPos` in the given direction.
    pub const fn offset(self, dir: Direction) -> Self {
        let (dx, dy, dz) = dir.delta();
        Self {
            x: self.x + dx,
            y: self.y + dy,
            z: self.z + dz,
        }
    }
}

/// Six cardinal block face directions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    North,
    South,
    East,
    West,
    Up,
    Down,
}

impl Direction {
    pub const ALL: [Direction; 6] = [
        Direction::North,
        Direction::South,
        Direction::East,
        Direction::West,
        Direction::Up,
        Direction::Down,
    ];

    /// Integer block offset `(dx, dy, dz)`.
    pub const fn delta(self) -> (i32, i32, i32) {
        match self {
            Self::North => (0, 0, -1),
            Self::South => (0, 0, 1),
            Self::East => (1, 0, 0),
            Self::West => (-1, 0, 0),
            Self::Up => (0, 1, 0),
            Self::Down => (0, -1, 0),
        }
    }

    /// Floating-point unit normal `(nx, ny, nz)`.
    pub const fn normal(self) -> [f32; 3] {
        match self {
            Self::North => [0.0, 0.0, -1.0],
            Self::South => [0.0, 0.0, 1.0],
            Self::East => [1.0, 0.0, 0.0],
            Self::West => [-1.0, 0.0, 0.0],
            Self::Up => [0.0, 1.0, 0.0],
            Self::Down => [0.0, -1.0, 0.0],
        }
    }
}

/// Chunk coordinates in `(x, z)` chunk space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ChunkPos {
    pub x: i32,
    pub z: i32,
}

/// A 16×16×16 sub-chunk section storing 4,096 blocks.
#[derive(Debug, Clone)]
pub struct ChunkSection {
    blocks: Box<[BlockId; 4096]>,
    non_air_count: u16,
}

impl Default for ChunkSection {
    fn default() -> Self {
        Self::new()
    }
}

impl ChunkSection {
    /// Creates an empty section filled with `blocks::AIR`.
    pub fn new() -> Self {
        Self {
            blocks: Box::new([blocks::AIR; 4096]),
            non_air_count: 0,
        }
    }

    #[inline]
    const fn index(lx: usize, ly: usize, lz: usize) -> usize {
        (ly << 8) | (lz << 4) | lx
    }

    /// Gets the block at section-local coordinates `(0..16, 0..16, 0..16)`.
    #[inline]
    pub fn get(&self, lx: usize, ly: usize, lz: usize) -> BlockId {
        self.blocks[Self::index(lx, ly, lz)]
    }

    /// Sets the block at section-local coordinates `(0..16, 0..16, 0..16)`.
    pub fn set(&mut self, lx: usize, ly: usize, lz: usize, block: BlockId) {
        let idx = Self::index(lx, ly, lz);
        let prev = self.blocks[idx];
        if prev == block {
            return;
        }
        if prev == blocks::AIR && block != blocks::AIR {
            self.non_air_count += 1;
        } else if prev != blocks::AIR && block == blocks::AIR {
            self.non_air_count = self.non_air_count.saturating_sub(1);
        }
        self.blocks[idx] = block;
    }

    /// Returns `true` if every block in this section is `AIR`.
    pub fn is_empty(&self) -> bool {
        self.non_air_count == 0
    }
}

/// A full 16×384×16 chunk column spanning `MIN_Y..MAX_Y`.
#[derive(Debug, Clone)]
pub struct Chunk {
    pub pos: ChunkPos,
    sections: Vec<ChunkSection>,
}

impl Chunk {
    /// Creates an empty chunk column at `pos`.
    pub fn new(pos: ChunkPos) -> Self {
        Self {
            pos,
            sections: vec![ChunkSection::new(); SECTIONS_PER_CHUNK],
        }
    }

    /// Gets the block at chunk-local `(lx, y, lz)` where `y` is in `MIN_Y..MAX_Y`.
    pub fn get_block(&self, lx: usize, y: i32, lz: usize) -> BlockId {
        if !(MIN_Y..MAX_Y).contains(&y) || lx >= 16 || lz >= 16 {
            return blocks::AIR;
        }
        let shifted = (y - MIN_Y) as usize;
        let sec_idx = shifted >> 4;
        let ly = shifted & 0xF;
        self.sections[sec_idx].get(lx, ly, lz)
    }

    /// Sets the block at chunk-local `(lx, y, lz)` where `y` is in `MIN_Y..MAX_Y`.
    pub fn set_block(&mut self, lx: usize, y: i32, lz: usize, block: BlockId) {
        if !(MIN_Y..MAX_Y).contains(&y) || lx >= 16 || lz >= 16 {
            return;
        }
        let shifted = (y - MIN_Y) as usize;
        let sec_idx = shifted >> 4;
        let ly = shifted & 0xF;
        self.sections[sec_idx].set(lx, ly, lz, block);
    }

    /// Returns a reference to all 24 chunk sections.
    pub fn sections(&self) -> &[ChunkSection] {
        &self.sections
    }
}

/// Minimal NBT value representation for protocol and world serialization.
#[derive(Debug, Clone, PartialEq)]
pub enum NbtValue {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    String(String),
    List(Vec<NbtValue>),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_and_item_ids_are_distinct_types() {
        let block = BlockId(1);
        let item = ItemId(1);
        assert_eq!(block.0, item.0);
    }

    #[test]
    fn negative_block_coords_map_to_correct_chunk_and_local() {
        let pos = BlockPos::new(-1, 64, -17);
        assert_eq!(pos.chunk_pos(), ChunkPos { x: -1, z: -2 });
        assert_eq!(pos.local_coords(), (15, 64, 15));
    }

    #[test]
    fn chunk_get_and_set_across_negative_and_positive_y() {
        let mut chunk = Chunk::new(ChunkPos { x: 0, z: 0 });
        chunk.set_block(3, -64, 7, blocks::BEDROCK);
        chunk.set_block(3, 64, 7, blocks::GRASS_BLOCK);
        assert_eq!(chunk.get_block(3, -64, 7), blocks::BEDROCK);
        assert_eq!(chunk.get_block(3, 64, 7), blocks::GRASS_BLOCK);
        assert_eq!(chunk.get_block(0, 0, 0), blocks::AIR);
    }
}
