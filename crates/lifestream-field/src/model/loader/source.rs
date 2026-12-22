//! Loads required skeleton and mesh sources before scene mutation.
//!
//! Missing or invalid regular textures use the default texture. Closed-eye
//! textures are optional. Missing HRC, RSD, or P data rejects the model.

use crate::{model::eyes, VFS};
use anyhow::{Context, Result};
use lifestream_formats::{fld::ModelData, HRC, P, RSD, TEX};
use log::error;

/// Owns decoded sources before mesh conversion.
pub(super) struct ModelSources {
    /// Validated skeleton in source joint order.
    pub(super) hrc: HRC,
    /// Render objects in skeleton and RSD order.
    pub(super) objects: Vec<RenderObjectSource>,
    /// Optional closed-eye textures for the two eye slots.
    pub(super) closed_eyes: [Option<TEX>; 2],
}

/// Owns a required polygon source and its optional textures.
pub(super) struct RenderObjectSource {
    /// Source HRC joint index that owns this object.
    pub(super) joint_index: usize,
    /// Required polygon, vertex, and material records.
    pub(super) polygon: P,
    /// Texture slots in RSD order, including default fallbacks.
    pub(super) textures: Vec<TEX>,
}

/// Loads required source files and resolves optional texture fallbacks.
///
/// `skeleton` is the skeleton file that draws the model, with or without its
/// extension.
pub(super) fn load_sources(vfs: &VFS, model: &ModelData, skeleton: &str) -> Result<ModelSources> {
    let stem = skeleton.split('.').next().unwrap_or(skeleton);
    let hrc = vfs
        .get_parsed::<HRC>(&format!("ff7/data/field/{stem}.hrc"))
        .with_context(|| format!("required skeleton {skeleton} for model {}", model.name))?;
    let identity = eyes::FieldModelBlinkIdentity::from_hrc(skeleton);
    let names = identity.closed_eye_texture_names();
    let closed_eyes =
        [names.first, names.second].map(|name| name.and_then(|name| load_texture(vfs, name)));
    let mut objects = Vec::new();
    for (joint_index, joint) in hrc.joints.iter().enumerate() {
        for name in &joint.rsds {
            let rsd = vfs
                .get_parsed::<RSD>(&format!("ff7/data/field/{name}.rsd"))
                .with_context(|| format!("required RSD {name} for model {}", model.name))?;
            let polygon_name = rsd.ply.split('.').next().unwrap_or(&rsd.ply);
            let polygon = vfs
                .get_parsed::<P>(&format!("ff7/data/field/{polygon_name}.p"))
                .with_context(|| {
                    format!("required polygon {polygon_name} for model {}", model.name)
                })?;
            let textures = rsd
                .texture_names
                .iter()
                .map(|name| {
                    name.as_deref()
                        .and_then(|name| {
                            let stem = name.split('.').next().unwrap_or(name);
                            let texture = load_texture(vfs, stem);
                            if texture.is_none() {
                                error!(
                                    "Field model {} texture {stem} of RSD {name} is missing or invalid",
                                    model.name
                                );
                            }
                            texture
                        })
                        .unwrap_or_default()
                })
                .collect();
            objects.push(RenderObjectSource {
                joint_index,
                polygon,
                textures,
            });
        }
    }
    Ok(ModelSources {
        hrc,
        objects,
        closed_eyes,
    })
}

/// Loads an optional texture whose dimensions and pixels permit image construction.
fn load_texture(vfs: &VFS, name: &str) -> Option<TEX> {
    let texture = vfs
        .get_parsed::<TEX>(&format!("ff7/data/field/{name}.tex"))
        .ok()?;
    let bytes = texture.width.checked_mul(texture.height)?.checked_mul(4)?;
    if bytes == 0
        || bytes != texture.rgba_data().len()
        || u32::try_from(texture.width).is_err()
        || u32::try_from(texture.height).is_err()
    {
        return None;
    }
    Some(texture)
}
