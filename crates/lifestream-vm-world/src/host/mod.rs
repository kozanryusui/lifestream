//! Defines synchronous world operations and explicit asynchronous feedback.
//!
//! Hosts own physical state and operation completion. Mutations must be observable
//! before the next instruction; a request's acceptance never implies completion.

pub mod entity;
pub mod presentation;
pub mod query;
pub mod transition;

use crate::entity::EntityRef;
use crate::model::WorldModel;
use entity::{EntityCommand, SpatialQuery};
use presentation::PresentationCommand;
use query::{EventFeedback, SystemVariable};
use transition::{TransitionCommand, VehicleCommand};

use anyhow::Result;

/// Supplies physical state and accepts typed native operations during VM execution.
///
/// Implementations must reject unsupported operations. The same host session must
/// serve every tick until reset; terminal physical state is published at its owning
/// world phase, never from a render interpolation pass.
pub trait WorldHost {
    /// Creates physical state synchronously for a newly allocated logical entity.
    fn create(&mut self, entity: &EntityRef, model: Option<WorldModel>) -> Result<()>;
    /// Removes physical state and invalidates outstanding operations for that entity.
    fn remove(&mut self, entity: &EntityRef) -> Result<()>;
    /// Applies an entity mutation before subsequent instruction queries.
    fn entity(&mut self, entity: &EntityRef, command: EntityCommand) -> Result<()>;
    /// Accepts presentation intent and latches pending state synchronously.
    fn presentation(&mut self, entity: &EntityRef, command: PresentationCommand) -> Result<()>;
    /// Applies vehicle interaction and reports an accepted player control change.
    fn vehicle(&mut self, entity: &EntityRef, command: VehicleCommand)
        -> Result<Option<EntityRef>>;
    /// Accepts a control or module request before the next instruction.
    fn transition(&mut self, entity: &EntityRef, command: TransitionCommand) -> Result<()>;
    /// Reads a lazy system value against the current selection.
    fn system(&mut self, entity: &EntityRef, variable: SystemVariable) -> Result<i32>;
    /// Evaluates a native spatial query with documented integer units.
    fn spatial(&mut self, entity: &EntityRef, query: SpatialQuery) -> Result<i32>;
    /// Applies a scripted movement step using the selected entity's current parameters.
    fn movement_step(&mut self, entity: &EntityRef) -> Result<()>;
    /// Reports event inputs resolved by the preceding physical simulation phase.
    fn events(&self) -> Result<EventFeedback>;
    /// Runs post-script facing work before the entity's contact event is considered.
    fn after_entity(&mut self, entity: &EntityRef) -> Result<()>;
    /// Returns whether a model spawn of the scripts creates the model; a held
    /// model spawns nothing and leaves the selection unchanged.
    fn spawns(&self, model: &WorldModel) -> bool;
}
