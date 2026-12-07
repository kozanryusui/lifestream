//! Performs wrapping and spatial decomposition in world coordinates.
//!
//! Terrain source coordinates already use Y-up axes. Loading maps each source
//! world unit to one Bevy unit. Simulation retains flat X/Z and Y height;
//! presentation applies curvature without changing physical coordinates.

use bevy::prelude::*;

/// World width in X units.
pub const WORLD_WIDTH: i32 = 0x48000;
/// World depth in Z units.
pub const WORLD_DEPTH: i32 = 0x38000;
/// Mesh edge length in X/Z world units.
pub const MESH_EXTENT: i32 = 0x2000;
/// Number of terrain meshes around the world X axis.
pub const MESH_COLUMNS: i32 = WORLD_WIDTH / MESH_EXTENT;
/// Number of terrain meshes around the world Z axis.
pub const MESH_ROWS: i32 = WORLD_DEPTH / MESH_EXTENT;

/// Chooses how an exactly antipodal displacement is represented.
#[derive(Debug, Clone, Copy)]
pub enum NearbyImage {
    /// Rendering represents a positive half-world displacement as negative.
    Display,
    /// Collision preserves the sign of an exact half-world displacement.
    Collision,
}

/// Describes a canonical point's mesh and mesh-local position.
#[derive(Debug, Clone, Copy)]
pub struct WorldLocation {
    /// Canonical X/Z mesh indices, within 36 by 28 meshes.
    pub mesh: IVec2,
    /// X/Z position inside the mesh in world units, each in 0..0x2000.
    pub local: Vec2,
}

/// Wraps arbitrary world X/Z coordinates while preserving Y height.
pub fn canonical(position: &Vec3) -> Vec3 {
    Vec3::new(
        position.x.rem_euclid(WORLD_WIDTH as f32),
        position.y,
        position.z.rem_euclid(WORLD_DEPTH as f32),
    )
}

/// Decomposes an arbitrary world position into canonical spatial indices.
pub fn locate(position: &Vec3) -> WorldLocation {
    let position = canonical(position);
    let extent = MESH_EXTENT as f32;
    let mesh = IVec2::new(
        (position.x / extent).floor() as i32,
        (position.z / extent).floor() as i32,
    );
    WorldLocation {
        local: Vec2::new(position.x % extent, position.z % extent),
        mesh,
    }
}

/// Changes a world point's mesh while retaining its mesh-local X/Z and height.
pub fn replace_mesh(position: &Vec3, mesh: IVec2) -> Vec3 {
    let local = locate(position).local;
    Vec3::new(
        mesh.x.rem_euclid(MESH_COLUMNS) as f32 * MESH_EXTENT as f32 + local.x,
        position.y,
        mesh.y.rem_euclid(MESH_ROWS) as f32 * MESH_EXTENT as f32 + local.y,
    )
}

/// Changes a world point's mesh-local X/Z while retaining its mesh and height.
pub fn replace_local(position: &Vec3, local: Vec2) -> Vec3 {
    let mesh = locate(position).mesh;
    Vec3::new(
        mesh.x as f32 * MESH_EXTENT as f32 + local.x,
        position.y,
        mesh.y as f32 * MESH_EXTENT as f32 + local.y,
    )
}

/// Returns nearby-image X/Z displacement in world units.
pub fn displacement(from: &Vec3, to: &Vec3, policy: NearbyImage) -> Vec2 {
    let mut result = [0.0; 2];
    for ((out, (start, end)), extent) in result
        .iter_mut()
        .zip([(from.x, to.x), (from.z, to.z)])
        .zip([WORLD_WIDTH as f32, WORLD_DEPTH as f32])
    {
        let span = extent;
        let delta = end - start;
        let mut nearby = delta % span;
        if nearby < -span / 2.0 {
            nearby += span;
        }
        if nearby > span / 2.0 || (nearby == span / 2.0 && matches!(policy, NearbyImage::Display)) {
            nearby -= span;
        }
        *out = nearby;
    }
    Vec2::from_array(result)
}
