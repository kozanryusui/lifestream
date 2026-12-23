//! Fixed-tick animation clock, completion and render sampling.
//!
//! Field models advance their active clip on the fixed tick in the original
//! order: script requests start clips after the VM tick, the completion check
//! runs next (the original end-of-script-pass finalization), and the step
//! advances every running clip by its speed. A one-shot whose last frame is
//! `L` shows frame 1 in its request tick, frame `L` `L - 1` ticks later, and
//! completes in the tick after that, so the script resumes `L + 1` ticks after
//! the request. Render updates seek the paused [`AnimationPlayer`] to the
//! frame interpolated between the last two ticks.

use crate::entity::FieldEntity;
use crate::model::animation::FieldModelAnimationList;
use crate::movement::{
    ladder::FieldLadderController, FieldMovement, FieldMovementAnimationHandoff,
    FieldMovementController,
};
use crate::simulation::FieldSimulation;

use bevy::prelude::*;
use lifestream_formats::MODEL_FPS;
use lifestream_vm_field::{AnimationCompletionMode, EntityCompletionKind};
use log::warn;

use super::play::{active_animation_node_index, field_animation_start_clip};
use super::state::{FieldAnimationFrameWindow, FieldAnimationPlaybackState, FieldAnimationState};

/// Resolves finished one-shots and wraps loops after the VM tick.
///
/// Runs after the play requests of the tick and before
/// [`field_animation_step`]. A one-shot completes when its frame reaches its
/// last frame; the completion reaches the VM at the next tick. Loops of
/// entities without player control wrap to frame `0` here once they reached
/// their last frame.
pub(super) fn field_animation_update_state(
    mut simulation: ResMut<FieldSimulation>,
    mut field_models: Query<(&FieldEntity, &mut FieldAnimationState)>,
) {
    for (field_entity, mut animation_state) in field_models.iter_mut() {
        let reached_end = animation_state.frame.current.floor() >= animation_state.last_frame;
        match animation_state.playback.clone() {
            FieldAnimationPlaybackState::Loop => {
                if reached_end && !field_entity.player_controlled {
                    animation_state.frame.current = 0.0;
                }
            }
            FieldAnimationPlaybackState::OneShot { completion, .. } => {
                if !reached_end {
                    continue;
                }
                simulation.complete(
                    field_entity.entity_index.clone(),
                    EntityCompletionKind::Animation,
                );
                animation_state.frame.current = animation_state.last_frame;
                animation_state.playback = match completion {
                    // Keeps the completed pose until the next tick's play
                    // requests restore the loop after the script resumed.
                    AnimationCompletionMode::ReturnToLoop => {
                        FieldAnimationPlaybackState::ReturnToLoopPending
                    }
                    AnimationCompletionMode::HoldLastFrame => FieldAnimationPlaybackState::Hold,
                };
            }
            FieldAnimationPlaybackState::ReturnToLoopPending
            | FieldAnimationPlaybackState::Hold => {}
        }
    }
}

/// Advances running clips by their speed during the fixed tick.
///
/// Holds and pending loop restorations keep their frame. A forward clip past
/// its last frame clamps to it, except player-controlled loops, which wrap to
/// frame `0`. A backward clip below frame `0` wraps to its last frame.
pub(super) fn field_animation_step(
    mut field_models: Query<(&FieldEntity, &mut FieldAnimationState)>,
) {
    for (field_entity, mut animation_state) in field_models.iter_mut() {
        animation_state.frame.advance();
        if animation_state.active_animation_id.is_none()
            || matches!(
                animation_state.playback,
                FieldAnimationPlaybackState::Hold
                    | FieldAnimationPlaybackState::ReturnToLoopPending
            )
        {
            continue;
        }

        let last_frame = animation_state.last_frame;
        let mut frame = animation_state.frame.current + animation_state.current_speed;
        if frame > last_frame {
            let player_loop = field_entity.player_controlled
                && animation_state.playback == FieldAnimationPlaybackState::Loop;
            frame = if player_loop { 0.0 } else { last_frame };
        } else if frame < 0.0 {
            frame = last_frame;
        }
        animation_state.frame.current = frame;
    }
}

