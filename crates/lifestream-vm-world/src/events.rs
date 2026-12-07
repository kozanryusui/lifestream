//! Arbitrates event requests and interrupt frames for world contexts.
//!
//! Requests are synchronous and rejected priorities are discarded. Missing events
//! leave interrupted execution intact; accepting an event preserves its countdown.

use crate::{
    entity::{context::EventPriority, EntityRef},
    model::WorldModel,
    vm::{CaughtChocobo, VmPhase},
    WorldVm,
};

/// Model event that a dismount of a vehicle or chocobo requests.
const DISMOUNT_EVENT: u8 = 5;

use anyhow::{ensure, Result};
use lifestream_formats::world::events::key::WorldEventKey;

impl WorldVm {
    /// Requests a system event and selects the system context even when it is absent.
    pub fn request_system(&mut self, event: u8) -> Result<bool> {
        self.entities.selected = Some(EntityRef::System);
        if event == 1 {
            ensure!(
                matches!(&self.phase, VmPhase::Running | VmPhase::Exiting),
                "cannot exit before initialization"
            );
            self.phase = VmPhase::Exiting;
        }
        self.start_event(
            &EntityRef::System,
            WorldEventKey::System { event },
            EventPriority::for_event(event),
        )
    }

    /// Requests a model event subject to selection, suppression, and priority rules.
    pub fn request_model(&mut self, model: &WorldModel, event: u8) -> Result<bool> {
        let Some(target) = self.entities.find(model) else {
            return Ok(false);
        };
        self.entities.selected = Some(target);
        if self.entities.get(&target)?.suppressed {
            return Ok(false);
        }
        // A kept wild chocobo dismounts with the ridden chocobo's script, which
        // leaves it on the map.
        let script = match (model, event, self.caught_chocobo) {
            (WorldModel::Chocobo, DISMOUNT_EVENT, CaughtChocobo::Kept) => WorldModel::RiddenChocobo,
            _ => *model,
        };
        let key = WorldEventKey::Model {
            model: u8::from(&script),
            event,
        };
        self.start_event(&target, key, EventPriority::for_event(event))
    }

    /// Starts an eligible event without duplicating or queuing rejected requests.
    pub(crate) fn start_event(
        &mut self,
        target: &EntityRef,
        key: WorldEventKey,
        priority: EventPriority,
    ) -> Result<bool> {
        let entry = self.program.entry(&key);
        let context = self.context_mut(target)?;
        let current = &context.current;
        if current.pc.is_some()
            && priority <= current.priority
            && !(priority == EventPriority::Urgent && current.priority == EventPriority::Urgent)
        {
            return Ok(false);
        }
        ensure!(
            context.interrupts.len() < 4,
            "world interrupt stack exhausted"
        );
        let Some(pc) = entry else {
            if current.pc.is_none() {
                context.current.priority = EventPriority::Base;
            }
            return Ok(false);
        };
        if current.pc.is_some() {
            context.interrupts.push(current.clone());
        }
        context.current.pc = Some(pc);
        context.current.priority = priority;
        Ok(true)
    }
}
