//! Runtime animation systems for field models.
//!
//! This module registers animation startup, routed VM animation commands,
//! movement-owned loop requests, the fixed-tick animation clock with one-shot
//! completion, visibility updates, and display offsets.
//!
//! Animation steps, display offset steps and the copy of script visibility to
//! the model meshes skip the frame that starts a battle or a map jump
//! ([`crate::FieldExitFrame`]).

mod init;
pub(crate) mod offset;
mod play;
mod state;
mod update;
mod visibility;

use crate::vm::FieldScript;
use crate::FieldUpdate;
use crate::{clear_field_messages, AddFieldMessage};
use crate::{
    field_entities_advance, field_running, FieldDataLoadedSystems, FieldFrameSystems, FieldPhase,
};
use crate::{FieldApply, FieldApplySystems};

use bevy::prelude::*;
use lifestream_vm_field::AnimationCommand;

pub(crate) use play::{
    field_animation_resume_clip, FieldAnimation, FieldAnimationReplayPolicy,
    FieldAnimationSetSpeedMessage, FieldMovementAnimationPlayMessage,
};
#[cfg(feature = "dev-tools")]
pub(crate) use state::FieldAnimationPlaybackState;
pub(crate) use state::FieldAnimationState;
pub(crate) use visibility::FieldScriptVisibility;

/// Plugin that owns field animation runtime systems outside model loading.
pub struct FieldAnimationPlugin;

impl Plugin for FieldAnimationPlugin {
    fn build(&self, app: &mut App) {
        app.add_field_message::<play::FieldMovementAnimationPlayMessage>()
            .add_field_message::<play::FieldAnimationSetSpeedMessage>()
            .add_systems(
                OnEnter(FieldPhase::Load),
                (
                    state::field_animation_add_component,
                    init::field_animation_init_models,
                )
                    .chain()
                    .in_set(FieldDataLoadedSystems::ModelSetup),
            )
            .add_systems(
                FieldApply,
                (
                    offset::field_display_offset_apply,
                    play::field_animation_apply_speed,
                    visibility::field_animation_apply_visibility,
                )
                    .in_set(FieldApplySystems::Apply),
            )
            .add_systems(
                OnEnter(FieldPhase::Load),
                (
                    play::field_animation_apply_play_messages,
                    visibility::field_animation_show_visibility,
                )
                    .in_set(FieldDataLoadedSystems::Presentation),
            )
            .add_systems(
                OnEnter(FieldPhase::Load),
                (
                    clear_field_messages::<FieldScript<AnimationCommand>>,
                    clear_field_messages::<play::FieldMovementAnimationPlayMessage>,
                    clear_field_messages::<play::FieldAnimationSetSpeedMessage>,
                )
                    .in_set(FieldDataLoadedSystems::Cleanup),
            )
            .add_systems(
                FixedUpdate,
                (
                    play::field_animation_apply_play_messages,
                    update::field_animation_update_state,
                    update::field_animation_step.run_if(field_entities_advance),
                    visibility::field_animation_present_new_models,
                )
                    .chain()
                    .after(FieldFrameSystems::Simulation)
                    .run_if(field_running),
            )
            .add_systems(
                FixedUpdate,
                update::field_animation_apply_movement_handoff
                    .in_set(FieldFrameSystems::StateUpdate)
                    .run_if(field_running),
            )
            .add_systems(
                FixedUpdate,
                (
                    offset::field_display_offset_step,
                    visibility::field_animation_show_visibility,
                )
                    .chain()
                    .in_set(FieldFrameSystems::Simulation)
                    .run_if(field_running)
                    .run_if(field_entities_advance),
            )
            .add_systems(
                FieldUpdate,
                offset::field_display_offset_interpolate.run_if(field_running),
            )
            .add_systems(
                FieldUpdate,
                update::field_animation_sample.run_if(field_running),
            );
    }
}
