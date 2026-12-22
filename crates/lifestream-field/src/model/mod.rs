//! Field model Bevy plugin and runtime module assembly.
//!
//! This module keeps the field-model schedule wiring and public component
//! surface. Model asset conversion lives in [`loader`], while runtime systems
//! for animations, eye textures, lighting, and SHINE effects live in sibling
//! modules. Field-dependent shallow-water behavior is registered through
//! [`crate::quirks::water_splash`].

pub mod animation;
mod cast;
mod color_effect;
mod eyes;
#[cfg(feature = "dev-tools")]
pub mod inspect;
mod lighting;
mod loader;
pub(crate) use cast::FieldCast;
pub(crate) use loader::prepare_field_models;
pub(crate) use loader::FieldModelPayload;
mod material;
mod recast;
mod shine;
mod subobject;
mod transparency;

use super::{FieldDataLoadedSystems, FieldPhase};
use crate::quirks;
use lifestream_render::model::ModelMaterialPlugin;

use bevy::prelude::*;

pub(crate) use lighting::FieldModelLightMesh;
pub(crate) use loader::FieldModelRenderGate;
pub use loader::{
    FieldDisplayOffsetJoint, FieldModel, FieldModelAnimationRootJoint, FieldModelJoint,
    FieldModelJoints, FieldModelMeshEntities, FieldModelRotationJoint, FieldModelUnpresented,
};
pub(crate) use subobject::FieldModelSubObject;

/// Orders render-frame field-model color systems.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum FieldModelRenderSystems {
    /// Advances time-dependent SHINE model effects before lighting uniforms are uploaded.
    Shine,
    /// Updates active shallow-water quads and tint colors after model transforms propagate.
    WaterSplash,
    /// Uploads field-model lighting uniforms and shallow-water color overrides.
    Lighting,
}

/// Registers field-model loading and render-frame runtime systems.
pub struct FieldModelPlugin;

impl Plugin for FieldModelPlugin {
    fn build(&self, app: &mut App) {
        lighting::plugin(app);
        if !app.is_plugin_added::<ModelMaterialPlugin>() {
            app.add_plugins(ModelMaterialPlugin);
        }
        color_effect::plugin(app);
        eyes::plugin(app);
        shine::plugin(app);
        quirks::water_splash::plugin(app);
        subobject::plugin(app);
        recast::plugin(app);
        transparency::plugin(app);
        app.add_systems(OnEnter(FieldPhase::Failed), loader::field_models_discard);
        app.add_systems(
            OnEnter(FieldPhase::Load),
            (
                loader::field_models_load,
                animation::field_models_load_animations,
            )
                .chain()
                .in_set(FieldDataLoadedSystems::ContentLoad),
        );
    }
}
