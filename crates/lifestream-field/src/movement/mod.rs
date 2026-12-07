//! Field movement systems for scripted controllers, input, and walkmesh motion.
//!
//! The fixed movement chain skips the frame that starts a battle or a map jump
//! ([`crate::FieldExitFrame`]).

pub(crate) mod collision;
pub(crate) mod controllable;
mod controller;
pub(crate) mod diagnostics;
pub(crate) mod input;
pub(crate) mod jump;
pub(crate) mod ladder;
mod locomotion;
pub(crate) mod model;
pub(crate) mod position;
pub mod rotation;
pub(crate) mod slip;
mod solver;
pub(crate) mod speed;
pub(crate) mod turn;
pub(crate) mod wall;

use super::{Field, FieldFrameSystems, FieldPhase};
use crate::AddFieldMessage;
use crate::{field_entities_advance, field_running};
use crate::{field_run_apply, FieldApply, FieldApplySystems};

use crate::FieldDataLoadedSystems;

use bevy::prelude::*;
use lifestream_vm_field::FieldRotation;

use rotation::FieldRotationQuatExt;

pub(crate) use controllable::FieldMovementSetControllableMessage;
pub(crate) use controller::FieldMovementController;
pub(crate) use input::FieldMovementControlMessage;
pub(crate) use locomotion::{FieldCharacterAnimationMap, FieldMovementAnimationHandoff};
pub(crate) use model::FieldMovement;

pub struct FieldMovementPlugin;

impl Plugin for FieldMovementPlugin {
    fn build(&self, app: &mut App) {
        app.add_field_message::<controllable::FieldMovementSetControllableMessage>()
            .add_field_message::<input::FieldMovementControlMessage>()
            .add_systems(
                OnEnter(FieldPhase::Load),
                field_movement_initialize_resources.in_set(FieldDataLoadedSystems::ClearTransient),
            )
            .add_systems(
                FieldApply,
                (
                    (
                        controller::field_movement_cancel_controller,
                        jump::field_movement_cancel_jumps,
                        ladder::field_movement_cancel_ladders,
                        collision::field_movement_apply_collision_radius,
                        collision::field_movement_apply_solid_state,
                        controllable::field_movement_apply_controllable,
                        speed::field_movement_apply_speed,
                    )
                        .chain(),
                    (
                        controller::field_movement_apply_controller,
                        turn::field_movement_apply_turn,
                        jump::field_movement_apply_jump,
                        ladder::field_movement_apply_ladder,
                        controller::field_movement_apply_pause,
                        input::field_movement_apply_control,
                        input::field_movement_stop_player_on_control_disable,
                        wall::field_movement_apply_walkmesh_lock,
                        slip::field_movement_apply_slip_state,
                        locomotion::field_movement_apply_character_animation_map,
                    )
                        .chain(),
                )
                    .chain()
                    .in_set(FieldApplySystems::Apply),
            )
            .add_systems(
                OnEnter(FieldPhase::Load),
                crate::map::jump::field_map_jump_apply_spawn
                    .in_set(FieldDataLoadedSystems::VmApply)
                    .after(field_run_apply),
            )
            .add_systems(
                FixedUpdate,
                (
                    turn::field_movement_step_turns,
                    controller::field_movement_complete_controllers,
                    input::field_movement_input,
                    model::field_movement_move_model,
                    controller::field_movement_drive_scripted_controllers,
                    jump::field_movement_step_jumps,
                    ladder::field_movement_update_ladder_animation,
                    ladder::field_movement_drive_ladder,
                    controller::field_movement_apply_scripted_locomotion_animation,
                    locomotion::field_movement_apply_player_idle_animation,
                )
                    .chain()
                    .in_set(FieldFrameSystems::Simulation)
                    .run_if(field_running)
                    .run_if(field_entities_advance),
            );
    }
}

/// Initializes field-local movement resources at the start of field setup.
///
/// This runs before init script calls apply so init-time movement-control
/// commands can overwrite movement control state during the same data-loaded
/// pass.
fn field_movement_initialize_resources(mut commands: Commands, field: Res<Field>) {
    commands.insert_resource(input::FieldMovementControlDirection {
        rotation: FieldRotation::from_raw(field.fld.control_direction).to_quat(),
    });
    commands.insert_resource(locomotion::FieldCharacterAnimationMap::default());
    commands.insert_resource(rotation::FieldVmDirectionAuthorityFrame::default());
    commands.insert_resource(diagnostics::FieldMovementDiagnosticsDisplay::default());
    commands.insert_resource(slip::FieldMovementSlipState::default());
}
