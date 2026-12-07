//! Routes actor flash requests into scope-owned sprite work.
//!
//! Actor execution samples presentation inputs. Fixed emitters sample attachment
//! points and borrow scene-owned sprite assets after point publication. Sprite
//! clocks and camera-relative presentation own the emitted visual tails.

pub(crate) mod attachment;
pub(crate) mod ground;
mod gunfire;

pub(crate) use attachment::{advance as advance_attachment, spawn_spark};
pub(crate) use ground::{advance as advance_ground, start_for_effect as start_ground};
pub(crate) use gunfire::{
    advance as advance_gunfire, start_for_effect as start_gunfire, GunfireStart,
};

use crate::{actor::program::ProgramId, presentation::TransformSamples};

use anyhow::Result;
use bevy::prelude::*;
use lifestream_formats::battle::ActorPresentation;

/// Routes flash operations into their scope-owned fixed workers.
///
/// Ground flashes capture placement scale; model-relative flashes capture local
/// position and sprite dimensions; gun fire captures its attachment selection.
/// Other operations return false for their adapter.
pub(crate) fn schedule(
    commands: &mut Commands,
    scope: Entity,
    owner: &ProgramId,
    operation: &ActorPresentation,
    pose: &TransformSamples,
) -> Result<bool> {
    if ground::schedule(commands, scope, owner, operation, pose)? {
        return Ok(true);
    }
    if gunfire::schedule(commands, scope, owner.actor, operation, pose) {
        return Ok(true);
    }
    Ok(attachment::schedule(commands, scope, owner, operation))
}
