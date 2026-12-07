//! Hardcoded behavior for field `"ujunon1"` lives here.
//!
//! The original field instantiation path draws the lower elevator door of
//! field `"ujunon1"` without model lighting. The door keeps its vertex colors.

/// Field name that owns the unlit elevator door.
const FIELD_NAME: &str = "ujunon1";

/// Field-model index of the lower elevator door, used by entity 23 `"eldrd"`.
const DOOR_MODEL_INDEX: usize = 14;

/// Returns whether a field model draws its vertex colors without model lighting.
pub fn model_is_unlit(field_name: &str, model_index: usize) -> bool {
    field_name == FIELD_NAME && model_index == DOOR_MODEL_INDEX
}
