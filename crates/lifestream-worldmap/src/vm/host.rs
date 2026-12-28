//! Implements synchronous interpreter access to scene-owned state.
//!
//! Unsupported operations fail at the requesting instruction. The adapter never
//! reports completion for a downstream owner that has not accepted the request.

use super::{HostState, WorldVmCommands};
use crate::{
    angle, chocobo::ChocoboSequence, environment::Environment, navigation::NavigationMode,
    session::WorldSimulation, terrain::WorldTerrain, vehicles::RiderState, WorldDialog,
    WorldPhysicalEntity,
};

use crate::model::WorldModel;
use anyhow::{ensure, Context as ContextExt, Result};
use lifestream_ui::dialog::DialogHost;

use bevy::prelude::*;
use lifestream_vm_world::{
    entity::EntityRef,
    host::{
        entity::{EntityCommand, SpatialQuery},
        presentation::PresentationCommand,
        query::{EventFeedback, SystemVariable},
        transition::{TransitionCommand, VehicleCommand},
        WorldHost,
    },
};
use rand::rngs::SmallRng;

/// Borrows authoritative owners for the duration of an interpreter pass.
pub struct Host<'a> {
    /// Physical actors and camera owned by the current scene.
    pub simulation: &'a mut WorldSimulation,
    /// Current unbent terrain and story replacement stage.
    pub terrain: &'a mut WorldTerrain,
    /// Window requests and choice feedback for the current scene.
    pub dialog: &'a mut WorldDialog,
    /// Dialog slots whose phase script waits read.
    pub dialogs: &'a mut DialogHost,
    /// Evaluated world light, sky, and script zones.
    pub environment: &'a mut Environment,
    /// Script-selected navigation display mode.
    pub navigation: &'a mut NavigationMode,
    /// Script-directed chocobo route and followers.
    pub chocobo: &'a mut ChocoboSequence,
    /// Transient requests for owners that do not participate in same-pass queries.
    pub commands: &'a mut WorldVmCommands,
    /// Script-visible nonphysical state retained between passes.
    pub state: &'a mut HostState,
    /// Application generator that random script values and effect bursts draw from.
    pub rng: &'a mut SmallRng,
}

impl WorldHost for Host<'_> {
    /// Allocates host state before initialization, without rendering the system context.
    fn create(&mut self, entity: &EntityRef, model: Option<WorldModel>) -> Result<()> {
        ensure!(
            !self.simulation.actors.contains_key(entity),
            "duplicate world entity {entity:?}"
        );
        let mut actor = WorldPhysicalEntity {
            model,
            ..Default::default()
        };
        if !matches!(entity, EntityRef::System) {
            // Slots first, then the extra positions of vehicles that share a slot.
            // The leader slot can hold the model of an earlier leader.
            let saved = &self.state.saved;
            if let Some(saved) = saved
                .entities
                .iter()
                .chain(&saved.extra_entities)
                .find(|saved| {
                    model.as_ref().is_some_and(|model| {
                        saved.model == u8::from(model)
                            || model.is_leader()
                                && WorldModel::try_from(saved.model)
                                    .is_ok_and(|saved| saved.is_leader())
                    })
                })
            {
                actor.position = Vec3::new(saved.x as f32, saved.y as f32, saved.z as f32);
                actor.previous_position = actor.position;
                let heading = angle::from_native(f32::from(saved.heading));
                actor.heading = heading;
                actor.previous_heading = heading;
                actor.target_heading = heading;
                actor.movement_heading = heading;
            }
        }
        self.simulation.actors.insert(*entity, actor);
        Ok(())
    }

    /// Removes physical state and clears every scene reference to the actor.
    fn remove(&mut self, entity: &EntityRef) -> Result<()> {
        ensure!(
            self.simulation.actors.remove(entity).is_some(),
            "missing world entity {entity:?}"
        );
        if self.simulation.controlled.as_ref() == Some(entity) {
            self.simulation.controlled = None;
            self.simulation.flight = None;
        }
        // Removing either link of a stacked ride leaves the other rider attached.
        let riders = std::mem::replace(&mut self.simulation.riders, RiderState::Unattached);
        self.simulation.riders = match riders {
            RiderState::Mounted { rider } if &rider == entity => RiderState::Unattached,
            RiderState::Stacked { chocobo, leader } if &chocobo == entity => {
                RiderState::Mounted { rider: leader }
            }
            RiderState::Stacked { chocobo, leader } if &leader == entity => {
                RiderState::Mounted { rider: chocobo }
            }
            remaining => remaining,
        };
        if self
            .simulation
            .completed_vehicle_dismount
            .as_ref()
            .is_some_and(|(_, rider)| rider == entity)
        {
            self.simulation.completed_vehicle_dismount = None;
        }
        for actor in self.simulation.actors.values_mut() {
            if actor.contact.as_ref() == Some(entity) {
                actor.contact = None;
            }
        }
        Ok(())
    }

    /// Applies physical mutations before later instructions consume their results.
    fn entity(&mut self, entity: &EntityRef, command: EntityCommand) -> Result<()> {
        self.mutate(entity, command)
    }

    /// Applies synchronous presentation intent, rejecting missing downstream consumers.
    fn presentation(&mut self, entity: &EntityRef, command: PresentationCommand) -> Result<()> {
        self.present(entity, command)
    }

    /// Applies a vehicle operation before the next script instruction.
    fn vehicle(
        &mut self,
        entity: &EntityRef,
        command: VehicleCommand,
    ) -> Result<Option<EntityRef>> {
        self.apply_vehicle(entity, command)
    }

    /// Applies accepted transitions and latches battle requests for the encounter owner.
    fn transition(&mut self, entity: &EntityRef, command: TransitionCommand) -> Result<()> {
        self.apply_transition(entity, command)
    }

    /// Reads selected physical or session state at operand consumption.
    fn system(&mut self, entity: &EntityRef, variable: SystemVariable) -> Result<i32> {
        self.read(entity, variable)
    }

    /// Evaluates distances and headings against checked current physical targets.
    fn spatial(&mut self, entity: &EntityRef, query: SpatialQuery) -> Result<i32> {
        self.distance(entity, query)
    }

    /// Applies native scripted displacement before the instruction resumes.
    fn movement_step(&mut self, entity: &EntityRef) -> Result<()> {
        self.step(entity)
    }

    /// Exposes entrance or resolved terrain and current retained entity contacts.
    fn events(&self) -> Result<EventFeedback> {
        self.feedback()
    }

    /// Turns this actor once before the scheduler considers its contact events.
    fn after_entity(&mut self, entity: &EntityRef) -> Result<()> {
        self.simulation
            .actors
            .get_mut(entity)
            .context("missing post-script actor")?
            .turn();
        Ok(())
    }

    /// Holds back the models of [`crate::WorldWithheldModels`].
    fn spawns(&self, model: &WorldModel) -> bool {
        !self.state.withheld_models.models.contains(model)
    }
}
