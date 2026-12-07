//! Converts descriptor-bound static effect meshes into engine assets.
//!
//! Source declarations supply the resource descriptor, member directory,
//! geometry multiplier and material policy. Conversion checks geometry and
//! texture references before registration. Runtime bindings retain registered
//! meshes and texture handles through the definition's lifetime.

pub(crate) mod annulus;
pub(crate) mod bipyramid;
pub(crate) mod frames;
pub(crate) mod lmd;
pub(crate) mod patch;
pub(crate) mod quad;
pub(crate) mod radial;
pub(crate) mod shadow;
pub(crate) mod shape;
pub(crate) mod tube;

use shape::MeshMorph;

use crate::{
    catalog::BATTLE_SCALE,
    effect::{
        asset::blend::{EffectBlend, MeshBlend},
        geometry::ShapeGeometry,
        mesh::MeshPart,
    },
};
use lifestream_app::vfs::VFS;
use lifestream_render::model::{
    geometry::Geometry, texture::image_from_tex_palette, ModelDepth, ModelMaterial,
};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::{mesh::VertexAttributeValues, prelude::*};
use lifestream_formats::{MaterialBlendMode, MaterialShading, P, RSD, TEX};
use std::sync::Arc;

/// Retains decoded geometry and texture inputs until runtime registration.
pub(crate) struct MeshAssets {
    /// Loader-owned groups in descriptor material order, bounded to `1..=64`.
    parts: Vec<MeshGroup>,
    /// Loader-owned images in descriptor texture order; unused holes remain absent.
    textures: Vec<Option<Image>>,
}

/// Retains a polygon group until asset registration.
struct MeshGroup {
    /// Loader-owned geometry in Bevy mesh-local battle units.
    mesh: Mesh,
    /// Loader-owned material policy, with texture supplied at registration.
    material: ModelMaterial,
    /// Descriptor-owned zero-based texture reference; absent for untextured groups.
    texture: Option<usize>,
    /// Asset-owned source geometry and render vertex map for shape animation.
    shape: Option<Arc<ShapeGeometry>>,
}

/// Selects the material and texture palette for descriptor mesh loading.
pub(crate) struct MeshMaterialPolicy {
    /// Caller-owned blend of every group; loose geometry has no source materials and draws [`MeshBlend::Source`] as [`EffectBlend::Opaque`].
    pub blend: MeshBlend,
    /// Caller-owned depth testing and writing policy retained by each material.
    pub depth: ModelDepth,
    /// Caller-owned zero-based texture palette row; unavailable rows select row zero.
    pub palette: usize,
    /// Caller-owned back-face culling of every group.
    pub cull: bool,
}

