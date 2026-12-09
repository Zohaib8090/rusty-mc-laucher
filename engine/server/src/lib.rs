//! Integrated local and dedicated Rust server sharing `mc-core` and `mc-proto`.

use mc_core::{Player, TICK_DT, World};
use mc_proto::{blocks, BlockPos, ChunkPos, PROTOCOL_VERSION};

/// Server execution mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerMode {
    Integrated,
    Dedicated,
}

/// Integrated or dedicated Minecraft server instance owning a `World` and active players.
#[derive(Debug)]
pub struct Server {
    pub mode: ServerMode,
    pub world: World,
    pub players: Vec<Player>,
    pub view_distance: i32,
}

impl Server {
    /// Creates a new server in the specified mode with a default spawn chunk radius.
    pub fn new(mode: ServerMode) -> Self {
        let mut world = World::new();
        let spawn_chunk = ChunkPos { x: 0, z: 0 };
        world.generate_radius(spawn_chunk, 2);

        let ground_y = world
            .generator
            .surface_height(8, 8)
            .max(world.generator.sea_level);
        let player = Player {
            position: [8.5, (ground_y as f64) + 2.0, 8.5],
            ..Default::default()
        };

        Self {
            mode,
            world,
            players: vec![player],
            view_distance: 2,
        }
    }

    /// Returns the protocol version advertised by this server.
    pub fn protocol_version(&self) -> u32 {
        PROTOCOL_VERSION
    }

    /// Breaks the block targeted by player `player_idx` within reach (`5.0` blocks).
    pub fn player_break_block(&mut self, player_idx: usize) -> Option<BlockPos> {
        let player = self.players.get(player_idx)?;
        let hit = self
            .world
            .raycast(player.eye_position(), player.look_direction(), 5.0)?;
        if hit.block_pos.y <= mc_proto::MIN_Y {
            return None;
        }
        self.world.set_block(hit.block_pos, blocks::AIR);
        Some(hit.block_pos)
    }

    /// Places the player's selected block adjacent to the targeted face within reach (`5.0` blocks).
    pub fn player_place_block(&mut self, player_idx: usize) -> Option<BlockPos> {
        let player = self.players.get(player_idx)?;
        let selected = player.selected_block;
        let hit = self
            .world
            .raycast(player.eye_position(), player.look_direction(), 5.0)?;
        if self.world.get_block(hit.adjacent_pos) == blocks::AIR {
            self.world.set_block(hit.adjacent_pos, selected);
            return Some(hit.adjacent_pos);
        }
        None
    }

    /// Steps chunk loading around players, player physics, and the 20 TPS world tick.
    pub fn tick(&mut self) {
        for player in &self.players {
            let cp = BlockPos::new(
                player.position[0].floor() as i32,
                player.position[1].floor() as i32,
                player.position[2].floor() as i32,
            )
            .chunk_pos();
            self.world.generate_radius(cp, self.view_distance);
        }

        for player in &mut self.players {
            player.step_physics(&self.world, TICK_DT);
        }

        self.world.step_tick();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_ticks_world_and_loads_spawn_chunks() {
        let mut server = Server::new(ServerMode::Integrated);
        assert_eq!(server.world.loaded_chunk_count(), 25); // 5x5 radius=2
        for _ in 0..40 {
            server.tick();
        }
        assert_eq!(server.world.tick, 40);
        assert!(server.players[0].on_ground);
        assert_eq!(server.protocol_version(), PROTOCOL_VERSION);
    }

    #[test]
    fn player_can_place_and_break_blocks_via_raycast() {
        let mut server = Server::new(ServerMode::Integrated);
        server.players[0].position = [8.5, 100.0, 8.5];
        server.players[0].yaw = 0.0; // looking toward -Z
        server.players[0].pitch = 0.0;

        let target = BlockPos::new(8, 101, 5);
        server.world.set_block(target, blocks::STONE);

        let placed = server.player_place_block(0).expect("should place block");
        assert_eq!(placed, BlockPos::new(8, 101, 6));
        assert_eq!(server.world.get_block(placed), blocks::COBBLESTONE);

        let broken = server.player_break_block(0).expect("should break placed block");
        assert_eq!(broken, placed);
        assert_eq!(server.world.get_block(placed), blocks::AIR);
    }
}
