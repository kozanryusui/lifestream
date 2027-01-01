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
pub use state::{PendingTransition, WorldModelSpawns};

use crate::{
    chocobo::ChocoboSequence, environment::Environment, model::WorldModel,
    navigation::NavigationMode, session::WorldSimulation, terrain::WorldTerrain,
    WorldConfiguration, WorldDialog, WorldMapKind,
};

use anyhow::Result;
use lifestream_ui::dialog::DialogHost;

use bevy::prelude::*;
use lifestream_formats::world::WorldFieldDestinations;
use lifestream_state::{FF7Memory, WorldAccess, WorldSnapshot};
use lifestream_vm_world::{entity::EntityRef, WorldProgram, WorldVm};
use rand::rngs::SmallRng;
use std::sync::Arc;

/// Highwind event of the crater barrier: a flash and a sound, the way back and
/// a message, which shows the text of the barrier.
const HIGHWIND_BOUNCE_EVENT: u8 = 20;

const ULTIMATE_CRASH_FINISHED: u16 = 0x1c34;
const RUBY_UNLOCKED: u16 = 0x1c3c;
const RUBY_DEFEATED: u16 = 0x03db;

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

    /// Requests the destination of a rider or zone entrance and runs the
    /// crater barrier after an ordinary script pass.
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
        host.enter_zone_entrance()?;
        let up = host.state.crater_barrier.text.is_some()
            && host.terrain.family == WorldMapKind::Surface;
        if up != host.state.crater_barrier_shown {
            host.state.crater_barrier_shown = up;
            if up {
                self.vm.spawn_model(&WorldModel::Barrier, &mut host)?;
            } else if let Some(barrier) = host.crater_barrier_actor() {
                self.vm.release(&barrier, &mut host)?;
            }
        }
        if host.hits_crater_barrier()? {
            self.vm
                .request_model(&WorldModel::Highwind, HIGHWIND_BOUNCE_EVENT)?;
        }
        Ok(())
    }

    /// Executes an accepted script pass or exit continuation.
    ///
    /// With immediate spawning enabled, the first surface pass after Ultimate
    /// WEAPON crashes unlocks Ruby WEAPON. This also covers older saves.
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
        self.vm.tick(memory, &mut host)?;
        // A field return checks Ruby's unlock bit. Set it with the live
        // spawn so the next field visit preserves access to the fight.
        if host.state.model_spawns.immediate_ruby
            && host.terrain.family == WorldMapKind::Surface
            && memory.read_world(ULTIMATE_CRASH_FINISHED, &WorldAccess::Bit)? != 0
            && memory.read_world(RUBY_UNLOCKED, &WorldAccess::Bit)? == 0
            && memory.read_world(RUBY_DEFEATED, &WorldAccess::Bit)? == 0
        {
            self.vm.spawn_model(&WorldModel::RubyWeapon, &mut host)?;
            memory.write_world(RUBY_UNLOCKED, &WorldAccess::Bit, 1)?;
        }
        Ok(())
    }
}
