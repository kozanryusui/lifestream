//! Coordinates entity lifetimes with synchronous host record ownership.
//!
//! Detachment removes an entity from script execution while retaining its state.
//! Removal clears logical state and leaves issued actor identities unavailable.

use super::{context::ContextState, Entity, EntityRef, Registry};
use crate::host::WorldHost;
use crate::model::WorldModel;

use anyhow::{bail, Context, Result};

impl Registry {
    /// Assigns a fresh actor identity after the host accepts physical creation.
    pub(crate) fn allocate(
        &mut self,
        model: WorldModel,
        host: &mut impl WorldHost,
    ) -> Result<EntityRef> {
        let id = self
            .next_id
            .checked_add(1)
            .context("world actor identity exhausted")?;
        let reference = EntityRef::Model { id };
        host.create(&reference, Some(model))?;
        self.next_id = id;
        self.entities.insert(
            id,
            Entity {
                model,
                suppressed: false,
                attached: None,
                context: ContextState::default(),
            },
        );
        self.active.insert(0, reference);
        self.selected = Some(reference);
        Ok(reference)
    }

    /// Detaches an entity from active execution and clears selection relationships.
    pub(crate) fn detach(&mut self, reference: &EntityRef) -> Result<()> {
        self.get(reference)?;
        self.active.retain(|active| active != reference);
        for entity in self.entities.values_mut() {
            if entity.attached.as_ref() == Some(reference) {
                entity.attached = None;
            }
        }
        if self.selected.as_ref() == Some(reference) {
            self.selected = None;
        }
        if self.player.as_ref() == Some(reference) {
            self.player = None;
        }
        Ok(())
    }

    /// Removes physical and logical state after validating the allocation lifetime.
    pub(crate) fn release(
        &mut self,
        reference: &EntityRef,
        host: &mut impl WorldHost,
    ) -> Result<()> {
        self.get(reference)?;
        host.remove(reference)?;
        self.detach(reference)?;
        let EntityRef::Model { id } = reference else {
            bail!("cannot release system context");
        };
        self.entities.remove(id);
        Ok(())
    }

    /// Restores a retained rider to the front of the execution order without duplication.
    pub(crate) fn activate(&mut self, reference: &EntityRef) -> Result<()> {
        self.get(reference)?;
        self.active.retain(|active| active != reference);
        self.active.insert(0, *reference);
        Ok(())
    }
}
