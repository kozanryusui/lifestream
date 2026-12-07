//! Advances system and model turns in an explicit logical-tick order.
//!
//! The system turn precedes collection of model turns. Removed or detached
//! allocations are skipped; models spawned during model turns wait for the next tick.

use crate::{
    entity::{context::EventPriority, EntityRef},
    host::{entity::EntityCommand, WorldHost},
    model::WorldModel,
    vm::VmPhase,
    WorldVm,
};

use anyhow::{ensure, Result};
use lifestream_formats::world::{events::key::WorldEventKey, terrain::attributes::TriangleSpecial};
use lifestream_state::FF7Memory;

/// Number of canonical meshes in the native 36 by 28 world grid.
const MESH_COUNT: u16 = 36 * 28;

impl WorldVm {
    /// Dispatches terrain events and executes system and model turns under a per-tick instruction budget.
    pub(crate) fn run_scheduler(
        &mut self,
        memory: &mut FF7Memory,
        host: &mut impl WorldHost,
    ) -> Result<()> {
        if !matches!(&self.phase, VmPhase::Exiting) {
            if let Some(contact) = host.events()?.mesh.filter(|contact| contact.eligible) {
                ensure!(contact.mesh < MESH_COUNT, "invalid resolved mesh contact");
                if let Some(event) = contact.special.event_index() {
                    if self.last_special.as_ref() != Some(&contact.special) {
                        self.last_special = Some(contact.special);
                        self.entities.selected = Some(EntityRef::System);
                        self.start_event(
                            &EntityRef::System,
                            WorldEventKey::Mesh {
                                mesh: contact.mesh,
                                event,
                            },
                            EventPriority::Urgent,
                        )?;
                    }
                    if contact.special == TriangleSpecial::MeshEvent4 {
                        if let Some(player) = self.entities.player {
                            if self.entities.get(&player)?.model != WorldModel::Submarine {
                                host.entity(&player, EntityCommand::ResetSpecialMotion)?;
                            }
                        }
                    }
                } else {
                    self.last_special = None;
                }
            }
        }
        let mut instructions = 0;
        self.execute_entity(EntityRef::System, memory, host, &mut instructions)?;
        let turns = self.entities.active.clone();
        for entity in turns {
            if self.entities.active.contains(&entity) {
                self.execute_entity(entity, memory, host, &mut instructions)?;
            }
        }
        Ok(())
    }
}
