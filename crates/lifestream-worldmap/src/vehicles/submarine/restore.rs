//! Restores submarine control after the first world script pass.
//!
//! Underwater returns require a saved submarine placement. The submarine owner
//! sets depth and camera mode before the session resolves terrain.

use super::motion;
use crate::{
    camera::WorldCameraMode, session::WorldSimulation, WorldArrival, WorldConfiguration,
    WorldMapKind, WorldModel,
};
use anyhow::{ensure, Result};
use lifestream_state::{WorldPlacementSlot, WorldSnapshot};
use std::f32::consts::{PI, TAU};

/// Field destination whose underwater return uses the saved submarine placement.
const SAVED_SUBMARINE_DESTINATION: u16 = 0x1e;

/// Restores underwater submarine depth and camera before scene terrain resolution.
/// Returns whether the controlled actor is an underwater submarine.
pub(in crate::vehicles) fn restore_control(
    configuration: &WorldConfiguration,
    saved: &WorldSnapshot,
    simulation: &mut WorldSimulation,
) -> Result<bool> {
    let controlled = simulation.controlled;
    let underwater = configuration.selection.family == WorldMapKind::Underwater
        && controlled
            .as_ref()
            .and_then(|identity| simulation.actors.get(identity))
            .is_some_and(|actor| actor.model.as_ref() == Some(&WorldModel::Submarine));
    if !underwater {
        return Ok(false);
    }
    ensure!(
        !matches!(
            &configuration.arrival,
            WorldArrival::FamilyTransition { .. }
                | WorldArrival::Field {
                    destination: SAVED_SUBMARINE_DESTINATION
                }
        ) || saved.entities[WorldPlacementSlot::Submarine as usize].model
            == u8::from(&WorldModel::Submarine),
        "world submarine placement is absent from saved slot 4"
    );
    simulation.camera.mode = WorldCameraMode::Rotating;
    if let Some(actor) = controlled
        .as_ref()
        .and_then(|identity| simulation.actors.get_mut(identity))
    {
        actor.airborne = true;
        // Every underwater start places the submarine at the shallow bound. A field
        // return then starts above the proximity range of the entrance it left.
        actor.position.y = motion::SHALLOW_DEPTH;
        actor.previous_position.y = motion::SHALLOW_DEPTH;
        // The world start runs an input step before the first frame. Underwater
        // input aims the submarine at native `0x800 - yaw`, which is `PI - yaw` in
        // radians, so the scene starts with that heading instead of turning into it.
        let heading = (PI - simulation.camera.target_yaw).rem_euclid(TAU);
        actor.target_heading = heading;
        actor.movement_heading = heading;
    }
    Ok(true)
}

/// Rejects an underwater restore that has no permitted terrain below the submarine.
pub(in crate::vehicles) fn validate_control(simulation: &WorldSimulation) -> Result<()> {
    ensure!(
        simulation
            .controlled
            .as_ref()
            .and_then(|identity| simulation.actors.get(identity))
            .is_some_and(|actor| actor.terrain.is_some()),
        "world submarine has no permitted underwater terrain at its saved placement"
    );
    Ok(())
}
