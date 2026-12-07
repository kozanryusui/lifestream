//! Handles attachment replacement without copying physical state into the VM.
//!
//! Detached riders retain logical allocations. Replacement initializes resources
//! only when absent and deliberately does not request a model initialization event.

use crate::{
    entity::EntityRef,
    host::{entity::EntityCommand, WorldHost},
    model::WorldModel,
    WorldVm,
};

use anyhow::Result;

impl WorldVm {
    /// Retains the selected rider and selects or creates its replacement model.
    pub(crate) fn replace_entity(
        &mut self,
        selected: &EntityRef,
        model: i32,
        host: &mut impl WorldHost,
    ) -> Result<()> {
        let model = WorldModel::try_from(u8::try_from(model)?)?;
        self.entities.detach(selected)?;
        let replacement = match self.entities.find(&model) {
            Some(entity) => entity,
            None => self.entities.allocate(model, host)?,
        };
        host.entity(&replacement, EntityCommand::Attach(*selected))?;
        self.entities.get_mut(&replacement)?.attached = Some(*selected);
        self.entities.selected = Some(replacement);
        Ok(())
    }

    /// Reactivates the player's retained rider and transfers player identity.
    pub(crate) fn restore_rider(&mut self, host: &mut impl WorldHost) -> Result<()> {
        let Some(vehicle) = self.entities.player else {
            return Ok(());
        };
        let Some(rider) = self.entities.get(&vehicle)?.attached else {
            return Ok(());
        };
        self.entities.get(&rider)?;
        host.entity(&rider, EntityCommand::RestoreRider(vehicle))?;
        self.entities.activate(&rider)?;
        self.entities.get_mut(&vehicle)?.attached = None;
        self.entities.player = Some(rider);
        Ok(())
    }
}
