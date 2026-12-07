//! Converts the polygon groups of an RSD resource into rigid mesh parts.
//!
//! World and minigame models attach these parts to skeleton joints or to
//! scene nodes. Part geometry uses Bevy mesh-local axes, native `(x, -y, -z)`,
//! at the caller's unit scale.

use super::{geometry::Geometry, texture::blend, ModelLightingMode, ModelMaterial};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::{P, RSD};

/// Holds the geometry of a polygon group before its handles enter Bevy assets.
pub struct RigidPart {
    /// Joint or node index that the caller passed for this resource.
    pub joint: usize,
    /// Triangle mesh in Bevy mesh-local axes at the caller's unit scale.
    pub mesh: Mesh,
    /// Unlit material with the source blending; the texture is unset.
    pub material: ModelMaterial,
    /// Lowercase `.tex` file name of the group texture; `None` for untextured groups.
    pub texture: Option<String>,
}

/// Normalizes a resource reference such as `KIAA.TIM` to a lowercase file name
/// with the given extension, such as `kiaa.tex`.
pub fn resource_filename(reference: &str, extension: &str) -> String {
    let stem = reference
        .rsplit_once('.')
        .map_or(reference, |(stem, _)| stem);
    format!("{}.{extension}", stem.to_ascii_lowercase())
}

/// Expands every non-empty polygon group of a resource into a rigid part.
///
/// Fails on invalid group, vertex, UV or texture references and on
/// unsupported inverse-source blending.
pub fn rigid_parts(
    polygon: &P,
    descriptor: &RSD,
    joint: usize,
    scale: f32,
) -> Result<Vec<RigidPart>> {
    let mut parts = Vec::new();
    for (group_index, group) in polygon.meshes.iter().enumerate() {
        let material = polygon
            .materials
            .get(group_index)
            .context("missing group material")?;
        let texture = if let Some(index) = group.texture {
            let reference = descriptor
                .texture_names
                .get(index as usize)
                .and_then(Option::as_ref)
                .context("missing group texture")?;
            Some(resource_filename(reference, "tex"))
        } else {
            None
        };
        let geometry = Geometry::prepare(polygon, group_index, scale)?;
        if geometry.positions.is_empty() {
            continue;
        }
        let mesh = geometry.mesh()?;
        // Untextured groups blend only when their material sets the blend.
        let blended = texture.is_some() || material.updates.blend;
        let (mode, alpha, depth_bias) = if blended {
            blend(&material.blend_mode).context("unsupported inverse-source model blending")?
        } else {
            (AlphaMode::Opaque, 1.0, 0.0)
        };
        let mut material = ModelMaterial::new(mode, alpha, depth_bias, None);
        material.set_lighting_mode(ModelLightingMode::Unlit);
        parts.push(RigidPart {
            joint,
            mesh,
            material,
            texture,
        });
    }
    Ok(parts)
}
