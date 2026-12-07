//! Scripted field-movement controller runtime and fixed completion handoff state.
//!
//! The module attaches movement controllers from fixed script command application,
//! drives controller motion in fixed simulation, and finalizes completion
//! after the VM tick before the next movement step.

use crate::{
    animation::{FieldAnimation, FieldAnimationReplayPolicy, FieldMovementAnimationPlayMessage},
    body::FieldBody,
    entity::FieldEntity,
    map::walkmesh::FieldWalkmesh,
    model::FieldModel,
    movement::{
        diagnostics::FieldMovementDiagnosticsDisplay,
        locomotion::{
            FieldMovementAnimationHandoff, FIELD_MOVEMENT_ANIMATION_HANDOFF_TICKS,
            FIELD_MOVEMENT_ANIMATION_SPEED,
        },
        model::FieldMovement,
        rotation::FieldVmDirectionAuthorityFrame,
        slip::FieldMovementSlipState,
        solver::{
            resolve_movement_attempt, resolve_movement_without_collision, EntityCollisionSource,
            MovementResolution, MovementSolverContext, MovementTargetLimit,
        },
    },
    quirks,
    vm::FieldVmResource,
};

use bevy::{
    ecs::message::{MessageReader, MessageWriter},
    prelude::*,
};
use lifestream_vm_field::{EntityIndex, MoveTarget, MovementSpeed};
use log::warn;

/// Base planar distance that triggers the exact-target snap for coordinate
/// script movement.
///
/// Snap when `distance^2 < 4`, which corresponds to less than 2 field units from the
/// target.
const POSITION_TARGET_BASE_EPSILON: f32 = 2.0;

/// Field movement tick rate used by coordinate-target arrival checks.
///
/// The snap distance of script movement uses the scripted speed for one 30 Hz field
/// frame. Controller motion uses the same fixed field-frame timestep so
/// collision probing stays independent of render-frame cadence.
const FIELD_MOVEMENT_TICKS_PER_SECOND: f32 = 30.0;

/// Resolved runtime target for the movement controller.
#[derive(Debug, Clone)]
pub(crate) enum FieldMovementTarget {
    /// Fixed world position. The target does not change over time.
    Position(Vec2),
    /// Dynamic entity target. The controller re-reads the target entity's
    /// position each frame. The stop distance is cached because it is
    /// derived from the mover's and target's collision radii plus the
    /// FF7 arrival slack, all of which are constant for the controller's
    /// lifetime.
    Entity {
        /// The FF7 entity index to track.
        entity_index: EntityIndex,
        /// Pre-computed planar arrival distance in field units. Matches
        /// the original game's check
        /// `(mover_radius + target_radius)^2 + 0x1000` translated into a
        /// planar distance via `sqrt(radius_sum^2 + arrival_slack^2)`,
        /// where `arrival_slack = sqrt(4096) * field_scale`.
        stop_distance: f32,
    },
}

/// Runtime controller for one scripted `MoveEntity` command.
///
/// Coordinate targets are fully resolved at creation time. Entity targets
/// carry the target entity index and a pre-computed stop distance. Only
/// the target position is re-read every frame, matching the original
/// game's dynamic chase/follow behavior for entity-target movement. Collision radii
/// are treated as constant for the controller's lifetime.
///
/// When a higher-priority script preempts a movement-waiting priority,
/// the VM sends a cancel command and retries the movement after the
/// higher-priority script finishes.
#[derive(Component, Debug, Clone)]
pub struct FieldMovementController {
    /// The FF7 entity index whose movement completion should be reported.
    pub entity_index: EntityIndex,
    /// The movement target, either a fixed position or a tracked entity.
    pub(crate) target: FieldMovementTarget,
    /// Speed source used while this controller is active.
    pub(super) speed: MovementSpeed,
    /// Whether the controller is paused by a routed movement command.
    /// When paused, the controller does not drive movement and the entity
    /// should play its idle animation.
    pub(super) paused: bool,
    /// When true, walk/run animation is not auto-selected during movement.
    /// Set by CMOVE and FMOVE so the script controls animation.
    pub(crate) animation_suppressed: bool,
}

mod request;
pub(super) use request::{
    field_movement_apply_controller, field_movement_apply_pause, field_movement_cancel_controller,
};

mod step;
pub(super) use step::{
    field_movement_apply_scripted_locomotion_animation, field_movement_drive_scripted_controllers,
};

mod completion;
use completion::coordinate_target_reached;
pub(super) use completion::field_movement_complete_controllers;

use step::movement_controller_speed;
