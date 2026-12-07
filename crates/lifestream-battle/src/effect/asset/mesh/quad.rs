//! Constructs texture-ready XY receivers with optional tessellation, radial waves and strip waves.
//!
//! Rows are even by default; [`QuadWave::StripRows`] lists the row boundaries.
//!
//! Script sources supply mesh-local dimensions and material policy. Registration
//! retains immutable geometry; each mesh birth binds its selected image.

use super::{MeshAssets, MeshGroup};
use crate::effect::asset::blend::EffectBlend;
use crate::effect::{
    geometry::{
        wave::{RadialWave, StripWave},
        ShapeDeformation, ShapeGeometry,
    },
    recipe::MeshAssetId,
};
use lifestream_render::model::{geometry::Geometry, ModelDepth};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use std::sync::Arc;

/// Declares a centered XY-plane quad with normalized image UVs.
#[derive(Debug)]
pub struct QuadSource {
    /// Script-local identity unique among mesh sources.
    pub asset: MeshAssetId,
    /// Script-owned positive width and height in Bevy world units or logical pixels, selected by placement.
    pub size: Vec2,
    /// Script-owned normalized image rectangle, with positive extent inside `0..=1`.
    pub uv: Rect,
    /// Script-owned positive XY cell counts whose product is at most1024.
    pub cells: UVec2,
    /// Script-owned shape transform; absence preserves flat geometry.
    pub wave: Option<QuadWave>,
    /// Script-owned blend of the original element.
    pub blend: EffectBlend,
    /// Script-owned depth testing and writing policy.
    pub depth: ModelDepth,
}

impl QuadSource {
    /// Declares a quad covering the 320 by 240 logical viewport, drawn without depth testing.
    ///
    /// Screen placements center it at [`crate::effect::recipe::ScreenOrigin::CENTER`].
    pub const fn viewport(asset: MeshAssetId, blend: EffectBlend) -> Self {
        Self {
            asset,
            size: Vec2::new(320.0, 240.0),
            uv: Rect {
                min: Vec2::ZERO,
                max: Vec2::ONE,
            },
            cells: UVec2::ONE,
            wave: None,
            blend,
            depth: ModelDepth::Overlay,
        }
    }
}

/// Selects the shape transform of a quad source.
#[derive(Debug)]
pub enum QuadWave {
    /// Expands the grid around a center by a radial sine wave.
    Radial(
        /// Script-owned coefficients in mesh-local XY units.
        RadialWave,
    ),
    /// Shifts each row boundary of the grid along X; row boundary zero is the top edge.
    Strip(
        /// Script-owned coefficients in mesh-local X units.
        StripWave,
    ),
    /// Shifts each row boundary along X and places the row boundaries at listed fractions.
    ///
    /// The fractions set each boundary's position along the height and its V
    /// coordinate inside the UV rectangle, so rows can have unequal heights.
    StripRows {
        /// Script-owned coefficients in mesh-local X units.
        wave: StripWave,
        /// Script-owned ascending fractions in `0..=1` from the top edge, one per row boundary
        /// (`cells.y + 1` entries); the first is 0 and the last is 1.
        rows: &'static [f32],
    },
}

/// Constructs an unlit quad whose front normal points along local positive Z.
pub(crate) fn load(source: &QuadSource) -> Result<MeshAssets> {
    ensure!(
        source.size.is_finite() && source.size.min_element() > 0.0,
        "effect quad dimensions are invalid"
    );
    ensure!(
        source.uv.min.is_finite()
            && source.uv.max.is_finite()
            && source.uv.min.cmpge(Vec2::ZERO).all()
            && source.uv.max.cmple(Vec2::ONE).all()
            && source.uv.max.cmpgt(source.uv.min).all(),
        "effect quad UV rectangle is invalid"
    );
    ensure!(
        source.cells.x > 0
            && source.cells.y > 0
            && source.cells.x <= 1024
            && source.cells.y <= 1024
            && source.cells.x * source.cells.y <= 1024,
        "effect quad cell count is invalid"
    );
    match &source.wave {
        Some(QuadWave::Radial(wave)) => ensure!(
            wave.center.is_finite()
                && wave.frequency.is_finite()
                && wave.amplitude.is_finite()
                && wave.phase.is_finite(),
            "effect quad radial-wave coefficients are non-finite"
        ),
        Some(QuadWave::Strip(wave) | QuadWave::StripRows { wave, .. }) => ensure!(
            wave.amplitude.is_finite()
                && wave.step.is_finite()
                && wave.quantum.is_finite()
                && wave.bias.is_finite()
                && wave.quantum >= 0.0,
            "effect quad strip-wave coefficients are invalid"
        ),
        None => {}
    }
    let rows = match &source.wave {
        Some(QuadWave::StripRows { rows, .. }) => {
            ensure!(
                rows.len() == source.cells.y as usize + 1
                    && rows.first() == Some(&0.0)
                    && rows.last() == Some(&1.0)
                    && rows.windows(2).all(|pair| pair[0] < pair[1]),
                "effect quad row fractions are invalid"
            );
            Some(*rows)
        }
        _ => None,
    };
    let mut positions = Vec::new();
    let mut source_uv = Vec::new();
    for row in 0..=source.cells.y {
        for column in 0..=source.cells.x {
            let even = row as f32 / source.cells.y as f32;
            let fraction = Vec2::new(
                column as f32 / source.cells.x as f32,
                rows.and_then(|rows| rows.get(row as usize).cloned())
                    .unwrap_or(even),
            );
            // Image V increases downward; receiver local Y increases upward.
            let point = (fraction - Vec2::splat(0.5)) * source.size;
            positions.push(Vec3::new(point.x, -point.y, 0.0));
            source_uv.push((source.uv.min + fraction * source.uv.size()).to_array());
        }
    }
    let stride = (source.cells.x + 1) as usize;
    let mut mapping = Vec::new();
    for row in 0..source.cells.y as usize {
        for column in 0..source.cells.x as usize {
            let a = row * stride + column;
            let b = a + 1;
            let c = a + stride;
            let d = c + 1;
            // Each adjacent pair forms a cell with a positive-Z front normal.
            mapping.extend([a, c, b, b, c, d]);
        }
    }
    let mut geometry = Geometry {
        positions: Vec::new(),
        normals: vec![Vec3::Z; mapping.len()],
        colors: vec![[255; 4]; mapping.len()],
        uvs: Some(Vec::new()),
    };
    for index in &mapping {
        geometry.positions.push(
            *positions
                .get(*index)
                .context("effect quad grid vertex is absent")?,
        );
        if let Some(uvs) = &mut geometry.uvs {
            uvs.push(
                *source_uv
                    .get(*index)
                    .context("effect quad grid UV is absent")?,
            );
        }
    }
    let material = source.blend.material(None, &source.depth);
    Ok(MeshAssets {
        parts: vec![MeshGroup {
            mesh: geometry.mesh()?,
            material,
            texture: None,
            shape: source.wave.as_ref().map(|wave| {
                Arc::new(ShapeGeometry {
                    positions: positions.into(),
                    mapping: mapping.into(),
                    shade: None,
                    deformation: match wave {
                        QuadWave::Radial(wave) => ShapeDeformation::RadialWave(wave.clone()),
                        QuadWave::Strip(wave) | QuadWave::StripRows { wave, .. } => {
                            ShapeDeformation::StripWave {
                                wave: *wave,
                                stride,
                            }
                        }
                    },
                })
            }),
        }],
        textures: Vec::new(),
    })
}
