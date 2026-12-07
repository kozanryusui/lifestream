//! Owns world vehicle control, placement, and flight state.
//!
//! The world scene retains vehicle positions and rider identity. These modules
//! select model-specific movement rules while scripts retain story gates.

mod boarding;
mod dismount;
mod flight;
mod ground;
mod presentation;
mod restore;
mod saved;
pub(crate) mod submarine;

use crate::schedule::WorldFixedUpdate;
use crate::{session::WorldSimulation, WorldFrameSystems, WorldPhase};
use bevy::prelude::*;
use lifestream_vm_world::entity::EntityRef;

pub(crate) use boarding::VehicleRestoration;
pub(crate) use flight::FlightState;
pub(crate) use ground::VehicleKind;
pub(crate) use restore::restore_control;
pub(crate) use saved::SavedControl;

/// Registers submarine travel state and its fixed transition phase.
pub(super) struct WorldVehiclesPlugin;

impl Plugin for WorldVehiclesPlugin {
    /// Installs fresh travel state and orders family changes after terrain resolution.
    fn build(&self, app: &mut App) {
        app.add_systems(
            OnEnter(WorldPhase::Load),
            submarine::initialize.in_set(crate::lifecycle::WorldInitSystems::Create),
        )
        .add_systems(
            WorldFixedUpdate,
            (submarine::begin, submarine::advance, submarine::commit)
                .chain()
                .in_set(WorldFrameSystems::SubmarineTransition),
        );
    }
}

/// Describes actors retained while a vehicle has control or a script attaches them.
pub(crate) enum RiderState {
    /// No actor is retained as a vehicle rider.
    Unattached,
    /// A vehicle attachment retains its rider until restoration or dismount.
    Mounted {
        /// Logical identity of the retained rider.
        rider: EntityRef,
    },
    /// The Highwind retains a ridden chocobo that in turn retains the leader.
    Stacked {
        /// Logical identity of the retained ridden chocobo.
        chocobo: EntityRef,
        /// Logical identity of the leader retained by the chocobo.
        leader: EntityRef,
    },
}
