//! Converts [`P`] polygon groups into model-local geometry and Bevy meshes.
//!
//! Preparation checks references and preserves source normals and display
//! colors. Each group vertex takes the normal of the first polygon that uses
//! it, as the original lighting sources do. Meshes without normals receive
//! face normals. Scene loaders supply
//! scale and attach skinning or effect attributes.
//! Native model positions and normals become Bevy mesh-local `(x, -y, -z)`.

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use lifestream_formats::P;
use std::num::TryFromIntError;

/// Holds expanded triangles in render order before asset registration.
pub struct Geometry {
    /// Positions in Bevy mesh-local axes, multiplied by the caller's unit scale.
    pub positions: Vec<Vec3>,
    /// Source normals or generated unit face normals in Bevy mesh-local axes.
    pub normals: Vec<Vec3>,
    /// Source display-space RGB bytes with opaque alpha, in vertex order.
    pub colors: Vec<[u8; 4]>,
    /// Normalized texture coordinates in vertex order; absent for untextured groups.
    pub uvs: Option<Vec<[f32; 2]>>,
}

impl Geometry {
    /// Expands a polygon group with checked references and finite scaled positions.
    pub fn prepare(source: &P, group: usize, scale: f32) -> Result<Self> {
        let group = source.meshes.get(group).context("missing polygon group")?;
        let start = group.polygon_start_index as usize;
        let end = start
            .checked_add(group.polygon_count as usize)
            .context("polygon range overflow")?;
        let polygons = source
            .polygons
            .get(start..end)
            .context("invalid polygon range")?;
        let count = polygons
            .len()
            .checked_mul(3)
            .context("vertex count overflow")?;
        ensure!(
            count <= usize::from(u16::MAX) + 1,
            "polygon group exceeds index capacity"
        );
        let mut geometry = Self {
            positions: Vec::with_capacity(count),
            normals: Vec::with_capacity(count),
            colors: Vec::with_capacity(count),
            uvs: group.texture.is_some().then(|| Vec::with_capacity(count)),
        };
        // The original lights shared group vertices: the first polygon that
        // uses a vertex supplies its normal, and the other polygons at that
        // vertex keep it. The normal indices of later polygons can point at
        // the normals of other faces.
        let mut vertex_normals: Vec<Option<u16>> = vec![None; group.vertex_count as usize];
        for polygon in polygons {
            for (&vertex, &normal) in polygon.vertex_indices.iter().zip(&polygon.normal_indices) {
                if let Some(slot) = vertex_normals.get_mut(usize::from(vertex)) {
                    slot.get_or_insert(normal);
                }
            }
        }
        for polygon in polygons {
            let triangle_start = geometry.positions.len();
            // Source faces are clockwise; Bevy triangle faces are counterclockwise.
            for &vertex in polygon.vertex_indices.iter().rev() {
                let local = usize::from(vertex);
                let normal = vertex_normals
                    .get(local)
                    .copied()
                    .flatten()
                    .context("vertex outside polygon group")?;
                ensure!(
                    local < group.vertex_count as usize,
                    "vertex outside polygon group"
                );
                let index = (group.vertex_start_index as usize)
                    .checked_add(local)
                    .context("vertex index overflow")?;
                let p = source
                    .vertices
                    .get(index)
                    .context("missing polygon vertex")?;
                let position = Vec3::new(p.x, -p.y, -p.z) * scale;
                ensure!(position.is_finite(), "non-finite model position");
                geometry.positions.push(position);
                let color = source
                    .vertex_colors
                    .get(index)
                    .context("missing vertex color")?;
                geometry.colors.push([color.r, color.g, color.b, 255]);
                if !source.normals.is_empty() {
                    let normal = source
                        .normals
                        .get(usize::from(normal))
                        .context("missing vertex normal")?;
                    let normal = Vec3::new(normal.x, -normal.y, -normal.z);
                    ensure!(normal.is_finite(), "non-finite model normal");
                    geometry.normals.push(normal);
                }
                if let Some(uvs) = &mut geometry.uvs {
                    let index = (group.uv_coordinate_start_index as usize)
                        .checked_add(local)
                        .context("UV index overflow")?;
                    let uv = source
                        .uv_coordinates
                        .get(index)
                        .context("missing vertex UV")?;
                    ensure!(uv.x.is_finite() && uv.y.is_finite(), "non-finite model UV");
                    uvs.push([uv.x, uv.y]);
                }
            }
            if source.normals.is_empty() {
                let triangle = geometry
                    .positions
                    .get(triangle_start..)
                    .context("missing expanded triangle")?;
                let [a, b, c] = triangle else {
                    bail!("expanded polygon does not have three vertices");
                };
                // Stage meshes omit normals. Degenerate faces use zero so lighting
                // does not introduce a direction that the geometry cannot define.
                let normal = (*b - *a).cross(*c - *a).normalize_or_zero();
                ensure!(normal.is_finite(), "non-finite generated model normal");
                geometry.normals.extend([normal, normal, normal]);
            }
        }
        Ok(geometry)
    }

    /// Builds an indexed triangle mesh while retaining source data for scene effects.
    pub fn mesh(&self) -> Result<Mesh> {
        let indices = (0..self.positions.len())
            .map(u16::try_from)
            .collect::<Result<Vec<_>, TryFromIntError>>()?;
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::all());
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            self.positions
                .iter()
                .map(|p| p.to_array())
                .collect::<Vec<_>>(),
        );
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_NORMAL,
            self.normals
                .iter()
                .map(|p| p.to_array())
                .collect::<Vec<_>>(),
        );
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_COLOR,
            self.colors
                .iter()
                .map(|color| color.map(|channel| f32::from(channel) / 255.0))
                .collect::<Vec<_>>(),
        );
        if let Some(uvs) = &self.uvs {
            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs.clone());
        }
        mesh.insert_indices(Indices::U16(indices));
        Ok(mesh)
    }
}