/// Seeks the paused players to the frame between the last two fixed ticks in `Update`.
///
/// A clip that wrapped during the last tick still shows its last frame for that
/// tick. A forward wrap from the clip's end blends into the first pose, which
/// the clip repeats after its last frame; other wraps hold the frame.
pub(super) fn field_animation_sample(
    time: Res<Time<Fixed>>,
    mut field_models: Query<(
        &FieldModelAnimationList,
        &mut AnimationPlayer,
        &FieldAnimationState,
    )>,
) {
    let fraction = time.overstep_fraction();
    for (animation_list, mut animation_player, animation_state) in field_models.iter_mut() {
        let Some(animation_index) = active_animation_node_index(animation_list, animation_state)
        else {
            continue;
        };
        let Some(active_animation) = animation_player.animation_mut(animation_index) else {
            continue;
        };
        let frame = &animation_state.frame;
        let wrapped = (frame.current - frame.previous) * animation_state.current_speed < 0.0;
        let clip_end = animation_state
            .active_animation_id
            .and_then(|id| animation_list.last_frames.get(usize::from(id)))
            .map(|last_frame| f32::from(*last_frame));
        let frame = if wrapped {
            if animation_state.current_speed > 0.0 && clip_end == Some(animation_state.last_frame) {
                frame
                    .previous
                    .lerp(animation_state.last_frame + 1.0, fraction)
            } else {
                frame.previous
            }
        } else {
            frame.sample(fraction)
        };
        active_animation.set_seek_time(frame / MODEL_FPS);
    }
}

/// Applies delayed loop restoration after completed scripted movement.
///
/// Runs during fixed state update after one-shot animation completion has been
/// finalized. The visual grace counter is decremented before the VM tick and
/// ticking; if the VM has not replaced movement or animation ownership before
/// the counter expires, the entity returns to its saved loop animation.
pub(super) fn field_animation_apply_movement_handoff(
    mut simulation: ResMut<FieldSimulation>,
    mut commands: Commands,
    mut field_models: Query<
        (
            Entity,
            &FieldEntity,
            &FieldModelAnimationList,
            &mut AnimationPlayer,
            &mut FieldAnimationState,
            &mut FieldMovementAnimationHandoff,
        ),
        (
            Without<FieldMovementController>,
            Without<FieldMovement>,
            Without<FieldLadderController>,
        ),
    >,
) {
    for (
        entity,
        field_entity,
        animation_list,
        mut animation_player,
        mut animation_state,
        mut animation_handoff,
    ) in field_models.iter_mut()
    {
        animation_handoff.remaining_ticks = animation_handoff.remaining_ticks.saturating_sub(1);
        if animation_handoff.remaining_ticks > 0 {
            continue;
        }

        if matches!(
            animation_state.playback,
            FieldAnimationPlaybackState::OneShot { .. }
        ) {
            simulation.complete(
                field_entity.entity_index.clone(),
                EntityCompletionKind::Animation,
            );
        }

        restore_loop_animation(
            field_entity,
            animation_list,
            &mut animation_player,
            &mut animation_state,
        );
        commands
            .entity(entity)
            .remove::<FieldMovementAnimationHandoff>();
    }
}

/// Restores the saved looping animation after the completion handoff expires.
pub(super) fn restore_loop_animation(
    field_entity: &FieldEntity,
    animation_list: &FieldModelAnimationList,
    animation_player: &mut AnimationPlayer,
    animation_state: &mut FieldAnimationState,
) {
    let Some(loop_animation_id) = animation_state.loop_animation_id else {
        animation_state.playback = FieldAnimationPlaybackState::Loop;
        return;
    };

    let speed = animation_state.loop_animation_speed;
    if !field_animation_start_clip(
        animation_player,
        animation_list,
        animation_state,
        loop_animation_id,
        &FieldAnimationFrameWindow::Full,
        speed,
    ) {
        warn!(
            "Failed to restore loop animation {} for {} because the animation does not exist",
            loop_animation_id, field_entity.entity_index
        );
    }
    animation_state.playback = FieldAnimationPlaybackState::Loop;
}
