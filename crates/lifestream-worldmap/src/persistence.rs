//! Captures scene-owned world state for persistent module handoffs.
//!
//! The memory crate encodes bytes. This module selects native category slots
//! from live actors and preserves slots whose category is absent in this scene.
//! Preserved positions come from the game memory, so a model that another
//! owner places while the scene runs keeps its position.
//! When two live actors share a slot category, the second goes to the extra
//! positions of the snapshot.
//! Glacier updates marker fields when poles change, so capture retains them
//! from the session snapshot.

use crate::{
    angle,
    camera::WorldCameraMode,
    navigation::NavigationMode,
    session::WorldSimulation,
    terrain::WorldTerrain,
    vehicles::{RiderState, SavedControl},
    vm::WorldRuntime,
    WorldMapKind, WorldModel,
};

use anyhow::{Context, Result};
use lifestream_state::{FF7Memory, WorldEntityPosition, WorldPlacementSlot, WorldSnapshot};

/// Captures the world-owned fields at the frozen exit boundary.
///
/// `memory` supplies the positions of models without a live actor. Live
/// actors replace the positions of their own models.
pub fn capture(
    runtime: &WorldRuntime,
    simulation: &WorldSimulation,
    terrain: Option<&WorldTerrain>,
    navigation: &NavigationMode,
    memory: &FF7Memory,
) -> Result<WorldSnapshot> {
    let mut snapshot = runtime.state.saved.clone();
    // The session copy dates from scene entry. A vehicle that the player
    // receives on the world map has its position only in the memory.
    let placed = memory.world_snapshot()?;
    snapshot.entities = placed.entities;
    snapshot.extra_entities = placed.extra_entities;
    let mut written = [false; 6];
    for actor in simulation.actors.values() {
        let Some(model) = actor.model.as_ref() else {
            continue;
        };
        if actor.retained || actor.hidden {
            // Attached and hidden actors correspond to native entities whose
            // 0x08 flag suppresses slot writes; their previous placement remains
            // saved. The Diamond Weapon cutscene hides the Highwind before it
            // flies it next to Diamond, so the Highwind keeps its landing spot.
            continue;
        }
        let slot = match model {
            WorldModel::Cloud | WorldModel::Tifa | WorldModel::Cid => {
                Some(WorldPlacementSlot::Leader)
            }
            WorldModel::Chocobo => Some(WorldPlacementSlot::Chocobo),
            WorldModel::TinyBronco | WorldModel::RiddenChocobo => {
                Some(WorldPlacementSlot::SmallVehicle)
            }
            WorldModel::Highwind | WorldModel::Buggy => Some(WorldPlacementSlot::LargeVehicle),
            WorldModel::Submarine => Some(WorldPlacementSlot::Submarine),
            WorldModel::DiamondWeapon | WorldModel::UltimaWeapon | WorldModel::RubyWeapon => {
                Some(WorldPlacementSlot::Weapon)
            }
            _ => None,
        };
        if let Some(slot) = slot {
            let position = WorldEntityPosition {
                model: u8::from(model),
                x: actor.position.x.round() as i32,
                y: actor.position.y.round() as i32,
                z: actor.position.z.round() as i32,
                heading: angle::to_native(actor.target_heading),
            };
            // A second vehicle of one slot, which only randomizer games own,
            // keeps its position in the extra list instead.
            snapshot
                .extra_entities
                .retain(|extra| extra.model != position.model);
            let index = slot as usize;
            if written[index] {
                snapshot.extra_entities.push(position);
            } else {
                written[index] = true;
                snapshot.entities[index] = position;
            }
        }
    }
    let controlled = simulation
        .controlled
        .as_ref()
        .and_then(|identity| simulation.actors.get(identity))
        .context("world exit has no controlled actor")?;
    let controlled_model = controlled
        .model
        .as_ref()
        .context("controlled world actor has no model")?;
    snapshot.controlled_model = if controlled_model == &WorldModel::Highwind
        && matches!(&simulation.riders, RiderState::Stacked { .. })
    {
        SavedControl::ChocoboInHighwind
    } else {
        SavedControl::Actor(*controlled_model)
    }
    .to_saved();
    snapshot.family = runtime.state.configuration.selection.family;
    if let Some((amplitudes, phase, recovery)) = terrain.and_then(WorldTerrain::bridge_snapshot) {
        snapshot.bridge_amplitudes = amplitudes;
        snapshot.bridge_phase = phase;
        snapshot.bridge_recovery = recovery;
    }
    snapshot.camera = simulation.camera.mode.to_saved();
    snapshot.navigation = navigation.to_saved();
    snapshot.yaw = if simulation.camera.mode == WorldCameraMode::Distant
        && snapshot.family != WorldMapKind::Glacier
    {
        0
    } else {
        angle::to_native(simulation.camera.current.yaw)
    };
    Ok(snapshot)
}
