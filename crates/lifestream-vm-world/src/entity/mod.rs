//! Owns logical world entities and their script execution order.
//!
//! Stable actor identities index logical state, while an ordered vector contains
//! active entities. Detached riders retain their state without taking a script turn.

pub mod context;
mod lifecycle;

use crate::model::WorldModel;
use context::ContextState;

use anyhow::{bail, Context, Result};
use std::collections::BTreeMap;

/// Identifies the system context or a model actor for its entire lifetime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum EntityRef {
    /// Identifies the session's system context and its physical host record.
    System,
    /// Identifies an actor independently of its mutable model ID.
    Model {
        /// Monotonically assigned actor ID owned by the world VM session.
        id: u64,
    },
}

/// Owns logical state for an allocated model, including a detached rider.
#[derive(Debug, Clone)]
pub(crate) struct Entity {
    /// Logical model identity used in event keys.
    pub model: WorldModel,
    /// Whether native flag 0x10 suppresses model/global event requests.
    pub suppressed: bool,
    /// Retained attached rider, absent from active script execution.
    pub attached: Option<EntityRef>,
    /// Mutable script execution and interruption state.
    pub context: ContextState,
}

/// Owns entity lifetimes, execution order, and selection for a VM session.
#[derive(Debug, Clone)]
pub(crate) struct Registry {
    /// Logical model actors keyed by their stable session identity.
    pub entities: BTreeMap<u64, Entity>,
    /// Last assigned model actor ID, including actors since removed.
    pub next_id: u64,
    /// Active identities in script execution order, with new entities first.
    pub active: Vec<EntityRef>,
    /// Entity targeted by native operations, independent of executing context.
    pub selected: Option<EntityRef>,
    /// Player identity until replacement, removal, or explicit player selection.
    pub player: Option<EntityRef>,
}

impl Default for Registry {
    /// Starts an empty registry without creating host records.
    fn default() -> Self {
        Self {
            entities: BTreeMap::new(),
            next_id: 0,
            active: Vec::new(),
            selected: Some(EntityRef::System),
            player: None,
        }
    }
}

impl Registry {
    /// Resolves the first active entity with the requested logical model ID.
    pub(crate) fn find(&self, model: &WorldModel) -> Option<EntityRef> {
        self.active
            .iter()
            .find(|reference| {
                self.get(reference)
                    .is_ok_and(|entity| &entity.model == model)
            })
            .cloned()
    }

    /// Borrows a live model by its stable actor identity.
    pub(crate) fn get(&self, reference: &EntityRef) -> Result<&Entity> {
        let EntityRef::Model { id } = reference else {
            bail!("system has no model actor");
        };
        self.entities
            .get(id)
            .context("model actor has been removed")
    }

    /// Mutably borrows a live model by its stable actor identity.
    pub(crate) fn get_mut(&mut self, reference: &EntityRef) -> Result<&mut Entity> {
        let EntityRef::Model { id } = reference else {
            bail!("system has no model actor");
        };
        self.entities
            .get_mut(id)
            .context("model actor has been removed")
    }
}
