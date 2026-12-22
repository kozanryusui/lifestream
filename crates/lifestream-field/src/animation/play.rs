//! Runtime field animation command system.
//!
//! This module consumes VM-authored and movement-authored animation requests
//! during the fixed field frame.

use crate::simulation::FieldSimulation;
use crate::vm::FieldScript;
use crate::{
    entity::FieldEntity,
    map::jump::FieldDeparture,
    model::{animation::FieldModelAnimationList, FieldModel},
    movement::{FieldCharacterAnimationMap, FieldMovementAnimationHandoff},
    vm::FieldVmResource,
};

use bevy::{animation::graph::AnimationNodeIndex, ecs::message::MessageReader, prelude::*};
use lifestream_formats::MODEL_FPS;
use lifestream_vm_field::{
    AnimationCommand, AnimationPlaybackMode, EntityCompletionKind, EntityIndex,
};
use log::warn;

use super::{
    state::{FieldAnimationFrameWindow, FieldAnimationPlaybackState, FieldAnimationState},
    update::restore_loop_animation,
};

/// Routed animation speed update from a script.
#[derive(Message, Debug)]
pub(crate) struct FieldAnimationSetSpeedMessage {
    /// The field VM entity index whose animation speed should change.
    pub entity_index: EntityIndex,
    /// The new speed factor. `1.0` is normal speed.
    pub speed: f32,
}

/// Adds an entity index to a frame authority list if it is not already present.
fn push_unique_entity(entities: &mut Vec<EntityIndex>, entity: &EntityIndex) {
    if !entities.iter().any(|existing| existing == entity) {
        entities.push(entity.clone());
    }
}

/// Semantic animation selector used by the unified animation consumer.
///
/// Idle/Walk/Run are resolved inside the consumer: for
/// `player_controlled` entities the indices come from
/// [`FieldCharacterAnimationMap`]; otherwise they fall
/// back to fixed animation ids `0/1/2`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) enum FieldAnimation {
    /// Idle/stand animation.
    #[default]
    Idle,
    /// Walking animation.
    Walk,
    /// Running animation.
    Run,
    /// Raw FF7 animation id bypassing any character-slot remapping.
    Raw(u8),
}

/// Same-animation replay policy for looped animation requests.
///
/// Only meaningful for [`AnimationPlaybackMode::Loop`]. One-shots always
/// restart on every request.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum FieldAnimationReplayPolicy {
    /// Leave the current loop running when the requested raw animation id is active.
    ///
    /// A held or clipped clip of that id continues as a loop over the full clip.
    #[default]
    KeepIfAlreadyPlaying,
    /// Restart the clip even when it is already active.
    Restart,
    /// Store the loop request while a one-shot animation remains active.
    ///
    /// A request for the held clip continues the loop from the held frame.
    DeferDuringOneShot,
}

/// Animation play request emitted by movement presentation systems.
#[derive(Message, Debug, Clone)]
pub(crate) struct FieldMovementAnimationPlayMessage {
    /// FF7 entity token that identifies the animated model.
    pub entity_index: EntityIndex,
    /// Semantic animation selector for presentation playback.
    pub animation: FieldAnimation,
    /// Stores the playback rate multiplier. `1.0` equals raw animation step `0x10`.
    pub speed: f32,
    /// Same-animation replay policy for loop requests.
    pub replay_policy: FieldAnimationReplayPolicy,
}

/// Replaces the active clip of a field model with `animation_id`.
///
/// The clip starts at the first frame of `window` and advances `speed` model
/// frames per fixed tick. The player stays paused; the fixed step advances
/// [`FieldAnimationState::frame`] and the render sample seeks the player.
/// Returns `false` and leaves the model unchanged when the clip is not loaded.
pub(super) fn field_animation_start_clip(
    animation_player: &mut AnimationPlayer,
    animation_list: &FieldModelAnimationList,
    animation_state: &mut FieldAnimationState,
    animation_id: u8,
    window: &FieldAnimationFrameWindow,
    speed: f32,
) -> bool {
    let index = usize::from(animation_id);
    let (Some(animation_index), Some(clip_last_frame)) = (
        animation_list.animation_indices.get(index),
        animation_list.last_frames.get(index),
    ) else {
        return false;
    };

    let first_frame = window.first_frame();
    animation_player.stop_all();
    animation_player
        .start(*animation_index)
        .set_seek_time(first_frame / MODEL_FPS)
        .pause();
    animation_state.active_animation_id = Some(animation_id);
    animation_state.current_speed = speed;
    animation_state.frame.snap(first_frame);
    animation_state.last_frame = window.last_frame(*clip_last_frame);
    true
}

