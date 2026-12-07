//! Entity-owned LINE compatibility behavior lives here.
//!
//! Normal fields continue stationary near, enter, and leave processing while
//! player movement control is locked. Selected fields suppress that stationary
//! updater for raw player-lock state `1`. Movement-driven LINE behavior remains
//! gated by movement control in the trigger subsystem.

/// Returns whether stationary LINE evaluation is suppressed by player lock state `1`.
pub(crate) fn suppresses_stationary_updates(
    field_name: &str,
    movement_control_enabled: bool,
) -> bool {
    !movement_control_enabled
        && matches!(
            field_name,
            "ropest" | "sango3" | "las3_3" | "jetin1" | "sbwy4_6"
        )
}
