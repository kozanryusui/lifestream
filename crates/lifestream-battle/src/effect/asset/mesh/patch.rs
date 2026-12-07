//! Generates tessellated ground receivers and raised shape poses.
//!
//! Effect assets declare dimensions, cell counts and peak displacement. Loading
//! constructs an X/Z surface with normalized image UVs. Mesh births own shape
//! animation and fragment splitting through the ordinary geometry pipeline.

use super::{MeshAssets, MeshGroup};
use crate::effect::asset::blend::EffectBlend;
use crate::effect::{
    geometry::{ShapeDeformation, ShapeGeometry},
    recipe::MeshAssetId,
};
use lifestream_render::model::{geometry::Geometry, ModelDepth};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use std::sync::Arc;

/// Declares an X/Z receiver centered at the mesh-local origin.
#[derive(Debug)]
pub struct PatchSource {
    /// Script-local mesh identity unique among geometry declarations.
    pub asset: MeshAssetId,
    /// Script-owned positive X/Z dimensions in Bevy mesh-local world units.
    pub size: Vec2,
    /// Script-owned X/Z cell counts; each is positive and their product is at most512.
    pub cells: UVec2,
    /// Script-owned peak positive-Y displacement at shape weight1, in world units.
    pub raise: f32,
    /// Script-owned blend of the original element.
    pub blend: EffectBlend,
    /// Script-owned depth testing and writing policy.
    pub depth: ModelDepth,
}

/// Constructs upward-facing triangles and a raised pose with unchanged edge height.
pub(crate) fn load(source: &PatchSource) -> Result<MeshAssets> {
    ensure!(
        source.size.is_finite() && source.size.min_element() > 0.0 && source.raise.is_finite(),
        "effect patch dimensions or displacement are invalid"
    );
    ensure!(
        source.cells.x > 0
            && source.cells.y > 0
            && source.cells.x <= 512
            && source.cells.y <= 512
            && source.cells.x * source.cells.y <= 512,
        "effect patch cell count is invalid"
    );
    let mut positions = Vec::new();
    let mut displacement = Vec::new();
    let mut source_uv = Vec::new();
    for z in 0..=source.cells.y {
        for x in 0..=source.cells.x {
            let uv = Vec2::new(x as f32, z as f32) / source.cells.as_vec2();
            let local = uv * 2.0 - Vec2::ONE;
            positions.push(Vec3::new(
                local.x * source.size.x * 0.5,
                0.0,
                local.y * source.size.y * 0.5,
            ));
            // Separable parabolas leave the border fixed while the center lifts.
            let height = source.raise * (1.0 - local.x * local.x) * (1.0 - local.y * local.y);
            displacement.push(Vec3::Y * height);
            source_uv.push(uv.to_array());
        }
    }
    let stride = (source.cells.x + 1) as usize;
    let mut mapping = Vec::new();
    for z in 0..source.cells.y as usize {
        for x in 0..source.cells.x as usize {
            let a = z * stride + x;
            let b = a + 1;
            let c = a + stride;
            let d = c + 1;
            // X/Z winding gives positive-Y normals in Bevy axes.
            mapping.extend([a, c, b, b, c, d]);
        }
    }
    let mut geometry = Geometry {
        positions: Vec::new(),
        normals: vec![Vec3::Y; mapping.len()],
        colors: vec![[255; 4]; mapping.len()],
        uvs: Some(Vec::new()),
    };
    for index in &mapping {
        geometry.positions.push(
            *positions
                .get(*index)
                .context("effect patch vertex is absent")?,
        );
        let uv = *source_uv.get(*index).context("effect patch UV is absent")?;
        if let Some(uvs) = &mut geometry.uvs {
            uvs.push(uv);
        }
    }
    let material = source.blend.material(None, &source.depth);
    Ok(MeshAssets {
        parts: vec![MeshGroup {
            mesh: geometry.mesh()?,
            material,
            texture: None,
            shape: Some(Arc::new(ShapeGeometry {
                positions: positions.into(),
                deformation: ShapeDeformation::Linear(displacement.into()),
                mapping: mapping.into(),
                shade: None,
            })),
        }],
        textures: Vec::new(),
    })
}
