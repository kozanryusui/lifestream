//! Owns the world interpreter and borrows authoritative physical state for each pass.
//!
//! Initialization runs after scene resources enter the ECS. A failed first
//! pass leaves the world in its loading state.
//! Accepted battle requests record victory after the interpreter pass.

mod command;
mod entity;
mod host;
mod motion;
mod plugin;
mod presentation;
mod query;
mod state;
pub(super) mod systems;
mod transition;

pub(crate) use command::WorldVmCommands;
pub(crate) use host::Host;
pub(super) use plugin::WorldVmPlugin;
pub(crate) use state::HostState;
pub use state::{PendingTransition, WorldWithheldModels};

use crate::{
    chocobo::ChocoboSequence, environment::Environment, navigation::NavigationMode,
    session::WorldSimulation, terrain::WorldTerrain, WorldConfiguration, WorldDialog,
};

use anyhow::Result;
use lifestream_ui::dialog::DialogHost;

use bevy::prelude::*;
use lifestream_formats::world::WorldFieldDestinations;
use lifestream_state::{FF7Memory, WorldSnapshot};
use lifestream_vm_world::{entity::EntityRef, WorldProgram, WorldVm};
use rand::rngs::SmallRng;
use std::sync::Arc;

/// Retains script and host ownership while world gameplay owns the scene.
#[derive(Resource)]
pub struct WorldRuntime {
    /// Interpreter contexts and immutable program owned by this session.
    pub vm: WorldVm,
    /// Host intent retained across script passes and consumed by world phases.
    pub state: HostState,
    /// Transient owner requests awaiting the scene-entry or fixed command phase.
    pub(crate) commands: WorldVmCommands,
}

impl WorldRuntime {
    /// Creates an unticked session from the selected world program.
    pub fn new(
        program: Arc<WorldProgram>,
        configuration: WorldConfiguration,
        saved: WorldSnapshot,
        destinations: WorldFieldDestinations,
    ) -> Self {
        Self {
            vm: WorldVm::new(program),
            state: HostState::new(configuration, saved, destinations),
            commands: WorldVmCommands::default(),
        }
    }

    /// Executes initial system event 0 against installed scene resources.
    /// Success permits subsystem initialization; failure leaves loading stopped.
    pub(crate) fn initialize(
        &mut self,
        memory: &mut FF7Memory,
        simulation: &mut WorldSimulation,
        terrain: &mut WorldTerrain,
        dialog: &mut WorldDialog,
        dialogs: &mut DialogHost,
        environment: &mut Environment,
        navigation: &mut NavigationMode,
        chocobo: &mut ChocoboSequence,
        rng: &mut SmallRng,
    ) -> Result<()> {
        {
            let mut host = Host {
                simulation,
                terrain,
                dialog,
                dialogs,
                environment,
                navigation,
                chocobo,
                commands: &mut self.commands,
                state: &mut self.state,
                rng,
            };
            self.vm.initialize(&mut host)?;
        }
        self.tick(
            memory,
            simulation,
            terrain,
            dialog,
            dialogs,
            environment,
            navigation,
            chocobo,
            rng,
        )
    }

    /// Releases an entity outside script execution through the VM and its host.
    pub(crate) fn release(
        &mut self,
        entity: &EntityRef,
        simulation: &mut WorldSimulation,
        terrain: &mut WorldTerrain,
        dialog: &mut WorldDialog,
        dialogs: &mut DialogHost,
        environment: &mut Environment,
        navigation: &mut NavigationMode,
        chocobo: &mut ChocoboSequence,
        rng: &mut SmallRng,
    ) -> Result<()> {
        let mut host = Host {
            simulation,
            terrain,
            dialog,
            dialogs,
            environment,
            navigation,
            chocobo,
            commands: &mut self.commands,
            state: &mut self.state,
            rng,
        };
        self.vm.release(entity, &mut host)
    }

    /// Requests the destination of a rider or zone entrance after an ordinary
    /// script pass.
    pub(crate) fn enter_extra_entrances(
        &mut self,
        simulation: &mut WorldSimulation,
        terrain: &mut WorldTerrain,
        dialog: &mut WorldDialog,
        dialogs: &mut DialogHost,
        environment: &mut Environment,
        navigation: &mut NavigationMode,
        chocobo: &mut ChocoboSequence,
        rng: &mut SmallRng,
    ) -> Result<()> {
        let mut host = Host {
            simulation,
            terrain,
            dialog,
            dialogs,
            environment,
            navigation,
            chocobo,
            commands: &mut self.commands,
            state: &mut self.state,
            rng,
        };
        host.enter_rider_entrance()?;
        host.enter_zone_entrance()
    }

    /// Executes an accepted script pass or exit continuation.
    pub(crate) fn tick(
        &mut self,
        memory: &mut FF7Memory,
        simulation: &mut WorldSimulation,
        terrain: &mut WorldTerrain,
        dialog: &mut WorldDialog,
        dialogs: &mut DialogHost,
        environment: &mut Environment,
        navigation: &mut NavigationMode,
        chocobo: &mut ChocoboSequence,
        rng: &mut SmallRng,
    ) -> Result<()> {
        let mut host = Host {
            simulation,
            terrain,
            dialog,
            dialogs,
            environment,
            navigation,
            chocobo,
            commands: &mut self.commands,
            state: &mut self.state,
            rng,
        };
        self.vm.tick(memory, &mut host)
    }
}
