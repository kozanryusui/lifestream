//! Field-model debug values are formatted here.
//!
//! The helpers convert runtime movement, visibility, animation, and vector
//! state into compact lines sized for the debug information windows.

use crate::{
    animation::{FieldAnimationPlaybackState, FieldAnimationState},
    model::{animation::FieldModelAnimationList, FieldModelMeshEntities},
    movement::{FieldMovement, FieldMovementController},
};

use bevy::prelude::*;

/// Returns a compact field-world vector label.
pub(super) fn vector_label(value: Vec3) -> String {
    format!("{:.1},{:.1},{:.1}", value.x, value.y, value.z)
}

/// Returns a compact model movement label.
pub(super) fn movement_label(
    movement: Option<&FieldMovement>,
    controller: Option<&FieldMovementController>,
) -> String {
    match movement {
        Some(movement) => format!(
            "move {} speed {:.1} ctl {}",
            vector_label(movement.direction),
            movement.speed,
            bool_label(controller.is_some())
        ),
        None => format!("move idle ctl {}", bool_label(controller.is_some())),
    }
}

/// Returns animation ownership and current sample information.
pub(super) fn animation_lines(
    state: Option<&FieldAnimationState>,
    player: Option<&AnimationPlayer>,
    list: Option<&FieldModelAnimationList>,
) -> Vec<String> {
    let Some(state) = state else {
        return vec!["anim <missing>".to_string()];
    };
    let mode = match &state.playback {
        FieldAnimationPlaybackState::Loop => "loop",
        FieldAnimationPlaybackState::OneShot { .. } => "one-shot",
        FieldAnimationPlaybackState::ReturnToLoopPending => "pending",
        FieldAnimationPlaybackState::Hold => "hold",
    };
    let active = optional_animation_id(state.active_animation_id);
    let loop_id = optional_animation_id(state.loop_animation_id);
    let seek = state
        .active_animation_id
        .and_then(|id| list?.animation_indices.get(usize::from(id)))
        .and_then(|node| player?.animation(*node))
        .map(|animation| animation.seek_time())
        .map(|seconds| format!("{:.3}", seconds))
        .unwrap_or_else(|| "--".to_string());
    vec![
        format!("anim {} mode {} loop {}", active, mode, loop_id),
        format!("anim t {} speed {:.3}", seek, state.current_speed),
    ]
}

/// Returns whether every rendered subobject is visible.
pub(super) fn visibility_label(
    meshes: &FieldModelMeshEntities,
    visibility: &Query<&Visibility>,
) -> &'static str {
    if meshes.meshes.iter().all(|mesh| {
        visibility
            .get(*mesh)
            .is_ok_and(|value| *value != Visibility::Hidden)
    }) {
        "y"
    } else {
        "n"
    }
}

/// Returns a compact boolean label.
pub(super) fn bool_label(value: bool) -> &'static str {
    if value {
        "y"
    } else {
        "n"
    }
}

/// Returns a raw animation id or an unset marker.
fn optional_animation_id(id: Option<u8>) -> String {
    id.map(|id| id.to_string())
        .unwrap_or_else(|| "--".to_string())
}
