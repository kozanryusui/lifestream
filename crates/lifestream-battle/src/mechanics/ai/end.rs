//! Executes actor and formation scripts at the battle ending boundary.
//!
//! The outcome owner latches invocation before calling this adapter. Actor lanes
//! run in order, followed by formation dispatch. Outputs retain priority zero so
//! required end work can execute while ordinary battle selection is held.

use super::{
    formation,
    runtime::{self, AiRuntime},
};
use crate::{combatant::state::AiActor, turn::command::SchedulingClass};

use anyhow::{anyhow, Result};
use bevy::prelude::*;

/// Runs the actors' and the formation's battle-end scripts after combat ending latches.
pub(crate) fn run(world: &mut World, root: Entity) -> Result<()> {
    if world.get::<AiRuntime>(root).is_none() {
        return Ok(());
    }
    let mut actors = world.query::<&AiActor>();
    let mut lanes: Vec<_> = actors.iter(world).map(|actor| actor.slot).collect();
    lanes.sort_by_key(|lane| usize::from(lane));
    let outcome = (|| -> Result<()> {
        for lane in lanes {
            runtime::invoke(world, root, &lane, 6, SchedulingClass::try_from(0)?)?;
        }
        formation::flush(world, root)
    })();
    if let Err(error) = &outcome {
        runtime::fault(world, anyhow!("{error:#}"), runtime::FaultSource::Dispatch);
    }
    outcome
}
