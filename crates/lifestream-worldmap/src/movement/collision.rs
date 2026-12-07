//! Resolves grounded entity contacts using the original's model occupancy rows.
//!
//! Actor identity order determines ties. Wrapped displacement and visibility
//! remain independent; actors can leave an existing overlap without getting stuck.

use crate::{
    coordinates::{self, NearbyImage},
    model::WorldModel,
    WorldPhysicalEntity,
};

use bevy::prelude::*;
use lifestream_vm_world::entity::EntityRef;
use std::collections::BTreeMap;

/// Occupancy rows of models 0 through 25 (table `0096ddb0`), eight per model.
///
/// Row `z` and bit `x` cover the native X/Z displacement cell
/// `((d + 0x400) >> 8)` in 256-unit steps across `-0x400..0x400`, so bit 3 and
/// 4 of rows 3 and 4 cover `-256..256` on both axes. Every row is symmetric.
const OCCUPANCY: [[u8; 8]; 26] = [
    [0x00, 0x00, 0x00, 0x18, 0x18, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x18, 0x18, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x18, 0x18, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x18, 0x3c, 0x3c, 0x18, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x18, 0x18, 0x00, 0x00, 0x00],
    [0x00, 0x18, 0x3c, 0x7e, 0x7e, 0x3c, 0x18, 0x00],
    [0x00, 0x00, 0x18, 0x3c, 0x3c, 0x18, 0x00, 0x00],
    [0x00, 0x00, 0x18, 0x3c, 0x3c, 0x18, 0x00, 0x00],
    [0x18, 0x3c, 0x7e, 0xff, 0xff, 0x7e, 0x3c, 0x18],
    [0x00, 0x00, 0x00, 0x18, 0x18, 0x00, 0x00, 0x00],
    [0x3c, 0x7e, 0xff, 0xff, 0xff, 0xff, 0x7e, 0x3c],
    [0x3c, 0x7e, 0xff, 0xff, 0xff, 0xff, 0x7e, 0x3c],
    [0x00, 0x00, 0x00, 0x18, 0x18, 0x00, 0x00, 0x00],
    [0x00, 0x18, 0x3c, 0x7e, 0x7e, 0x3c, 0x18, 0x00],
    [0x18, 0x3c, 0x7e, 0xff, 0xff, 0x7e, 0x3c, 0x18],
    [0x00, 0x00, 0x00, 0x18, 0x18, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x18, 0x18, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x18, 0x18, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x18, 0x18, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x18, 0x18, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x18, 0x18, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x18, 0x18, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x18, 0x3c, 0x3c, 0x18, 0x00, 0x00],
];

/// Returns the occupancy rows of a model that blocks other actors.
///
/// Models from 26 on and the snow poles 21 through 23 do not collide.
fn occupancy(model: &WorldModel) -> Option<&'static [u8; 8]> {
    if matches!(
        model,
        WorldModel::SnowPoleA | WorldModel::SnowPoleB | WorldModel::SnowPoleC
    ) {
        return None;
    }
    OCCUPANCY.get(*model as usize)
}

/// Tests the original's overlap of two models at a native X/Z displacement.
///
/// `delta` points from the moving actor to the other one. The moving actor's
/// row `z` bit `x` or the other actor's mirrored row `7 - z` bit `7 - x`
/// overlaps (`world_classify_entity_overlap`, `00762a21`).
fn overlaps(own: &[u8; 8], other: &[u8; 8], delta: Vec2) -> bool {
    if delta.x.abs() >= 1024.0 || delta.y.abs() >= 1024.0 {
        return false;
    }
    let cell = |value: f32| ((value.floor() as i32 + 0x400) >> 8) as usize;
    let (x, z) = (cell(delta.x), cell(delta.y));
    if x > 7 || z > 7 {
        return false;
    }
    own[z] >> x & 1 != 0 || other[7 - z] >> (7 - x) & 1 != 0
}

/// Describes contact at a candidate position, including whether it blocks approach.
pub(super) struct Contact {
    /// Contacted logical identity, independent of render entity lifetime.
    pub entity: EntityRef,
    /// Whether movement approaches an overlap instead of escaping it.
    pub blocks: bool,
}

/// Checks both shapes and returns the first blocking contact, otherwise overlap.
pub(super) fn contact(
    identity: &EntityRef,
    actor: &WorldPhysicalEntity,
    from: &Vec3,
    to: &Vec3,
    actors: &BTreeMap<EntityRef, WorldPhysicalEntity>,
) -> Option<Contact> {
    if actor.airborne || actor.retained {
        return None;
    }
    let own = actor.model.as_ref().and_then(occupancy)?;
    let mut overlap = None;
    for (other_id, other) in actors {
        if other_id == identity || other.airborne || other.retained {
            continue;
        }
        let Some(other_rows) = other.model.as_ref().and_then(occupancy) else {
            continue;
        };
        let new = coordinates::displacement(to, &other.position, NearbyImage::Collision);
        if !overlaps(own, other_rows, new) {
            continue;
        }
        let old = coordinates::displacement(from, &other.position, NearbyImage::Collision);
        let blocks = new.abs().element_sum() < old.abs().element_sum();
        let contact = Contact {
            entity: *other_id,
            blocks,
        };
        if blocks {
            return Some(contact);
        }
        if overlap.is_none() {
            overlap = Some(contact);
        }
    }
    overlap
}