/// Loads descriptor geometry and textures with caller-selected blend and depth policies.
///
/// Member names resolve under `directory`. The positive geometry multiplier
/// converts source coordinates before native axes `(x,y,z)` become Bevy axes
/// `(x,-y,-z)` and [`BATTLE_SCALE`] converts battle units to world units.
/// Texture names resolve under `texture_directory`, allowing descriptors to use
/// images outside their geometry directory; names absent there resolve under `directory`.
/// `morph` supplies a weight-one target transform or positions through the source shape-index
/// table. Split positions sharing an index must coincide; presentation mutates
/// private geometry while the source remains immutable.
pub(crate) fn load(
    vfs: &VFS,
    descriptor: &str,
    directory: &str,
    texture_directory: &str,
    scale: f32,
    morph: Option<&MeshMorph>,
    policy: MeshMaterialPolicy,
) -> Result<MeshAssets> {
    ensure!(
        scale.is_finite() && scale > 0.0,
        "effect mesh geometry scale is invalid"
    );
    let descriptor: RSD = vfs.get_parsed(descriptor)?;
    let path = format!(
        "{directory}/{}.p",
        descriptor
            .ply
            .rsplit_once('.')
            .map_or(descriptor.ply.as_str(), |(stem, _)| stem)
            .to_ascii_lowercase()
    );
    let source: P = vfs.get_parsed(&path)?;
    ensure!(
        !source.meshes.is_empty() && source.meshes.len() <= 64,
        "effect mesh requires 1..=64 groups"
    );
    let mut textures = Vec::new();
    for name in &descriptor.texture_names {
        let image = if let Some(name) = name {
            let stem = name
                .rsplit_once('.')
                .map_or(name.as_str(), |(stem, _)| stem)
                .to_ascii_lowercase();
            // Some descriptors spread their textures over both directories.
            let path = format!("{texture_directory}/{stem}.tex");
            let path = if vfs.file_exists(&path) {
                path
            } else {
                format!("{directory}/{stem}.tex")
            };
            let texture: TEX = vfs.get_parsed(&path)?;
            let palette = if texture.palette(policy.palette).is_some() {
                policy.palette
            } else {
                0
            };
            Some(image_from_tex_palette(&texture, palette)?)
        } else {
            None
        };
        textures.push(image);
    }
    let mut parts = Vec::new();
    for (index, group) in source.meshes.iter().enumerate() {
        let material = source
            .materials
            .get(index)
            .context("effect mesh material is absent")?;
        ensure!(
            !matches!(material.shading, MaterialShading::Other(_)),
            "effect mesh shading mode is unsupported"
        );
        let mut geometry = Geometry::prepare(&source, index, scale * BATTLE_SCALE)
            .with_context(|| format!("effect geometry {path}, group {index}"))?;
        ensure!(
            geometry
                .positions
                .iter()
                .all(|position| position.is_finite())
                && geometry.normals.iter().all(|normal| normal.is_finite())
                && geometry.uvs.as_ref().is_none_or(|uvs| uvs
                    .iter()
                    .all(|uv| uv.iter().all(|value| value.is_finite()))),
            "effect mesh geometry is non-finite"
        );
        if material.shading == MaterialShading::Flat {
            for colors in geometry.colors.chunks_exact_mut(3) {
                if let Some(color) = colors.first().cloned() {
                    colors.fill(color);
                }
            }
        }
        let texture = if let Some(index) = group.texture {
            let index = usize::try_from(index)?;
            ensure!(
                textures.get(index).is_some_and(Option::is_some),
                "effect mesh texture {index} is absent"
            );
            Some(index)
        } else {
            None
        };
        let blend = match &policy.blend {
            MeshBlend::Fixed(blend) => *blend,
            MeshBlend::Source => match &material.blend_mode {
                MaterialBlendMode::AlphaHalf => EffectBlend::Half,
                MaterialBlendMode::AddHalf
                | MaterialBlendMode::InverseSourceAdd
                | MaterialBlendMode::AddQuarter => EffectBlend::Additive,
                MaterialBlendMode::Disabled => EffectBlend::Opaque,
            },
        };
        let mut visible = blend.material(None, &policy.depth);
        visible.cull = policy.cull;
        parts.push(MeshGroup {
            mesh: geometry.mesh()?,
            material: visible,
            texture,
            shape: morph
                .map(|morph| shape::load(&source, index, scale * BATTLE_SCALE, morph).map(Arc::new))
                .transpose()?,
        });
    }
    Ok(MeshAssets { parts, textures })
}

impl MeshAssets {
    /// Replaces each normalized texture V of every group with `pivot - v`.
    ///
    /// The pivot is finite; groups without UVs stay unchanged.
    pub(crate) fn mirror_v(&mut self, pivot: f32) -> Result<()> {
        ensure!(pivot.is_finite(), "effect mesh mirror pivot is non-finite");
        for part in &mut self.parts {
            if let Some(VertexAttributeValues::Float32x2(uvs)) =
                part.mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0)
            {
                for uv in uvs.iter_mut() {
                    uv[1] = pivot - uv[1];
                }
            }
        }
        Ok(())
    }

    /// Registers decoded assets and retains handles for the catalog's lifetime.
    pub(crate) fn register(
        self,
        meshes: &mut Assets<Mesh>,
        images: &mut Assets<Image>,
    ) -> Arc<[MeshPart]> {
        let textures: Vec<_> = self
            .textures
            .into_iter()
            .map(|image| image.map(|image| images.add(image)))
            .collect();
        Arc::from(
            self.parts
                .into_iter()
                .map(|mut part| {
                    part.material.set_texture(
                        part.texture
                            .and_then(|index| textures.get(index).cloned().flatten()),
                    );
                    MeshPart {
                        mesh: meshes.add(part.mesh),
                        material: part.material,
                        shape: part.shape,
                    }
                })
                .collect::<Vec<_>>(),
        )
    }
}
