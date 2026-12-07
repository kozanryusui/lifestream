//! Default animation startup for loaded field models.
//!
//! Loaded field models enter the runtime with raw animation id `0` looping.
//! Later VM and movement requests replace this state through the shared
//! animation play path.

use crate::model::{animation::FieldModelAnimationList, FieldModel};

use bevy::prelude::*;
use log::warn;

use super::{
    play::field_animation_start_clip,
    state::{FieldAnimationFrameWindow, FieldAnimationState},
};

/// Initializes all field models to loop animation `0`.
pub(super) fn field_animation_init_models(
    mut field_models: Query<(
        &FieldModel,
        &FieldModelAnimationList,
        &mut AnimationPlayer,
        &mut FieldAnimationState,
    )>,
) {
    for (field_model, animation_list, mut animation_player, mut animation_state) in
        field_models.iter_mut()
    {
        if !field_animation_start_clip(
            &mut animation_player,
            animation_list,
            &mut animation_state,
            0,
            &FieldAnimationFrameWindow::Full,
            1.0,
        ) {
            warn!(
                "Failed to initialize animation 0 for field model {} because no animations are loaded",
                field_model.id
            );
            continue;
        }
        animation_state.loop_animation_id = Some(0);
        animation_state.loop_animation_speed = 1.0;
    }
}
