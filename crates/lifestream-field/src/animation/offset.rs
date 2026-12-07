//! Display offset interpolation system.
//!
//! A script display offset applies a world-space visual displacement to a field
//! entity without changing its logical position. The offset is written to
//! the [`FieldDisplayOffsetJoint`] child joint, which sits above the
//! rotation joint in the model hierarchy so the displacement stays in
//! world space regardless of entity facing.
//!
//! Three interpolation modes are supported:
//! - **Instant**: offset is applied immediately.
//! - **Linear**: linear interpolation over frames.
//! - **Cosine**: ease-in-ease-out cosine curve over frames.
//!
//! The fixed simulation steps an offset a frame per tick: an offset of `D`
//! frames shows its start in the request tick and its target `D` ticks later,
//! and reports completion in that tick. Render updates interpolate between the
//! last two ticks.

use crate::simulation::FieldSimulation;
use crate::vm::FieldScript;
use crate::{
    entity::FieldEntity,
    model::{FieldDisplayOffsetJoint, FieldModelJoints},
};
use lifestream_app::interpolation::Interpolated;

use bevy::{ecs::message::MessageReader, prelude::*};
use lifestream_vm_field::{
    EntityCompletionKind, InterpolationCurve, MovementCommand, OffsetMovementType,
};
use log::warn;

/// Runtime state for display offset interpolation.
///
/// Attached to the root entity (alongside [`FieldEntity`]) when a script
/// display offset is set. All offsets are in field units.
#[derive(Component, Debug, Clone)]
pub(crate) struct FieldDisplayOffset {
    /// Active interpolation curve, or `None` when idle.
    curve: Option<InterpolationCurve>,
    /// Target offset.
    target: Vec3,
    /// Snapshot of the offset at interpolation start.
    start: Vec3,
    /// Offset after the last two ticks.
    value: Interpolated<Vec3>,
    /// Total duration in frames.
    duration: u16,
    /// Frames already stepped.
    step: u16,
}

impl FieldDisplayOffset {
    /// Draws the offset of the latest tick without interpolation from the
    /// tick before.
    pub(super) fn snap(&mut self) {
        let current = self.value.current;
        self.value.snap(current);
    }
}

/// Applies incoming display offset messages to field entities.
///
/// For instant mode the offset is applied immediately. For linear and
/// cosine modes the interpolation state is initialized and
/// [`field_display_offset_step`] takes over.
pub(super) fn field_display_offset_apply(
    simulation: Res<FieldSimulation>,
    mut commands: Commands,
    mut offset_messages: MessageReader<FieldScript<MovementCommand>>,
    field_models: Query<(Entity, &FieldEntity, &FieldModelJoints)>,
    mut offset_joints: Query<&mut Transform, With<FieldDisplayOffsetJoint>>,
    offsets: Query<&FieldDisplayOffset>,
) {
    for (entity_index, movement, x, y, z) in
        offset_messages
            .read()
            .filter_map(|FieldScript(command)| match command {
                MovementCommand::SetEntityDisplayOffset {
                    entity,
                    movement,
                    x,
                    y,
                    z,
                } => Some((
                    entity,
                    movement,
                    f32::from(*x),
                    f32::from(*y),
                    f32::from(*z),
                )),
                _ => None,
            })
    {
        let field_entity = simulation
            .entity(entity_index)
            .and_then(|entity| field_models.get(entity).ok());

        let Some((entity, _, joints)) = field_entity else {
            warn!(
                "Failed to set display offset for entity {} because no field entity matches",
                entity_index
            );
            continue;
        };

        let target = Vec3::new(x, y, z);
        // Snapshot the current offset if we already have state, otherwise
        // read from the joint transform.
        let current = offsets
            .get(entity)
            .map(|o| o.value.current)
            .unwrap_or_else(|_| {
                offset_joints
                    .get(joints.display_offset)
                    .map(|t| t.translation)
                    .unwrap_or(Vec3::ZERO)
            });

        match movement {
            OffsetMovementType::Instant => {
                // Apply the offset immediately to the joint.
                if let Ok(mut joint_transform) = offset_joints.get_mut(joints.display_offset) {
                    joint_transform.translation = target;
                }

                commands.entity(entity).insert(FieldDisplayOffset {
                    curve: None,
                    target,
                    start: target,
                    value: Interpolated::new(target),
                    duration: 0,
                    step: 0,
                });
            }
            OffsetMovementType::Linear(duration) => {
                commands.entity(entity).insert(FieldDisplayOffset {
                    curve: Some(InterpolationCurve::Linear),
                    target,
                    start: current,
                    value: Interpolated::new(current),
                    duration: duration.0,
                    step: 0,
                });
            }
            OffsetMovementType::Cosine(duration) => {
                commands.entity(entity).insert(FieldDisplayOffset {
                    curve: Some(InterpolationCurve::Cosine),
                    target,
                    start: current,
                    value: Interpolated::new(current),
                    duration: duration.0,
                    step: 0,
                });
            }
        }
    }
}

/// Steps display offsets by a frame during fixed simulation.
///
/// Runs after the VM tick and its command apply. An offset at step `D` writes
/// its target and reports completion; the VM pulls it at the next tick.
pub(super) fn field_display_offset_step(
    mut simulation: ResMut<FieldSimulation>,
    mut offsets: Query<(&FieldEntity, &mut FieldDisplayOffset)>,
) {
    for (field_entity, mut offset) in offsets.iter_mut() {
        offset.value.advance();
        let Some(curve) = offset.curve else {
            continue;
        };

        let fraction = if offset.duration == 0 {
            1.0
        } else {
            f32::from(offset.step) / f32::from(offset.duration)
        };
        offset.value.current = offset.start.lerp(offset.target, curve.ease(fraction));

        if offset.step >= offset.duration {
            offset.value.current = offset.target;
            offset.curve = None;
            simulation.complete(
                field_entity.entity_index.clone(),
                EntityCompletionKind::DisplayOffset,
            );
        } else {
            offset.step += 1;
        }
    }
}

/// Writes display offsets interpolated between the last two fixed ticks in `Update`.
pub(super) fn field_display_offset_interpolate(
    time: Res<Time<Fixed>>,
    offsets: Query<(&FieldDisplayOffset, &FieldModelJoints)>,
    mut offset_joints: Query<&mut Transform, With<FieldDisplayOffsetJoint>>,
) {
    let fraction = time.overstep_fraction();
    for (offset, joints) in offsets.iter() {
        if let Ok(mut joint_transform) = offset_joints.get_mut(joints.display_offset) {
            joint_transform.translation = offset.value.sample(fraction);
        }
    }
}
