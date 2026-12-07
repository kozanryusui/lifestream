//! Exposes visible model materials to field lighting and effect systems.
//!
//! Field systems own per-instance uniforms and texture swaps for these assets.

pub(crate) use lifestream_render::model::{
    ModelLightingMode as FieldModelLightingMode, ModelMaterial as FieldModelMaterial,
    MODEL_ATTRIBUTE_SHINE_CENTER as FIELD_MODEL_ATTRIBUTE_SHINE_CENTER,
    MODEL_ATTRIBUTE_SHINE_NORMAL as FIELD_MODEL_ATTRIBUTE_SHINE_NORMAL,
};
