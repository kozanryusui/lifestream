//! Restores world control and physical placement after script initialization.
//!
//! Saved control selects the active actor and its retained rider chain. Vehicle
//! owners restore family-specific poses before terrain settles the scene.

use super::{submarine, SavedControl, VehicleRestoration};
use crate::{session::WorldSimulation, terrain::WorldTerrain, vm::WorldRuntime, WorldArrival};
use anyhow::Result;

/// Restores selected control, vehicle attachment, and accepted scene placement.
pub(crate) fn restore_control(
    runtime: &mut WorldRuntime,
    simulation: &mut WorldSimulation,
    terrain: &WorldTerrain,
) -> Result<()> {
    let saved_control = SavedControl::from_saved(&runtime.state.saved.controlled_model)?;
    let underwater = submarine::restore_control(
        &runtime.state.configuration,
        &runtime.state.saved,
        simulation,
    )?;
    let leader_model = runtime.state.configuration.leader.model();
    // A field arrival never restores the saved controlled model; the destination's
    // script selects control. The saved byte can hold a scripted, non-boardable model
    // such as the Warship after the Junon departure.
    let field_arrival = matches!(
        runtime.state.configuration.arrival,
        WorldArrival::Field { .. }
    );
    let restoration = if underwater || field_arrival {
        VehicleRestoration::Unchanged
    } else {
        simulation.restore_saved_vehicle(&saved_control, &leader_model)?
    };
    match restoration {
        VehicleRestoration::Unchanged => {}
        VehicleRestoration::Vehicle { leader, vehicle } => {
            runtime.vm.select_player(&leader)?;
            runtime.vm.select_player(&vehicle)?;
        }
        VehicleRestoration::Stacked {
            leader,
            chocobo,
            highwind,
        } => {
            runtime.vm.select_player(&leader)?;
            runtime.vm.select_player(&chocobo)?;
            runtime.vm.select_player(&highwind)?;
        }
    }
    // Every actor placed by the first script pass starts at its scripted heading,
    // so neither display smoothing nor interpolation can show an entry turn.
    for actor in simulation.actors.values_mut() {
        actor.heading = actor.target_heading;
        actor.previous_heading = actor.target_heading;
    }
    simulation.restore_flight(terrain, runtime.state.tiny_bronco_flight);
    simulation.resolve(terrain, runtime.state.chocobo_color.as_ref());
    if underwater {
        submarine::validate_control(simulation)?;
    }
    Ok(())
}
