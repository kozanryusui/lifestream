//! Describes terrain geometry in world axes and units.
//!
//! Source geometry remains unbent. Display buffers and movement decisions belong
//! to consumers; query results describe only the geometry at sampling time.

use bevy::prelude::*;
use lifestream_formats::world::terrain::attributes::TerrainAttributes;

/// Contains source vertices and textured faces relative to a mesh origin.
#[derive(Clone)]
pub(crate) struct TerrainMesh {
    /// Mesh-local positions in world units, converted from signed 16-bit source values.
    pub positions: Vec<Vec3>,
    /// Dimensionless shading normals in world axes corresponding to positions.
    pub normals: Vec<Vec3>,
    /// Faces in source order, with validated indices into positions and normals.
    pub faces: Vec<TerrainFace>,
}

/// Associates geometry with texture coordinates and gameplay attributes.
#[derive(Clone)]
pub(crate) struct TerrainFace {
    /// Indices into the owning mesh's positions and normals.
    pub vertices: [u8; 3],
    /// Source-page UV coordinates in texels, before origin subtraction.
    pub uv: [Vec2; 3],
    /// Index into the session's texture-slot catalog.
    pub texture: usize,
    /// Source gameplay attributes, independent of rendering.
    pub attributes: TerrainAttributes,
}

/// Describes a selected unbent surface without deciding movement permission.
#[derive(Debug, Clone, PartialEq)]
pub struct TerrainHit {
    /// Plane height in world units.
    pub height: f32,
    /// Upward unit plane normal in world axes, independent of shading normals.
    pub normal: Vec3,
    /// Gameplay attributes supplied by the selected face.
    pub attributes: TerrainAttributes,
    /// Canonical X/Z mesh coordinates within the 36 by 28 world grid.
    pub mesh: IVec2,
    /// Source triangle index within the selected mesh, valid at query time.
    pub triangle: usize,
}
