//! Applies scripted displacement and publishes scheduler contact feedback.
//!
//! Player input has accepted terrain contact before scripts run. Script movement
//! stages positions immediately and receives terrain acceptance afterward.

use super::Host;
use crate::coordinates;
use crate::model::WorldModel;
use crate::WorldMapKind;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_vm_world::{
    entity::EntityRef,
    host::query::{EventFeedback, MeshContact},
};

impl Host<'_> {
    /// Stages scripted X/Z displacement and independent altitude and render-offset steps.
    pub(super) fn step(&mut self, entity: &EntityRef) -> Result<()> {
        let actor = self
            .simulation
            .actors
            .get_mut(entity)
            .context("missing moving actor")?;
        let angle = actor.movement_heading;
        actor.position = coordinates::canonical(&Vec3::new(
            actor.position.x + angle.sin() * actor.speed,
            actor.position.y + actor.altitude_step,
            actor.position.z + angle.cos() * actor.speed,
        ));
        actor.render_offset -= actor.offset_step;
        Ok(())
    }

    /// Publishes accepted terrain and actor contacts for this pass.
    pub(super) fn feedback(&self) -> Result<EventFeedback> {
        let controlled = self
            .simulation
            .controlled
            .as_ref()
            .and_then(|id| self.simulation.actors.get(id));
        let mesh = controlled.and_then(|actor| {
            actor.terrain.as_ref().map(|hit| MeshContact {
                mesh: (hit.mesh.y * 36 + hit.mesh.x) as u16,
                special: hit.attributes.special,
                eligible: !actor.hidden
                    && if actor.model.as_ref() == Some(&WorldModel::Submarine) {
                        self.terrain.family == WorldMapKind::Underwater
                    } else {
                        !actor.airborne
                    },
            })
        });
        let mut contacts = Vec::new();
        for (id, actor) in &self.simulation.actors {
            let Some(contact) = actor.contact.as_ref() else {
                continue;
            };
            let other = self
                .simulation
                .actors
                .get(contact)
                .with_context(|| format!("actor {id:?} contacts removed actor {contact:?}"))?;
            if !actor.retained && !other.retained {
                contacts.push((*id, *contact));
            }
        }
        Ok(EventFeedback {
            mesh,
            contacts,
            control_enabled: self.state.control,
            confirm_held: self.state.confirm_held,
        })
    }
}
