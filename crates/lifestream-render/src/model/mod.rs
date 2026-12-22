//! Renders model geometry for field, world and battle scenes.
//!
//! This module converts model geometry, skeletons, and animation, and owns the
//! visible material pipeline and texture sampling. Scene systems supply resource
//! selection, placement, playback clocks, lighting, and effect state.

pub mod animation;
pub mod archive;
pub mod figure;
pub mod geometry;
mod material;
pub mod part;
mod pipeline;
pub mod skeleton;
pub mod texture;
mod uniform;
mod unlit;

pub use material::{update_model_uniform, ModelDepth, ModelMaterial};
pub use pipeline::{
    ModelMaterialPlugin, MODEL_ATTRIBUTE_SHINE_CENTER, MODEL_ATTRIBUTE_SHINE_NORMAL,
};
pub use uniform::{ModelLightingMode, ModelMaterialUniform};
pub use unlit::{UnlitMaterial, UnlitMaterialPlugin};
