//! Generates open tubes around the mesh-local Y axis and their pinched shape pose.
//!
//! Effect assets declare the bottom and top radii, the height, the ring and band
//! counts and the image rectangle. Loading constructs double-sided bands with
//! normalized image UVs. The shape pose pulls each ring toward the axis by a
//! smooth weight that is zero at both ends and one at mid-height. Mesh births
//! own transform, color and shape animation through the ordinary geometry
//! pipeline.

use super::{MeshAssets, MeshGroup};
use crate::effect::asset::blend::EffectBlend;
use crate::effect::{
    geometry::{ShapeDeformation, ShapeGeometry},
    recipe::MeshAssetId,
};
use lifestream_render::model::{geometry::Geometry, ModelDepth};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use std::{
    f32::consts::{FRAC_PI_2, PI, TAU},
    sync::Arc,
};

/// Declares an open tube that rises from the mesh-local origin along positive Y.
#[derive(Debug)]
pub struct TubeSource {
    /// Script-local mesh identity unique among geometry declarations.
    pub asset: MeshAssetId,
    /// Script-owned nonnegative bottom and top radii in Bevy mesh-local world units.
    pub radii: Vec2,
    /// Script-owned positive height in Bevy mesh-local world units, positive upward.
    pub height: f32,
    /// Script-owned sector and band counts; sectors are in `3..=64` and bands in `1..=64`.
    pub cells: UVec2,
    /// Script-owned normalized image rectangle; U runs around the tube and the top edge maps to the top ring.
    pub uv: Rect,
    /// Script-owned positive count of mirrored image repetitions around the tube.
    ///
    /// Each repetition runs U forward, the next one backward, so even counts close without a seam.
    pub repeats: u8,
    /// Script-owned blend of the original element.
    pub blend: EffectBlend,
    /// Script-owned depth testing and writing policy.
    pub depth: ModelDepth,
}

/// Constructs the tube bands and the pinched shape displacement.
pub(crate) fn load(source: &TubeSource) -> Result<MeshAssets> {
    ensure!(
        source.radii.is_finite()
            && source.radii.min_element() >= 0.0
            && source.height.is_finite()
            && source.height > 0.0,
        "effect tube dimensions are invalid"
    );
    ensure!(
        (3..=64).contains(&source.cells.x) && (1..=64).contains(&source.cells.y),
        "effect tube cell count is invalid"
    );
    ensure!(
        source.uv.min.is_finite() && source.uv.max.is_finite() && source.repeats > 0,
        "effect tube image mapping is invalid"
    );
    let mut positions = Vec::new();
    let mut displacement = Vec::new();
    let mut source_uv = Vec::new();
    for band in 0..=source.cells.y {
        let height = band as f32 / source.cells.y as f32;
        let radius = source.radii.x + (source.radii.y - source.radii.x) * height;
        // The pinch weight sin(sin(pi * t) * pi / 2) is zero at both ends and one at mid-height.
        let pinch = ((PI * height).sin() * FRAC_PI_2).sin();
        for sector in 0..=source.cells.x {
            let around = sector as f32 / source.cells.x as f32;
            let angle = TAU * around;
            let radial = Vec3::new(angle.sin(), 0.0, angle.cos());
            positions.push(radial * radius + Vec3::Y * source.height * height);
            displacement.push(-radial * radius * pinch);
            // Mirrored repetition keeps U continuous where the repetitions meet.
            let phase = (around * f32::from(source.repeats)) % 2.0;
            let u = if phase <= 1.0 { phase } else { 2.0 - phase };
            source_uv.push([
                source.uv.min.x + source.uv.width() * u,
                source.uv.max.y - source.uv.height() * height,
            ]);
        }
    }
    let stride = (source.cells.x + 1) as usize;
    let mut mapping = Vec::new();
    for band in 0..source.cells.y as usize {
        for sector in 0..source.cells.x as usize {
            let a = band * stride + sector;
            let b = a + 1;
            let c = a + stride;
            let d = c + 1;
            // Counterclockwise winding seen from outside gives outward normals.
            mapping.extend([a, b, c, b, d, c]);
        }
    }
    let mut geometry = Geometry {
        positions: Vec::new(),
        normals: Vec::new(),
        colors: vec![[255; 4]; mapping.len()],
        uvs: Some(Vec::new()),
    };
    for index in &mapping {
        let position = *positions
            .get(*index)
            .context("effect tube vertex is absent")?;
        geometry.positions.push(position);
        geometry
            .normals
            .push(Vec3::new(position.x, 0.0, position.z).normalize_or(Vec3::Z));
        let uv = *source_uv.get(*index).context("effect tube UV is absent")?;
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