/// Continues the selected clip of a model after its clips were replaced.
///
/// The replacements of the stand, walk and run loops can have other lengths;
/// the frame then stays inside the new clip.
pub(crate) fn field_animation_resume_clip(
    animation_player: &mut AnimationPlayer,
    animation_list: &FieldModelAnimationList,
    animation_state: &mut FieldAnimationState,
) {
    let Some(index) = animation_state.active_animation_id.map(usize::from) else {
        return;
    };
    let (Some(node), Some(last_frame)) = (
        animation_list.animation_indices.get(index),
        animation_list.last_frames.get(index),
    ) else {
        return;
    };
    if animation_state.playback == FieldAnimationPlaybackState::Loop {
        animation_state.last_frame = f32::from(*last_frame);
    }
    let frame = animation_state
        .frame
        .current
        .min(animation_state.last_frame);
    animation_state.frame.snap(frame);
    animation_player
        .start(*node)
        .set_seek_time(frame / MODEL_FPS)
        .pause();
}

/// Returns the active Bevy animation node from the runtime animation state.
pub(super) fn active_animation_node_index(
    animation_list: &FieldModelAnimationList,
    animation_state: &FieldAnimationState,
) -> Option<AnimationNodeIndex> {
    let active_animation_id = animation_state.active_animation_id?;
    animation_list
        .animation_indices
        .get(usize::from(active_animation_id))
        .cloned()
}

/// Resolves a semantic [`FieldAnimation`] to a raw FF7 animation id.
///
/// For player-controlled entities, the character animation map remaps the Idle/Walk/Run
/// slots. For non-player entities, the defaults 0/1/2 are used.
fn resolve_animation_id(
    animation: &FieldAnimation,
    field_entity: &FieldEntity,
    animation_map: &FieldCharacterAnimationMap,
) -> u8 {
    match animation {
        FieldAnimation::Idle => {
            if field_entity.player_controlled {
                animation_map.stand
            } else {
                0
            }
        }
        FieldAnimation::Walk => {
            if field_entity.player_controlled {
                animation_map.walk
            } else {
                1
            }
        }
        FieldAnimation::Run => {
            if field_entity.player_controlled {
                animation_map.run
            } else {
                2
            }
        }
        FieldAnimation::Raw(id) => *id,
    }
}

