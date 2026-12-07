//! Converts between script entity positions and field bodies.
//!
//! Script positions are signed integer field units with a raw walkmesh
//! triangle id. Body positions are `f32` field units with a resolved
//! [`WalkmeshID`]. Both use the same axes, so the conversion only casts.

use crate::{
    body::FieldBody,
    map::walkmesh::{FieldWalkmesh, WalkmeshID},
};

use bevy::prelude::*;
use lifestream_vm_field::EntityPosition;
use log::warn;

/// Places a body at a script position without drawing the way there.
///
/// A `None` Z or walkmesh triangle keeps the body's value. A triangle id
/// that the field walkmesh does not contain leaves the body without a
/// triangle.
pub(crate) fn place_body(
    body: &mut FieldBody,
    x: i16,
    y: i16,
    z: Option<i16>,
    walkmesh: Option<u16>,
    walkmeshes: &FieldWalkmesh,
) {
    let z = z.map(f32::from).unwrap_or(body.position.z);
    body.place(Vec3::new(f32::from(x), f32::from(y), z));
    let Some(walkmesh) = walkmesh else {
        return;
    };
    let walkmesh_id = WalkmeshID::from_raw_u16(walkmesh);
    if walkmeshes.triangle(&walkmesh_id).is_none() {
        warn!("Placement names walkmesh triangle {walkmesh}, which the field does not contain");
        body.walkmesh = None;
        return;
    }
    body.walkmesh = Some(walkmesh_id);
}

/// Returns the script position of a body.
///
/// Coordinates truncate toward zero; a body without a triangle reports
/// triangle `0`.
pub(crate) fn body_position(body: &FieldBody) -> EntityPosition {
    EntityPosition {
        x: body.position.x as i16,
        y: body.position.y as i16,
        z: body.position.z as i16,
        walkmesh: body.walkmesh.as_ref().map(WalkmeshID::raw_u16).unwrap_or(0),
    }
}
