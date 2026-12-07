//! Schedules world script initialization and accepted fixed passes.
//!
//! The first VM pass follows resource creation. Later passes run in the fixed
//! script phase while world gameplay is active.

use super::systems;
use crate::schedule::WorldFixedUpdate;
use crate::{lifecycle::WorldInitSystems, WorldFrameSystems, WorldPhase};

use bevy::prelude::*;

/// Registers world initialization and fixed script execution.
pub(crate) struct WorldVmPlugin;

impl Plugin for WorldVmPlugin {
    /// Registers the first and recurring VM passes.
    fn build(&self, app: &mut App) {
        app.add_systems(
            OnEnter(WorldPhase::Load),
            systems::initialize.in_set(WorldInitSystems::Vm),
        )
        .add_systems(
            WorldFixedUpdate,
            systems::tick
                .in_set(WorldFrameSystems::Vm)
                .run_if(in_state(WorldPhase::Ready)),
        );
    }
}
