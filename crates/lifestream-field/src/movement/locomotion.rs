//! Locomotion-owned animation maps and delayed idle handoff.

use crate::input::FieldInputStatus;
use crate::vm::FieldScript;
use crate::{
    animation::{
        FieldAnimation, FieldAnimationReplayPolicy, FieldAnimationState,
        FieldMovementAnimationPlayMessage,
    },
    entity::FieldEntity,
    model::FieldModel,
};

use bevy::{
    ecs::message::{MessageReader, MessageWriter},
    prelude::*,
};
use lifestream_vm_field::{AnimationCommand, CharacterActionSlot};

use super::{
    controller::FieldMovementController,
    jump::FieldJumpController,
    ladder::{FieldLadderController, FieldLadderLanding},
    model::FieldMovement,
};

/// Defines the playback rate for movement-owned idle, walk, and run loops.
///
/// The field runtime writes raw animation step `0x10` when movement selects
/// walk or run, so this rate stays independent of script animation speed
/// stored on [`FieldEntity::animation_speed`].
pub(crate) const FIELD_MOVEMENT_ANIMATION_SPEED: f32 = 1.0;

/// Remaps the player character's locomotion animation slots.
///
/// Scripts store three animation indices in the global VM state. The unified animation consumer reads them when
/// resolving idle, walk, or run animations for the player-controlled
/// entity. Defaults to animation 0 (idle), 1 (walk), 2 (run).
#[derive(Resource, Debug, Clone, Copy)]
pub(crate) struct FieldCharacterAnimationMap {
    /// Animation index for the standing/idle pose.
    pub stand: u8,
    /// Animation index for walking.
    pub walk: u8,
    /// Animation index for running.
    pub run: u8,
}

impl Default for FieldCharacterAnimationMap {
    fn default() -> Self {
        Self {
            stand: 0,
            walk: 1,
            run: 2,
        }
    }
}

/// Applies [`AnimationCommand::SetCharacterAnimationMap`] commands to the
/// [`FieldCharacterAnimationMap`] resource.
pub(super) fn field_movement_apply_character_animation_map(
    mut map: ResMut<FieldCharacterAnimationMap>,
    mut messages: MessageReader<FieldScript<AnimationCommand>>,
) {
    for (action_id, animation) in messages
        .read()
        .filter_map(|FieldScript(command)| match command {
            AnimationCommand::SetCharacterAnimationMap {
                animation,
                action_id,
                ..
            } => Some((action_id, *animation)),
            _ => None,
        })
    {
        match action_id {
            CharacterActionSlot::Stand => map.stand = animation,
            CharacterActionSlot::Walk => map.walk = animation,
            CharacterActionSlot::Run => map.run = animation,
        }
    }
}

/// Marker component left on an entity after scripted locomotion completes.
///
/// Used by delayed saved-loop restoration to keep walk or run active until
/// the VM has had a chance to issue a follow-up command such as another move
/// or a jump. CMOVE and FMOVE suppress movement-owned locomotion animation,
/// so those controllers do not leave this marker.
#[derive(Component, Debug, Clone, Copy)]
pub(crate) struct FieldMovementAnimationHandoff {
    /// Number of VM ticks remaining before saved-loop restoration may run.
    pub(crate) remaining_ticks: u8,
}

/// Number of VM ticks to wait after scripted movement completion before the
/// saved-loop restoration may act. Two ticks account for the completion
/// notification tick plus a yielding backward jump of a script loop.
pub(crate) const FIELD_MOVEMENT_ANIMATION_HANDOFF_TICKS: u8 = 2;

/// Requests the player-controlled entity's stationary animation.
///
/// While the player has control, a standing player plays the stand slot of
/// [`FieldCharacterAnimationMap`] and ignores the saved loop of `DFANM`. Field
/// `nmkin_5`, entity 3, script 6 sets the saved loop to the kneel animation 10
/// before the Guard Scorpion battle and never restores it. Without control,
/// walk and run return to the saved loop. A player that landed from a ladder
/// in this frame keeps its climb pose.
pub(super) fn field_movement_apply_player_idle_animation(
    input_status: Res<FieldInputStatus>,
    animation_map: Res<FieldCharacterAnimationMap>,
    mut animation_requests: MessageWriter<FieldMovementAnimationPlayMessage>,
    player_models: Query<
        (&FieldEntity, &FieldAnimationState),
        (
            With<FieldModel>,
            Without<FieldMovement>,
            Without<FieldMovementController>,
            Without<FieldMovementAnimationHandoff>,
            Without<FieldJumpController>,
            Without<FieldLadderController>,
            Without<FieldLadderLanding>,
        ),
    >,
) {
    let Some((field_entity, animation_state)) = player_models
        .iter()
        .find(|(field_entity, _)| field_entity.player_controlled)
    else {
        return;
    };

    let (animation_id, speed) = if input_status.movement_control_enabled() {
        (animation_map.stand, FIELD_MOVEMENT_ANIMATION_SPEED)
    } else {
        let Some(loop_animation_id) = animation_state.loop_animation_id else {
            return;
        };
        let is_walk = animation_state.active_animation_id == Some(animation_map.walk);
        let is_run = animation_state.active_animation_id == Some(animation_map.run);
        if !is_walk && !is_run {
            return;
        }
        (loop_animation_id, animation_state.loop_animation_speed)
    };

    animation_requests.write(FieldMovementAnimationPlayMessage {
        entity_index: field_entity.entity_index.clone(),
        animation: FieldAnimation::Raw(animation_id),
        speed,
        replay_policy: FieldAnimationReplayPolicy::DeferDuringOneShot,
    });
}
