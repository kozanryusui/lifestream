//! Converts saved field placement to an engine transition resource.
//!
//! Startup loading applies saved placement through the normal field setup path.

use lifestream_field::map::jump::{FieldMapJumpPlacement, FieldMapJumpSpawn};
use lifestream_state::autosave::SaveTargetLocation;
use lifestream_vm_field::FieldRotation;

/// Builds the spawn resource consumed during field load.
pub(super) fn spawn_from_target(target: &SaveTargetLocation) -> Option<FieldMapJumpSpawn> {
    target.spawn.as_ref().map(|spawn| FieldMapJumpSpawn {
        x: spawn.x,
        y: spawn.y,
        walkmesh: spawn.walkmesh,
        direction: FieldRotation::from_raw(spawn.direction),
        placement: FieldMapJumpPlacement::GatedByMovementControl,
    })
}
