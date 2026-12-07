//! Records world host intent and owns scalar diagnostic state.
//!
//! Dialog completion and spatial results require console feedback. Accepted audio,
//! camera, and environment intent is printed without claiming rendered completion.

use super::{physical::Physical, spatial::SpatialAnswer};

use anyhow::{bail, ensure, Context, Result};
use lifestream_vm_world::{
    entity::EntityRef,
    host::{
        entity::{EntityCommand, SpatialQuery},
        presentation::{camera::CameraCommand, window::WindowCommand, PresentationCommand},
        query::{EventFeedback, SystemVariable},
        transition::{TransitionCommand, VehicleCommand},
        WorldHost,
    },
    model::WorldModel,
};
use std::collections::{BTreeMap, VecDeque};

/// Owns only state that the console can update without geometry or rendering.
#[derive(Debug)]
pub(super) struct InspectionHost {
    /// Physical scalar values by allocation identity, including the system context.
    pub entities: BTreeMap<EntityRef, Physical>,
    /// Explicit system feedback; later entries replace earlier values by identity.
    pub values: Vec<(SystemVariable, i32)>,
    /// User-supplied RNG bytes consumed only by lazy random reads.
    pub random: VecDeque<u8>,
    /// Explicit spatial results by query family, retained until replaced.
    pub spatial: BTreeMap<SpatialAnswer, i32>,
    /// Last supplied terrain/contact feedback, retained until replaced.
    pub events: EventFeedback,
    /// Host operations since the preceding tick report, drained by the console.
    pub log: Vec<String>,
}

impl WorldHost for InspectionHost {
    /// Allocates scalar state before model initialization instructions run.
    fn create(&mut self, entity: &EntityRef, model: Option<WorldModel>) -> Result<()> {
        ensure!(
            !self.entities.contains_key(entity),
            "duplicate host allocation"
        );
        self.entities.insert(*entity, Physical::default());
        self.log.push(format!("create {entity:?} model={model:?}"));
        Ok(())
    }

    /// Removes the host allocation synchronously with logical removal.
    fn remove(&mut self, entity: &EntityRef) -> Result<()> {
        self.entities
            .remove(entity)
            .context("removing unknown host allocation")?;
        self.log.push(format!("remove {entity:?}"));
        Ok(())
    }

    /// Applies scalar mutation before the next lazy query.
    fn entity(&mut self, entity: &EntityRef, command: EntityCommand) -> Result<()> {
        self.mutate(entity, &command)?;
        self.log.push(format!("entity {entity:?} {command:?}"));
        Ok(())
    }

    /// Records presentation intent and latches query-visible pending state.
    fn presentation(&mut self, entity: &EntityRef, command: PresentationCommand) -> Result<()> {
        match &command {
            PresentationCommand::Camera(CameraCommand::Modes { camera, minimap }) => {
                self.set(
                    SystemVariable::CameraModes,
                    i32::from(camera.to_raw() | (minimap.to_raw() << 2)),
                );
            }
            PresentationCommand::Window(WindowCommand::Message(_)) => {
                self.set(SystemVariable::DialogActive, 1);
            }
            PresentationCommand::Window(WindowCommand::Choice { .. }) => {
                self.set(SystemVariable::DialogActive, 1);
                self.set(SystemVariable::Choice, -1);
            }
            _ => {}
        }
        self.log.push(format!("intent {entity:?} {command:?}"));
        Ok(())
    }

    /// Rejects vehicle operations that require a physical scene.
    fn vehicle(
        &mut self,
        _entity: &EntityRef,
        command: VehicleCommand,
    ) -> Result<Option<EntityRef>> {
        bail!("inspector cannot simulate vehicle operation {command:?}")
    }

    /// Records handoff intent.
    fn transition(&mut self, entity: &EntityRef, command: TransitionCommand) -> Result<()> {
        match &command {
            TransitionCommand::Control(enabled) => self.events.control_enabled = *enabled,
            TransitionCommand::ChocoboStateThree
            | TransitionCommand::Encounters(_)
            | TransitionCommand::Battle(_)
            | TransitionCommand::Field(_)
            | TransitionCommand::Reinitialize(_)
            | TransitionCommand::BattleTimer(_)
            | TransitionCommand::TinyBroncoFlight(_)
            | TransitionCommand::EnableZolom => {}
            _ => bail!("inspector cannot simulate transition {command:?}"),
        }
        self.log
            .push(format!("transition intent {entity:?} {command:?}"));
        Ok(())
    }

    /// Resolves the selected entity's current scalar state or explicit feedback.
    fn system(&mut self, entity: &EntityRef, variable: SystemVariable) -> Result<i32> {
        self.query(entity, variable)
    }

    /// Consumes explicit spatial feedback without calculating geometry.
    fn spatial(&mut self, entity: &EntityRef, query: SpatialQuery) -> Result<i32> {
        let key = match query {
            SpatialQuery::ZoneDistance(_) => SpatialAnswer::ZoneDistance,
            SpatialQuery::ModelDistance(_) => SpatialAnswer::ModelDistance,
            SpatialQuery::PointDistance(_) => SpatialAnswer::PointDistance,
            SpatialQuery::ZoneHeading(_) => SpatialAnswer::ZoneHeading,
        };
        let value = self
            .spatial
            .get(&key)
            .cloned()
            .with_context(|| format!("supply spatial feedback for {key:?} before ticking"))?;
        self.log
            .push(format!("feedback {entity:?} {query:?} = {value}"));
        Ok(value)
    }

    /// Advances vertical scalar changes only when horizontal speed is zero.
    fn movement_step(&mut self, entity: &EntityRef) -> Result<()> {
        let state = self
            .entities
            .get_mut(entity)
            .context("unknown moving entity")?;
        ensure!(
            state.speed == 0,
            "inspector cannot simulate horizontal motion at speed {}",
            state.speed
        );
        state.offset = state.offset.wrapping_sub(i16::from(state.offset_step));
        state.y = state.y.wrapping_add(i32::from(state.altitude_step));
        self.log
            .push(format!("stationary movement step {entity:?}"));
        Ok(())
    }

    /// Observes contact feedback without advancing its owning phase.
    fn events(&self) -> Result<EventFeedback> {
        Ok(self.events.clone())
    }

    /// Finishes an inspection turn without running physical facing simulation.
    fn after_entity(&mut self, _entity: &EntityRef) -> Result<()> {
        // Facing operations requiring geometry fail when requested by the script.
        Ok(())
    }

    /// Spawns every model, as the vanilla game does.
    fn spawns(&self, _model: &WorldModel) -> bool {
        true
    }
}
