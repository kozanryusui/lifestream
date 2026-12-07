//! Constructs untextured XY rings and fans with a vertex color per radius.
//!
//! Script sources supply radii, segment count, edge colors and material policy.
//! Registration retains immutable geometry. Mesh clips own placement, scale and
//! fade; camera placement turns the front face toward the viewer.

use super::{MeshAssets, MeshGroup};
use crate::effect::asset::blend::EffectBlend;
use crate::effect::recipe::MeshAssetId;
use lifestream_render::model::{geometry::Geometry, ModelDepth};

use anyhow::{ensure, Result};
use bevy::prelude::*;
use std::f32::consts::TAU;

/// Declares a ring between two radii around the mesh-local origin in the XY plane.
///
/// A zero inner radius builds a triangle fan around the origin.
#[derive(Debug)]
pub struct AnnulusSource {
    /// Script-local identity unique among mesh sources.
    pub asset: MeshAssetId,
    /// Script-owned inner and outer radii in Bevy mesh-local units, `0 <= inner < outer`.
    pub radii: Vec2,
    /// Script-owned segment count around the ring, in `3..=256`.
    pub segments: u16,
    /// Script-owned normalized RGBA at the inner radius.
    pub inner: Vec4,
    /// Script-owned normalized RGBA at the outer radius.
    pub outer: Vec4,
    /// Script-owned blend of the original element.
    pub blend: EffectBlend,
    /// Script-owned depth testing and writing policy.
    pub depth: ModelDepth,
}

/// Constructs an unlit ring whose front normal points along local positive Z.
pub(crate) fn load(source: &AnnulusSource) -> Result<MeshAssets> {
    ensure!(
        source.radii.is_finite() && source.radii.x >= 0.0 && source.radii.x < source.radii.y,
        "effect annulus radii are invalid"
    );
    ensure!(
        (3..=256).contains(&source.segments),
        "effect annulus segment count is invalid"
    );
    for color in [&source.inner, &source.outer] {
        ensure!(
            color.is_finite() && color.cmpge(Vec4::ZERO).all() && color.cmple(Vec4::ONE).all(),
            "effect annulus color is invalid"
        );
    }
    // Normalized colors convert to display bytes; the checks above keep them in 0..=255.
    let bytes = |color: &Vec4| (*color * 255.0).round().to_array().map(|value| value as u8);
    let (inner, outer) = (bytes(&source.inner), bytes(&source.outer));
    let point = |index: u16, radius: f32| {
        let angle = f32::from(index) * TAU / f32::from(source.segments);
        Vec3::new(angle.cos(), angle.sin(), 0.0) * radius
    };
    let mut geometry = Geometry {
        positions: Vec::new(),
        normals: Vec::new(),
        colors: Vec::new(),
        uvs: None,
    };
    for index in 0..source.segments {
        let next = index + 1;
        let (a, b) = (point(index, source.radii.y), point(next, source.radii.y));
        let (c, d) = (point(index, source.radii.x), point(next, source.radii.x));
        // Counterclockwise order around positive Z keeps the front face toward +Z.
        let mut triangles = vec![([c, a, b], [inner, outer, outer])];
        if source.radii.x > 0.0 {
            triangles.push(([c, b, d], [inner, outer, inner]));
        }
        for (points, colors) in triangles {
            geometry.positions.extend(points);
            geometry.colors.extend(colors);
            geometry.normals.extend([Vec3::Z; 3]);
        }
    }
    let material = source.blend.material(None, &source.depth);
    Ok(MeshAssets {
        parts: vec![MeshGroup {
            mesh: geometry.mesh()?,
            material,
            texture: None,
            shape: None,
        }],
        textures: Vec::new(),
    })
}
