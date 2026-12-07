//! Constructs closed triangular bipyramids for textured debris clips.
//!
//! Asset declarations own dimensions and material policy. Loading constructs
//! six faces with planar X/Z image coordinates. Mesh clips own motion and fade.

use super::{MeshAssets, MeshGroup};
use crate::effect::asset::blend::EffectBlend;
use crate::effect::recipe::MeshAssetId;
use lifestream_render::model::{geometry::Geometry, ModelDepth};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;

/// Declares centered closed geometry with three equatorial vertices and two Y tips.
#[derive(Debug)]
pub struct BipyramidSource {
    /// Script-local mesh identity unique among geometry declarations.
    pub asset: MeshAssetId,
    /// Script-owned positive XYZ bounding dimensions in Bevy mesh-local world units.
    pub size: Vec3,
    /// Script-owned blend of the original element.
    pub blend: EffectBlend,
    /// Script-owned depth testing and writing policy.
    pub depth: ModelDepth,
}

/// Constructs outward-facing triangles with normalized X/Z image coordinates.
pub(crate) fn load(source: &BipyramidSource) -> Result<MeshAssets> {
    ensure!(
        source.size.is_finite() && source.size.min_element() > 0.0,
        "effect bipyramid dimensions are invalid"
    );
    let half = source.size * 0.5;
    let vertices = [
        Vec3::new(0.0, half.y, 0.0),
        Vec3::new(0.0, -half.y, 0.0),
        Vec3::new(half.x, 0.0, 0.0),
        Vec3::new(-half.x, 0.0, half.z),
        Vec3::new(-half.x, 0.0, -half.z),
    ];
    let mut geometry = Geometry {
        positions: Vec::new(),
        normals: Vec::new(),
        colors: vec![[255; 4]; 18],
        uvs: Some(Vec::new()),
    };
    // These six faces use only the five declared vertices.
    for [a, b, c] in [
        [0, 2, 3],
        [0, 3, 4],
        [0, 4, 2],
        [1, 3, 2],
        [1, 4, 3],
        [1, 2, 4],
    ] {
        let mut points = [vertices[a], vertices[b], vertices[c]];
        let mut normal = (points[1] - points[0])
            .cross(points[2] - points[0])
            .try_normalize()
            .context("effect bipyramid face is degenerate")?;
        if normal.dot(points[0] + points[1] + points[2]) < 0.0 {
            points.swap(1, 2);
            normal = -normal;
        }
        for point in points {
            geometry.positions.push(point);
            geometry.normals.push(normal);
            if let Some(uvs) = &mut geometry.uvs {
                uvs.push([point.x / source.size.x + 0.5, point.z / source.size.z + 0.5]);
            }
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
