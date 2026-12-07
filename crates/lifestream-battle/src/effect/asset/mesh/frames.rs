//! Constructs definition-generated textured quads whose vertex positions and colors change per frame.
//!
//! Some effects compute a surface on every update from fixed rules, such as a
//! ring surface that rises and falls. Their definitions supply a build function
//! that returns the quads and every frame's source positions and colors, and
//! optionally per-vertex texture coordinates for surfaces whose image mapping
//! changes per frame. Loading constructs the render geometry from the first
//! frame and keeps the frames as a shape input. Mesh births select the frame
//! through their shape weight and own the texture binding, placement, scale and
//! opacity.

use super::{MeshAssets, MeshGroup};
use crate::effect::asset::blend::EffectBlend;
use crate::effect::{
    geometry::{ShapeDeformation, ShapeFrame, ShapeGeometry},
    recipe::MeshAssetId,
};
use lifestream_render::model::{geometry::Geometry, ModelDepth};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use std::{fmt, sync::Arc};

/// Declares generated quads with per-frame vertex positions and colors.
pub struct FramesSource {
    /// Script-local mesh identity unique among geometry declarations.
    pub asset: MeshAssetId,
    /// Script-owned function that builds the quads and frames when the assets load.
    pub build: fn() -> Result<FrameMesh>,
    /// Script-owned blend of the original element.
    pub blend: EffectBlend,
    /// Script-owned depth testing and writing policy.
    pub depth: ModelDepth,
}

impl fmt::Debug for FramesSource {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("FramesSource")
            .field("asset", &self.asset)
            .finish_non_exhaustive()
    }
}

/// Holds generated quads and the vertex frames that animate them.
pub struct FrameMesh {
    /// Build-owned textured quads in drawing order.
    pub quads: Vec<FrameQuad>,
    /// Build-owned frames in shape-weight order, with 1..=4096 frames of equal vertex count.
    pub frames: Vec<FrameVertices>,
}

/// Declares a textured quad over four source vertices.
pub struct FrameQuad {
    /// Source vertex indices in strip order: triangles `0, 1, 2` and `1, 3, 2`.
    pub vertices: [usize; 4],
    /// Normalized texture coordinates of the four corners, positive V downward.
    pub uvs: [Vec2; 4],
}

/// Holds the source vertices of a frame.
pub struct FrameVertices {
    /// Mesh-local positions in Bevy world units.
    pub positions: Vec<Vec3>,
    /// Normalized display RGBA per vertex, applied before texture modulation.
    pub colors: Vec<Vec4>,
    /// Normalized texture coordinates per vertex, positive V downward, that replace the quads' corner coordinates.
    ///
    /// Every frame of a mesh supplies them or none does.
    pub uvs: Option<Vec<Vec2>>,
}

/// Builds the render geometry and the frame shape input of a source.
pub(crate) fn load(source: &FramesSource) -> Result<MeshAssets> {
    let built = (source.build)()?;
    ensure!(
        (1..=4096).contains(&built.frames.len()) && !built.quads.is_empty(),
        "effect frame mesh requires quads and 1..=4096 frames"
    );
    let first = built.frames.first().context("effect frame mesh is empty")?;
    let count = first.positions.len();
    let vertex_uvs = first.uvs.is_some();
    for frame in &built.frames {
        ensure!(
            frame.positions.len() == count
                && frame.colors.len() == count
                && frame.uvs.as_ref().map(Vec::len) == vertex_uvs.then_some(count),
            "effect frame mesh frames differ in vertex count or texture coordinates"
        );
        ensure!(
            frame.uvs.iter().flatten().all(|uv| uv.is_finite()),
            "effect frame mesh texture coordinates are invalid"
        );
        ensure!(
            frame.positions.iter().all(|position| position.is_finite())
                && frame
                    .colors
                    .iter()
                    .all(|color| color.is_finite() && color.cmpge(Vec4::ZERO).all()),
            "effect frame mesh values are invalid"
        );
    }
    let mut mapping = Vec::with_capacity(built.quads.len() * 6);
    let mut uvs = Vec::with_capacity(built.quads.len() * 6);
    for quad in &built.quads {
        ensure!(
            quad.vertices.iter().all(|vertex| *vertex < count)
                && quad.uvs.iter().all(|uv| uv.is_finite()),
            "effect frame mesh quad is invalid"
        );
        // Strip corners 0, 1, 2 and 1, 3, 2, reversed into Bevy winding.
        for corner in [2, 1, 0, 2, 3, 1] {
            let vertex = quad
                .vertices
                .get(corner)
                .context("effect frame mesh corner is absent")?;
            let uv = quad
                .uvs
                .get(corner)
                .context("effect frame mesh corner is absent")?;
            mapping.push(*vertex);
            // Per-vertex frame coordinates replace the corner coordinates.
            let uv = match &first.uvs {
                Some(vertices) => vertices
                    .get(*vertex)
                    .context("effect frame mesh vertex coordinate is absent")?,
                None => uv,
            };
            uvs.push(uv.to_array());
        }
    }
    let mut geometry = Geometry {
        positions: Vec::with_capacity(mapping.len()),
        normals: Vec::with_capacity(mapping.len()),
        colors: Vec::with_capacity(mapping.len()),
        uvs: Some(uvs),
    };
    for index in &mapping {
        let position = first
            .positions
            .get(*index)
            .context("effect frame mesh vertex is absent")?;
        let color = first
            .colors
            .get(*index)
            .context("effect frame mesh color is absent")?;
        geometry.positions.push(*position);
        geometry.normals.push(Vec3::Y);
        geometry.colors.push(
            (color.clamp(Vec4::ZERO, Vec4::ONE) * 255.0)
                .to_array()
                .map(|value| value as u8),
        );
    }
    let source_positions: Arc<[Vec3]> = first.positions.clone().into();
    let frames = built
        .frames
        .into_iter()
        .map(|frame| ShapeFrame {
            positions: frame.positions.into(),
            colors: frame.colors.into(),
            uvs: frame.uvs.map(Into::into),
        })
        .collect::<Vec<_>>();
    let material = source.blend.material(None, &source.depth);
    Ok(MeshAssets {
        parts: vec![MeshGroup {
            mesh: geometry.mesh()?,
            material,
            texture: None,
            shape: Some(Arc::new(ShapeGeometry {
                positions: source_positions,
                deformation: ShapeDeformation::Frames(frames.into()),
                mapping: mapping.into(),
                shade: None,
            })),
        }],
        textures: Vec::new(),
    })
}