/// Applies VM and movement animation requests to field models.
///
/// Runs after movement presentation has emitted its requests. VM play and stop
/// messages are consumed first, and movement animation requests for those entities are
/// ignored for the current fixed field frame. Pending return-to-loop handoffs
/// resolve after these messages so same-frame script commands can affect the
/// model orientation on the same frame. A handoff waits while a script of the
/// entity still waits in its blocking one-shot opcode, so a script that a
/// higher-priority script suspended keeps the last frame of the clip.
pub(super) fn field_animation_apply_play_messages(
    mut simulation: ResMut<FieldSimulation>,
    mut commands: Commands,
    mut vm_play_messages: MessageReader<FieldScript<AnimationCommand>>,
    mut movement_play_messages: MessageReader<FieldMovementAnimationPlayMessage>,
    mut stop_messages: MessageReader<FieldScript<AnimationCommand>>,
    departure: Option<Res<FieldDeparture>>,
    field_vm: Option<Res<FieldVmResource>>,
    animation_map: Res<FieldCharacterAnimationMap>,
    mut field_models: Query<
        (
            Entity,
            &FieldEntity,
            &FieldModelAnimationList,
            &mut AnimationPlayer,
            &mut FieldAnimationState,
        ),
        With<FieldModel>,
    >,
) {
    let mut vm_authority_entities = Vec::new();

    for entity_index in stop_messages
        .read()
        .filter_map(|FieldScript(command)| match command {
            AnimationCommand::StopEntityAnimation { entity } => Some(entity),
            _ => None,
        })
    {
        push_unique_entity(&mut vm_authority_entities, entity_index);

        let Some((entity, _, _, _, mut animation_state)) = simulation
            .entity(entity_index)
            .and_then(|entity| field_models.get_mut(entity).ok())
        else {
            warn!(
                "Failed to stop animation for entity {} because no field entity matches",
                entity_index
            );
            continue;
        };

        commands
            .entity(entity)
            .remove::<FieldMovementAnimationHandoff>();
        // The held frame stays on the rig because the fixed step skips holds.
        animation_state.playback = FieldAnimationPlaybackState::Hold;
    }

    for (entity_index, animation, speed, mode) in
        vm_play_messages
            .read()
            .filter_map(|FieldScript(command)| match command {
                AnimationCommand::PlayAnimation {
                    entity,
                    animation,
                    speed,
                    mode,
                } => Some((entity, *animation, *speed, mode)),
                _ => None,
            })
    {
        push_unique_entity(&mut vm_authority_entities, entity_index);

        match mode {
            AnimationPlaybackMode::Loop => {
                let Some((
                    entity,
                    field_entity,
                    animation_list,
                    mut animation_player,
                    mut animation_state,
                )) = simulation
                    .entity(entity_index)
                    .and_then(|entity| field_models.get_mut(entity).ok())
                else {
                    warn!(
                        "Failed to play animation {} for {} because no field entity matches that entity index",
                        animation, entity_index
                    );
                    continue;
                };

                commands
                    .entity(entity)
                    .remove::<FieldMovementAnimationHandoff>();
                apply_loop_animation_request(
                    field_entity,
                    animation_list,
                    &mut animation_player,
                    &mut animation_state,
                    &mut simulation,
                    entity_index,
                    animation,
                    speed,
                    FieldAnimationReplayPolicy::DeferDuringOneShot,
                    None,
                );
            }
            AnimationPlaybackMode::Once { frames, completion } => {
                let frame_window = FieldAnimationFrameWindow::from_selection(frames);

                let Some((entity, _, animation_list, mut animation_player, mut animation_state)) =
                    simulation
                        .entity(entity_index)
                        .and_then(|entity| field_models.get_mut(entity).ok())
                else {
                    warn!(
                        "Failed to play animation {} for {} because no field entity matches that entity index",
                        animation, entity_index
                    );
                    continue;
                };

                if !field_animation_start_clip(
                    &mut animation_player,
                    animation_list,
                    &mut animation_state,
                    animation,
                    &frame_window,
                    speed,
                ) {
                    warn!(
                        "Failed to play FF7 animation {} for {} because the animation does not exist",
                        animation, entity_index
                    );
                    continue;
                }

                commands
                    .entity(entity)
                    .remove::<FieldMovementAnimationHandoff>();
                animation_state.playback = FieldAnimationPlaybackState::OneShot {
                    completion: *completion,
                    frames: frame_window,
                };
            }
        }
    }

    for message in movement_play_messages.read() {
        if vm_authority_entities
            .iter()
            .any(|entity_index| entity_index == &message.entity_index)
        {
            continue;
        }

        let Some((_, field_entity, animation_list, mut animation_player, mut animation_state)) =
            simulation
                .entity(&message.entity_index)
                .and_then(|entity| field_models.get_mut(entity).ok())
        else {
            warn!(
                "Failed to play animation {:?} for {} because no field entity matches that entity index",
                message.animation, message.entity_index
            );
            continue;
        };

        let animation_id = resolve_animation_id(&message.animation, field_entity, &animation_map);

        apply_loop_animation_request(
            field_entity,
            animation_list,
            &mut animation_player,
            &mut animation_state,
            &mut simulation,
            &message.entity_index,
            animation_id,
            message.speed,
            message.replay_policy,
            Some(&message.animation),
        );
    }

    if departure.is_some_and(|departure| matches!(*departure, FieldDeparture::Map { .. })) {
        return;
    }

    for (_, field_entity, animation_list, mut animation_player, mut animation_state) in
        field_models.iter_mut()
    {
        // Restore return-to-loop one-shots after script commands apply. This lets
        // same-frame commands (e.g. direction changes) execute on the same frame.
        // The original returns to the loop when the waiting `ANIME1` or
        // `CANIM2` runs again. Field `zmind3`, entity `cloud`, script 0 waits
        // in an `ANIME1` while scripts 3 and 4 run, so Cloud keeps the pose.
        let script_waits = field_vm.as_ref().is_some_and(|field_vm| {
            field_vm
                .vm
                .waits_in_one_shot_animation(&field_entity.entity_index)
        });
        if matches!(
            animation_state.playback,
            FieldAnimationPlaybackState::ReturnToLoopPending
        ) && !script_waits
        {
            restore_loop_animation(
                field_entity,
                animation_list,
                &mut animation_player,
                &mut animation_state,
            );
        }
    }
}

