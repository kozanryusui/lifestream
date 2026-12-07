//! Converts actor polygon groups to Bevy geometry and material inputs.
//!
//! Body and weapon loaders supply the member, source joint and texture slots.
//! Conversion owns native-to-Bevy scale and rejects unsupported material inputs
//! before scene acceptance.

use super::model::ActorPart;
use crate::catalog::BATTLE_SCALE;
use crate::quirks;
use lifestream_app::vfs::VFS;
use lifestream_render::model::{
    geometry::Geometry,
    texture::{blend, MATERIAL_ALPHA_OPAQUE, MODEL_TEXTURE_DEPTH_BIAS},
    ModelDepth, ModelLightingMode, ModelMaterial,
};

use anyhow::{ensure, Context, Result};
use bevy::prelude::AlphaMode;
use lifestream_formats::{MaterialBlendMode, MaterialShading, P};

/// Loads polygon groups and checks their texture references for an actor package.
///
/// `sentinels` holds an entry per package texture. The first textured group that
/// references a texture stores the alpha of its `0xfe` texels there.
///
/// The texels keep alpha `0xfe`, as the upload that keeps palette indices
/// does. The material's replacement alpha (`0x80` in battle models) applies
/// only when the upload expands the palette, which happens on renderers without
/// paletted textures; textures whose visible texels all carry `0xfe`, such as
/// the arms of model `js` (Senior Grunt), then draw half transparent.
pub(super) fn prepare(
    vfs: &VFS,
    path: &str,
    joint: Option<usize>,
    sentinels: &mut [Option<u8>],
) -> Result<Vec<ActorPart>> {
    let source: P = vfs.get_parsed(path)?;
    let mut parts = Vec::new();
    for (group_index, group) in source.meshes.iter().enumerate() {
        let material = source
            .materials
            .get(group_index)
            .context("missing actor material")?;
        ensure!(
            !matches!(material.shading, MaterialShading::Other(_)),
            "unsupported actor shading mode"
        );
        let mut geometry = Geometry::prepare(&source, group_index, BATTLE_SCALE)
            .with_context(|| format!("actor geometry {path}, group {group_index}"))?;
        if material.shading == MaterialShading::Flat {
            for colors in geometry.colors.chunks_exact_mut(3) {
                if let Some(color) = colors.first().cloned() {
                    colors.fill(color);
                }
            }
        }
        // The group's texture number selects the package texture; eye groups use a second one.
        let texture = if let Some(index) = group.texture {
            let index = usize::try_from(index)?;
            let sentinel = sentinels
                .get_mut(index)
                .with_context(|| format!("missing actor texture {index}"))?;
            if sentinel.is_none() {
                *sentinel = Some(if quirks::soul_fire::draws_additive(path) {
                    0xff
                } else {
                    0xfe
                });
            }
            Some(index)
        } else {
            None
        };
        let (alpha_mode, alpha, depth_bias) =
            blend(&material.blend_mode).context("unsupported actor blend mode")?;
        // Textured blend-0 groups blend with texel alpha; the vertex alpha is 0xff.
        let alpha = if texture.is_some() && material.blend_mode == MaterialBlendMode::AlphaHalf {
            MATERIAL_ALPHA_OPAQUE
        } else {
            alpha
        };
        // Blended eye and mouth groups lie on the head surface; the bias keeps them in front.
        let depth_bias = if texture.is_some() {
            depth_bias.max(MODEL_TEXTURE_DEPTH_BIAS)
        } else {
            depth_bias
        };
        let additive = texture.is_some() && quirks::soul_fire::draws_additive(path);
        let (alpha_mode, alpha) = if additive {
            (AlphaMode::Add, MATERIAL_ALPHA_OPAQUE)
        } else {
            (alpha_mode, alpha)
        };
        let mut visible = ModelMaterial::new(alpha_mode, alpha, depth_bias, None);
        visible.set_lighting_mode(ModelLightingMode::Unlit);
        // Additive faces add up regardless of order, so they skip depth writes.
        visible.depth = if additive {
            ModelDepth::Automatic
        } else {
            ModelDepth::TestAndWrite
        };
        // Actor materials keep the battle renderer's back-face culling.
        visible.cull = !additive;
        parts.push(ActorPart {
            joint,
            mesh: geometry.mesh()?,
            material: visible,
            texture,
        });
    }
    Ok(parts)
}
