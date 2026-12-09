//! Perspective camera and GPU uniform buffer layout.

use glam::{Mat4, Vec3};
use mc_core::Player;

/// Perspective camera for 3D world rendering.
#[derive(Debug, Clone)]
pub struct Camera {
    pub position: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub fov_y_radians: f32,
    pub aspect: f32,
    pub z_near: f32,
    pub z_far: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            position: Vec3::new(8.5, 80.0, 8.5),
            yaw: 0.0,
            pitch: 0.0,
            fov_y_radians: 70.0_f32.to_radians(),
            aspect: 16.0 / 9.0,
            z_near: 0.1,
            z_far: 512.0,
        }
    }
}

impl Camera {
    /// Builds a camera aligned to the player's eye position and orientation.
    pub fn from_player(player: &Player, aspect: f32) -> Self {
        let eye = player.eye_position();
        Self {
            position: Vec3::new(eye[0] as f32, eye[1] as f32, eye[2] as f32),
            yaw: player.yaw,
            pitch: player.pitch,
            aspect,
            ..Default::default()
        }
    }

    /// Computes the combined view-projection matrix in `wgpu` NDC coordinates.
    pub fn view_proj_matrix(&self) -> Mat4 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        let forward = Vec3::new(sy * cp, sp, -cy * cp).normalize();
        let view = Mat4::look_to_rh(self.position, forward, Vec3::Y);
        let proj = Mat4::perspective_rh(self.fov_y_radians, self.aspect, self.z_near, self.z_far);
        proj * view
    }
}

/// GPU-uploadable camera uniform matrix.
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct CameraUniform {
    pub view_proj: [[f32; 4]; 4],
}

impl CameraUniform {
    pub fn from_camera(camera: &Camera) -> Self {
        Self {
            view_proj: camera.view_proj_matrix().to_cols_array_2d(),
        }
    }
}
