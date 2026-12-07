//! Converts boot-owned terrain resources to scene geometry.
//!
//! Source layouts are resolved during conversion. Rendering and queries use Bevy
//! vectors, checked indices, and texture-slot identities after conversion.

use crate::catalog::textures::TerrainTexture;
use crate::terrain::{TerrainFace, TerrainMesh, WorldTerrain};
use crate::WorldMapKind;

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::world::WorldTerrainMap;
use lifestream_vfs::VFS;

/// Loads and converts a map family's terrain blocks.
pub(crate) fn load(
    vfs: &VFS,
    path: &str,
    textures: &[TerrainTexture],
    kind: WorldMapKind,
) -> Result<WorldTerrain> {
    let terrain: WorldTerrainMap = vfs.get_parsed(path)?;
    convert(&terrain, textures, kind)
}

/// Converts family source blocks without allocating render assets.
fn convert(
    terrain: &WorldTerrainMap,
    textures: &[TerrainTexture],
    kind: WorldMapKind,
) -> Result<WorldTerrain> {
    let mut blocks = Vec::with_capacity(terrain.blocks.len());
    for (block_id, block) in terrain.blocks.iter().enumerate() {
        let mut meshes = Vec::with_capacity(block.meshes.len());
        for (mesh_id, mesh) in block.meshes.iter().enumerate() {
            ensure!(
                mesh.positions.len() == mesh.normals.len(),
                "block {block_id} mesh {mesh_id} normal count"
            );
            let positions: Vec<_> = mesh
                .positions
                .iter()
                .map(|p| Vec3::new(f32::from(p.x), f32::from(p.y), f32::from(p.z)))
                .collect();
            let normals = mesh
                .normals
                .iter()
                .map(|n| Vec3::new(f32::from(n.x), f32::from(n.y), f32::from(n.z)) / 4096.0)
                .collect();
            let mut faces = Vec::with_capacity(mesh.triangles.len());
            for (face_id, face) in mesh.triangles.iter().enumerate() {
                let vertices = face.vertices;
                ensure!(
                    vertices
                        .iter()
                        .all(|index| usize::from(*index) < positions.len()),
                    "block {block_id} mesh {mesh_id} face {face_id} vertex index"
                );
                let texture = usize::from(face.texture);
                textures.get(texture).with_context(|| {
                    format!("block {block_id} mesh {mesh_id} face {face_id} texture {texture}")
                })?;
                faces.push(TerrainFace {
                    vertices,
                    uv: face
                        .uv
                        .each_ref()
                        .map(|uv| Vec2::new(f32::from(uv.u), f32::from(uv.v))),
                    texture,
                    attributes: face.attributes.clone(),
                });
            }
            meshes.push(TerrainMesh {
                positions,
                normals,
                faces,
            });
        }
        blocks.push(meshes);
    }
    WorldTerrain::new(blocks, kind)
}
