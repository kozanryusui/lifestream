//! Logical position, walkmesh triangle and facing of field models.
//!
//! [`FieldBody`] is the authority for where a field model stands, which
//! walkmesh triangle carries it and where it faces. Fixed-tick systems
//! (movement, turns, jumps, ladders, triggers, talk, map-jump placement and
//! saves) and the field script host read and write it. The root
//! [`Transform`] and the rotation joint only draw the body:
//! [`field_body_present`] interpolates them in `Update` between the pose at the
//! start of the latest fixed tick and the pose at its end. Systems that run on
//! render time read the drawn transforms.
//!
//! # Coordinate space
//!
//! Positions are field units in Bevy field space (X and Y on the walkmesh
//! plane, Z up). Facing is a rotation about the Z axis.

use crate::{
    map::walkmesh::WalkmeshID,
    model::{FieldModelJoints, FieldModelRotationJoint},
};

use bevy::prelude::*;
use lifestream_vm_field::FieldRotation;

/// Logical position, walkmesh triangle and facing of a field model.
///
/// The model loader inserts it on each field model root at the origin with
/// no triangle and the default facing; script placement commands set it at field load.
/// Motion that the fixed tick writes to [`Self::position`] and
/// [`Self::facing`] is drawn interpolated; [`Self::place`] and
/// [`Self::face`] move the body without interpolation.
#[derive(Component, Debug, Clone)]
pub(crate) struct FieldBody {
    /// Position in field units, Bevy field space.
    pub(crate) position: Vec3,
    /// Walkmesh triangle that carries the body; `None` when no placement or
    /// movement has resolved one.
    pub(crate) walkmesh: Option<WalkmeshID>,
    /// Facing as a rotation about the field Z axis.
    pub(crate) facing: Quat,
    /// Facing byte that scripts read while player input walks the body: the
    /// field's control direction plus a multiple of 32, as the original's
    /// input gives it. `None` when the facing comes from anything else.
    ///
    /// The original keeps the facing as a byte that directional input sets
    /// exactly, and scripts compare it for equality: the jump lines of
    /// `las2_2` start the jump only at facing 80 or 208. [`Self::facing`]
    /// comes from the walked vector instead, which slope projection bends by
    /// a fraction of a step, wall slides turn it along the wall, and the
    /// stick gives any angle. Without this byte, such checks almost never
    /// pass. Input movement sets it, also while the walk slides, because the
    /// original keeps the held direction when the player walks into a wall;
    /// every other facing change clears it.
    pub(crate) input_facing: Option<FieldRotation>,
    /// Position the latest blocked input movement tried to reach, in field units,
    /// Bevy field space.
    ///
    /// Input movement clears it on every model and sets it on blocked movers.
    /// Line and exit triggers of the next fixed tick test crossings against it.
    pub(crate) attempted_position: Option<Vec3>,
    /// Position at the start of the latest fixed tick.
    start_position: Vec3,
    /// Facing at the start of the latest fixed tick.
    start_facing: Quat,
}

impl FieldBody {
    /// Returns a body at `position` with `facing`.
    pub(crate) fn new(position: Vec3, facing: Quat) -> Self {
        Self {
            position,
            walkmesh: None,
            facing,
            input_facing: None,
            attempted_position: None,
            start_position: position,
            start_facing: facing,
        }
    }

    /// Moves the body to `position` without drawing the way there.
    pub(crate) fn place(&mut self, position: Vec3) {
        self.position = position;
        self.start_position = position;
    }

    /// Turns the body to `facing` without drawing the turn.
    pub(crate) fn face(&mut self, facing: Quat) {
        self.facing = facing;
        self.input_facing = None;
        self.start_facing = facing;
    }
}

/// Records the start pose of every body before the fixed field tick changes it.
///
/// Runs at the start of each fixed field tick, before fixed state update.
pub(crate) fn field_body_begin_tick(mut bodies: Query<&mut FieldBody>) {
    for mut body in &mut bodies {
        body.start_position = body.position;
        body.start_facing = body.facing;
    }
}

/// Draws the bodies between the start and the end of the latest fixed tick.
///
/// Runs in `Update` before the camera follows the drawn player position, and
/// once at the end of the field load, where the start and end poses match.
pub(crate) fn field_body_present(
    time: Res<Time<Fixed>>,
    mut roots: Query<
        (&FieldBody, &FieldModelJoints, &mut Transform),
        Without<FieldModelRotationJoint>,
    >,
    mut rotation_joints: Query<&mut Transform, With<FieldModelRotationJoint>>,
) {
    let fraction = time.overstep_fraction();
    for (body, joints, mut transform) in &mut roots {
        transform.translation = body.start_position.lerp(body.position, fraction);
        if let Ok(mut rotation) = rotation_joints.get_mut(joints.rotation) {
            rotation.rotation = body.start_facing.slerp(body.facing, fraction);
        }
    }
}
