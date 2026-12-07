//! Hardcoded behavior for field `"farm"` lives here.
//!
//! The original field instantiation path patches ambient-floor lighting for
//! four chocobo models on field `"farm"`. The FLD section 2 model bytes remain
//! authoritative for all other models.

use bevy::prelude::Vec3;

/// Field name that owns the chocobo ambient-floor override.
pub const FIELD_NAME: &str = "farm";

/// Field-model indices patched by the field `"farm"` instantiation path.
const CHOCOBO_MODEL_INDICES: [usize; 4] = [3, 4, 5, 7];

/// Red channel in normalized RGB channel units for the chocobo ambient floor.
const CHOCOBO_AMBIENT_FLOOR_RED: f32 = 128.0 / 255.0;

/// Green channel in normalized RGB channel units for the chocobo ambient floor.
const CHOCOBO_AMBIENT_FLOOR_GREEN: f32 = 100.0 / 255.0;

/// Blue channel in normalized RGB channel units for the chocobo ambient floor.
const CHOCOBO_AMBIENT_FLOOR_BLUE: f32 = 0.0 / 255.0;

/// Returns whether field `"farm"` applies its hardcoded chocobo ambient-floor override.
pub fn uses_chocobo_ambient_floor(field_name: &str, model_index: usize) -> bool {
    field_name == FIELD_NAME && CHOCOBO_MODEL_INDICES.contains(&model_index)
}

/// Returns the hardcoded chocobo ambient floor for a patched field-model index.
///
/// Callers must first check [`uses_chocobo_ambient_floor`] with the field name
/// and model index. All patched chocobo models use the same normalized RGB
/// coefficient values, derived from raw bytes `128, 100, 0` divided by `255.0`.
pub fn ambient_floor_for_chocobo(_model_index: usize) -> Vec3 {
    Vec3::new(
        CHOCOBO_AMBIENT_FLOOR_RED,
        CHOCOBO_AMBIENT_FLOOR_GREEN,
        CHOCOBO_AMBIENT_FLOOR_BLUE,
    )
}
