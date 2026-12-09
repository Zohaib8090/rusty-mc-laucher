//! Voxel chunk mesher with neighbor-aware face culling.

use mc_core::World;
use mc_proto::{blocks, BlockId, BlockPos, ChunkPos, Direction, MIN_Y};

/// Vertex layout for rendered block faces.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct BlockVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 4],
}

impl BlockVertex {
    pub const ATTRIBS: [wgpu::VertexAttribute; 3] = wgpu::vertex_attr_array![
        0 => Float32x3,
        1 => Float32x3,
        2 => Float32x4,
    ];

    /// Returns the `wgpu::VertexBufferLayout` for `BlockVertex`.
    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRIBS,
        }
    }
}

/// CPU-side indexed triangle mesh for a single 16×384×16 chunk.
#[derive(Debug, Clone, Default)]
pub struct ChunkMesh {
    pub vertices: Vec<BlockVertex>,
    pub indices: Vec<u32>,
}

impl ChunkMesh {
    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }
}

/// Returns base RGBA color for a `(block, face)` pair.
pub fn block_face_color(block: BlockId, face: Direction) -> [f32; 4] {
    let base = match block {
        blocks::STONE => [0.50, 0.50, 0.52, 1.0],
        blocks::DIRT => [0.52, 0.36, 0.24, 1.0],
        blocks::GRASS_BLOCK => match face {
            Direction::Up => [0.34, 0.68, 0.26, 1.0],
            Direction::Down => [0.52, 0.36, 0.24, 1.0],
            _ => [0.44, 0.54, 0.28, 1.0],
        },
        blocks::COBBLESTONE => [0.43, 0.43, 0.45, 1.0],
        blocks::OAK_PLANKS => [0.68, 0.52, 0.32, 1.0],
        blocks::BEDROCK => [0.22, 0.22, 0.24, 1.0],
        blocks::WATER => [0.18, 0.45, 0.82, 0.75],
        blocks::SAND => [0.85, 0.80, 0.58, 1.0],
        blocks::OAK_LOG => match face {
            Direction::Up | Direction::Down => [0.64, 0.50, 0.32, 1.0],
            _ => [0.40, 0.28, 0.16, 1.0],
        },
        blocks::OAK_LEAVES => [0.24, 0.54, 0.20, 1.0],
        _ => [0.75, 0.35, 0.75, 1.0],
    };

    let shade = match face {
        Direction::Up => 1.0,
        Direction::North | Direction::South => 0.86,
        Direction::East | Direction::West => 0.78,
        Direction::Down => 0.62,
    };

    [base[0] * shade, base[1] * shade, base[2] * shade, base[3]]
}

fn face_corners(x: f32, y: f32, z: f32, face: Direction) -> [[f32; 3]; 4] {
    match face {
        Direction::North => [
            [x + 1.0, y, z],
            [x, y, z],
            [x, y + 1.0, z],
            [x + 1.0, y + 1.0, z],
        ],
        Direction::South => [
            [x, y, z + 1.0],
            [x + 1.0, y, z + 1.0],
            [x + 1.0, y + 1.0, z + 1.0],
            [x, y + 1.0, z + 1.0],
        ],
        Direction::East => [
            [x + 1.0, y, z + 1.0],
            [x + 1.0, y, z],
            [x + 1.0, y + 1.0, z],
            [x + 1.0, y + 1.0, z + 1.0],
        ],
        Direction::West => [
            [x, y, z],
            [x, y, z + 1.0],
            [x, y + 1.0, z + 1.0],
            [x, y + 1.0, z],
        ],
        Direction::Up => [
            [x, y + 1.0, z + 1.0],
            [x + 1.0, y + 1.0, z + 1.0],
            [x + 1.0, y + 1.0, z],
            [x, y + 1.0, z],
        ],
        Direction::Down => [
            [x, y, z],
            [x + 1.0, y, z],
            [x + 1.0, y, z + 1.0],
            [x, y, z + 1.0],
        ],
    }
}

/// Builds a culled triangle mesh for `chunk_pos` using neighbor data from `world`.
pub fn mesh_chunk(world: &World, chunk_pos: ChunkPos) -> ChunkMesh {
    let mut mesh = ChunkMesh::default();
    let Some(chunk) = world.get_chunk(chunk_pos) else {
        return mesh;
    };

    let base_x = chunk_pos.x * 16;
    let base_z = chunk_pos.z * 16;

    for (sec_idx, section) in chunk.sections().iter().enumerate() {
        if section.is_empty() {
            continue;
        }
        let sec_base_y = MIN_Y + (sec_idx as i32) * 16;

        for ly in 0..16 {
            let wy = sec_base_y + ly as i32;
            for lz in 0..16 {
                let wz = base_z + lz as i32;
                for lx in 0..16 {
                    let block = section.get(lx, ly, lz);
                    if block == blocks::AIR {
                        continue;
                    }
                    let wx = base_x + lx as i32;
                    let pos = BlockPos::new(wx, wy, wz);

                    for face in Direction::ALL {
                        let neighbor_pos = pos.offset(face);
                        let neighbor = world.get_block(neighbor_pos);
                        if world.registry.is_opaque(neighbor) || (block == blocks::WATER && neighbor == blocks::WATER) {
                            continue;
                        }

                        let start_idx = mesh.vertices.len() as u32;
                        let normal = face.normal();
                        let color = block_face_color(block, face);
                        let corners = face_corners(wx as f32, wy as f32, wz as f32, face);

                        for corner in corners {
                            mesh.vertices.push(BlockVertex {
                                position: corner,
                                normal,
                                color,
                            });
                        }

                        mesh.indices.extend_from_slice(&[
                            start_idx,
                            start_idx + 1,
                            start_idx + 2,
                            start_idx,
                            start_idx + 2,
                            start_idx + 3,
                        ]);
                    }
                }
            }
        }
    }

    mesh
}