/// Applies a looped animation request after arbitration accepts it.
fn apply_loop_animation_request(
    field_entity: &FieldEntity,
    animation_list: &FieldModelAnimationList,
    animation_player: &mut AnimationPlayer,
    animation_state: &mut FieldAnimationState,
    simulation: &mut FieldSimulation,
    entity_index: &EntityIndex,
    animation_id: u8,
    speed: f32,
    replay_policy: FieldAnimationReplayPolicy,
    semantic_animation: Option<&FieldAnimation>,
) {
    if semantic_animation.is_none() {
        animation_state.loop_animation_id = Some(animation_id);
        animation_state.loop_animation_speed = speed;
    }

    if replay_policy == FieldAnimationReplayPolicy::DeferDuringOneShot
        && matches!(
            animation_state.playback,
            FieldAnimationPlaybackState::OneShot { .. }
        )
    {
        return;
    }

    // Movement loops can replace VM one-shots. Notify the same completion as
    // the natural finisher so animation waits do not stay blocked after the
    // one-shot is replaced.
    if matches!(
        animation_state.playback,
        FieldAnimationPlaybackState::OneShot { .. }
    ) {
        simulation.complete(entity_index.clone(), EntityCompletionKind::Animation);
    }

    if animation_state.active_animation_id == Some(animation_id) {
        match &replay_policy {
            FieldAnimationReplayPolicy::Restart => {}
            _ if matches!(animation_state.playback, FieldAnimationPlaybackState::Loop) => {
                return;
            }
            // A loop of a held or clipped clip continues from its current frame over
            // the full clip. Field `kuro_3`, entities `iwa1` to `iwa3` hold frame 0,
            // 19 or 39 and then loop, which keeps each rock in step with its timer.
            // Field `las3_2` ends Cloud's jump with a clip of his run animation, so
            // holding a direction after landing runs on from the jump pose.
            _ => {
                if let Some(last_frame) = animation_list.last_frames.get(usize::from(animation_id))
                {
                    animation_state.last_frame =
                        FieldAnimationFrameWindow::Full.last_frame(*last_frame);
                }
                animation_state.current_speed = speed;
                animation_state.playback = FieldAnimationPlaybackState::Loop;
                return;
            }
        }
    }

    if !field_animation_start_clip(
        animation_player,
        animation_list,
        animation_state,
        animation_id,
        &FieldAnimationFrameWindow::Full,
        speed,
    ) {
        match semantic_animation {
            Some(animation) => {
                warn!(
                    "Failed to play FF7 animation {} (semantic {:?}) for {} because the animation does not exist",
                    animation_id, animation, field_entity.entity_index
                );
            }
            None => {
                warn!(
                    "Failed to play FF7 animation {} for {} because the animation does not exist",
                    animation_id, field_entity.entity_index
                );
            }
        }
        return;
    }

    animation_state.playback = FieldAnimationPlaybackState::Loop;
}

/// Applies routed animation speed changes from scripts.
///
/// Updates the base animation speed on [`FieldEntity`] and the speed of the
/// active clip from the next fixed step on.
pub(super) fn field_animation_apply_speed(
    simulation: Res<FieldSimulation>,
    mut speed_messages: MessageReader<FieldAnimationSetSpeedMessage>,
    mut field_models: Query<(&mut FieldEntity, &mut FieldAnimationState)>,
) {
    for message in speed_messages.read() {
        let field_entity = simulation
            .entity(&message.entity_index)
            .and_then(|entity| field_models.get_mut(entity).ok());

        let Some((mut field_entity, mut animation_state)) = field_entity else {
            warn!(
                "Failed to set animation speed for entity {} because no field entity matches",
                message.entity_index
            );
            continue;
        };

        field_entity.animation_speed = message.speed;
        animation_state.current_speed = message.speed;
    }
}
