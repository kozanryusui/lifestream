//! Steps typed instructions until their control flow yields.
//!
//! The executing context advances before dispatch. Immediate host mutations remain
//! observable within this turn; waits rewind their explicitly specified context.

mod control;
mod native;
mod wait;

use crate::{
    entity::EntityRef,
    expression::Value,
    host::WorldHost,
    model::WorldModel,
    opcode::{native::table, Instruction},
    vm::VmPhase,
    WorldVm,
};

use anyhow::{ensure, Context, Result};
use lifestream_state::FF7Memory;
use std::num::NonZeroU16;

/// Maximum instructions a logical tick executes before faulting its script session.
const INSTRUCTION_BUDGET: usize = 100_000;

/// Describes whether the current script turn continues after an instruction.
pub(crate) enum Flow {
    /// Executes the next instruction in this turn.
    Continue,
    /// Returns to the scheduler without advancing another movement step.
    Yield,
}

impl WorldVm {
    /// Executes a context and then dispatches its eligible contact request.
    pub(crate) fn execute_entity(
        &mut self,
        entity: EntityRef,
        memory: &mut FF7Memory,
        host: &mut impl WorldHost,
        instructions: &mut usize,
    ) -> Result<()> {
        self.executing = entity;
        self.entities.selected = Some(entity);
        let mut movement_consumed = false;
        loop {
            if entity != EntityRef::System && !self.entities.active.contains(&entity) {
                break;
            }
            let Some(pc) = self.context(&entity)?.current.pc else {
                break;
            };
            let pc = pc.get();
            ensure!(
                *instructions < INSTRUCTION_BUDGET,
                "instruction budget exhausted at {entity:?} PC {pc:#06x}"
            );
            let decoded = self
                .program
                .instructions
                .get(&pc)
                .with_context(|| format!("invalid execution PC {pc:#06x}"))?
                .clone();
            *instructions += 1;
            self.context_mut(&entity)?.current.pc = Some(
                NonZeroU16::new(decoded.next)
                    .context("decoded instruction has zero fallthrough")?,
            );
            let flow = (|| match decoded.instruction {
                Instruction::Reset => {
                    self.stack.values.clear();
                    Ok(Flow::Continue)
                }
                Instruction::Push { tag, payload } => {
                    self.stack.push(Value::Operand { tag, payload })?;
                    Ok(Flow::Continue)
                }
                Instruction::Operator(operator) => {
                    self.evaluate(&operator, memory, host)?;
                    Ok(Flow::Continue)
                }
                Instruction::Native(command) => self.native(
                    command,
                    table::arity(decoded.opcode),
                    memory,
                    host,
                    &mut movement_consumed,
                ),
                Instruction::NoOp(_) => Ok(Flow::Continue),
                instruction => self.control(instruction, memory, host),
            })()
            .with_context(|| {
                format!(
                    "executing {entity:?} PC {pc:#06x} opcode {:#05x}",
                    decoded.opcode
                )
            })?;
            if matches!(flow, Flow::Yield) {
                break;
            }
        }
        if entity != EntityRef::System && !self.entities.active.contains(&entity) {
            return Ok(());
        }
        host.after_entity(&entity)?;
        if !matches!(&self.phase, VmPhase::Exiting) {
            let feedback = host.events()?;
            if feedback.control_enabled {
                if let Some((_, target)) = feedback
                    .contacts
                    .iter()
                    .find(|(source, _)| source == &entity)
                {
                    let model = WorldModel::try_from(self.model_id(target)?)?;
                    self.request_model(&model, 3 + u8::from(feedback.confirm_held))?;
                }
            }
        }
        Ok(())
    }
}
