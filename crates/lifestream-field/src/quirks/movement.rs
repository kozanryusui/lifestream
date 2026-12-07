//! Field movement compatibility behavior lives here.
//!
//! The movement solver handles normal walkmesh and entity collision for field
//! models. Some fields clear collision results for selected runtime model slots
//! after the movement probes have run. Those exceptions are keyed by loaded
//! field name and field-local model index because the script entity index is not
//! always the same value as the runtime movement slot.

/// Returns whether a field model ignores movement walkmesh and entity collision.
///
/// `field_model_id` is the field-local model index assigned from the loaded
/// field model list. Field `blin68_2`, id `0x107`, applies this to model slot
/// `1` for entity 3 (`ba`), script 5, opcode `MOVE -935, 66` at offset
/// `0x037A`. `player_controlled` must reflect the current controllable entity
/// state because field `rktsid`, id `0x22E`, applies the exception to
/// non-player movement only.
pub(crate) fn ignores_model_movement_collision(
    field_name: &str,
    field_model_id: usize,
    player_controlled: bool,
) -> bool {
    if field_name == "blin68_2" && field_model_id == 1 {
        return true;
    }

    field_name == "rktsid" && !player_controlled
}
