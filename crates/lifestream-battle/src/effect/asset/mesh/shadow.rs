//! Loads the stage's ground shadow geometry for effects that draw it at their own placement.
//!
//! Effects borrow the stage's shadow mesh to darken the floor below a moving
//! object. The geometry and its black vertex colors come from
//! [`crate::shadow::prepare`]: alpha `0x60` at every vertex except the center
//! vertex, which has alpha `0xff`. The material blends by vertex alpha and
//! ignores scene lighting; birth placement and samples supply the transform.

use super::{MeshAssets, MeshGroup};
use crate::shadow;
use lifestream_app::vfs::VFS;
use lifestream_render::model::{ModelLightingMode, ModelMaterial};

use anyhow::Result;
use bevy::prelude::*;

/// Loads the shadow mesh in Bevy mesh-local battle units with its alpha-blended material.
pub(crate) fn load(vfs: &VFS) -> Result<MeshAssets> {
    let mut material = ModelMaterial::new(AlphaMode::Blend, 1.0, 0.0, None);
    material.set_lighting_mode(ModelLightingMode::Unlit);
    Ok(MeshAssets {
        parts: vec![MeshGroup {
            mesh: shadow::prepare(vfs)?,
            material,
            texture: None,
            shape: None,
        }],
        textures: Vec::new(),
    })
}
