//! Applies world branches, event requests, and interrupted returns.
//!
//! A nested return resumes within the same turn. An outer return schedules its
//! continuation and yields, including the system's model-exit dispatch.

use super::Flow;
use crate::{
    entity::{context::EventPriority, EntityRef},
    host::WorldHost,
    model::WorldModel,
    opcode::Instruction,
    vm::{CaughtChocobo, VmPhase},
    WorldVm,
};

use anyhow::{bail, Context, Result};
use lifestream_formats::world::events::key::WorldEventKey;
use lifestream_state::FF7Memory;
use std::num::NonZeroU16;

/// System event that sends a caught chocobo to the farm pens; see [`WorldVm::caught_chocobo`].
const FARM_TRANSFER_EVENT: u8 = 14;

impl WorldVm {
    /// Applies a control instruction with original word-PC and priority semantics.
    pub(super) fn control(
        &mut self,
        instruction: Instruction,
        memory: &FF7Memory,
        host: &mut impl WorldHost,
    ) -> Result<Flow> {
        let executing = self.executing;
        match instruction {
            Instruction::Jump(pc) => self.context_mut(&executing)?.current.pc = NonZeroU16::new(pc),
            Instruction::JumpZero(pc) => {
                if self.pop(memory, host)? == 0 {
                    self.context_mut(&executing)?.current.pc = NonZeroU16::new(pc);
                }
            }
            Instruction::Request(event) => {
                let target = self.pop(memory, host)? as u8;
                let model = if target < 0x40 {
                    target
                } else {
                    self.model_id(
                        self.entities
                            .selected
                            .as_ref()
                            .context("event request has no selection")?,
                    )?
                };
                self.context_mut(&executing)?.last_target = model;
                if target < 0x40 {
                    if let Ok(model) = WorldModel::try_from(target) {
                        self.request_model(&model, event)?;
                    }
                } else {
                    let selected = self
                        .entities
                        .selected
                        .context("event request has no selection")?;
                    let suppressed = (selected != EntityRef::System
                        && self.entities.get(&selected)?.suppressed)
                        || (event == FARM_TRANSFER_EVENT
                            && self.caught_chocobo == CaughtChocobo::Kept);
                    if !suppressed {
                        self.start_event(
                            &selected,
                            WorldEventKey::System { event },
                            EventPriority::for_event(event),
                        )?;
                    }
                }
                return Ok(Flow::Yield);
            }
            Instruction::Return => {
                if let Some(frame) = self.context_mut(&executing)?.interrupts.pop() {
                    self.context_mut(&executing)?.current = frame;
                } else {
                    let context = self.context_mut(&executing)?;
                    context.current.pc = None;
                    context.current.priority = EventPriority::Base;
                    if !matches!(&self.phase, VmPhase::Exiting) {
                        if executing == EntityRef::System {
                            self.request_system(2)?;
                        } else {
                            let model = self.entities.get(&executing)?.model;
                            self.request_model(&model, 2)?;
                        }
                    } else if executing == EntityRef::System {
                        for target in self.entities.active.clone() {
                            let model = self.entities.get(&target)?.model;
                            self.request_model(&model, 1)?;
                        }
                    }
                    return Ok(Flow::Yield);
                }
            }
            _ => bail!("non-control instruction sent to control execution"),
        }
        Ok(Flow::Continue)
    }
}
