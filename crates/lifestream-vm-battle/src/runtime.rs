//! Executes bounded battle AI invocations over session scratch and live host state.
//!
//! Battle orchestration selects scripts and refreshes actor-relative host masks
//! before calling the VM. Each invocation starts with an empty stack. Scratch
//! and party aliases persist until the VM is dropped at the end of a battle.

use crate::{
    actor::{ActorMask, ActorSlot},
    host::BattleHost,
    instruction::Instruction,
    memory::Scratch,
    operations,
    party::{PartyAliases, PartyGroup},
    program::BattleScript,
    side_effects,
    stack::Stack,
    value::Value,
};

use anyhow::{bail, Context, Result};
use std::num::NonZeroU32;

/// Supplies a script and its actor identity for an invocation.
///
/// The script borrow remains valid throughout execution.
pub struct Invocation<'script> {
    /// Program-owned instructions selected by battle orchestration.
    pub script: &'script BattleScript,
    /// AI lane whose scratch bank receives actor-local operations.
    pub actor: ActorSlot,
    /// Selected party group receiving alias writes; absent for enemy or formation scripts.
    /// The caller selects the script from this group after applying its session alias.
    pub party_group: Option<PartyGroup>,
}

/// Retains AI scratch and party group aliases for a battle session.
#[derive(Default)]
pub struct BattleVm {
    /// Actor-local bytes retained across invocation stack resets.
    scratch: Scratch,
    /// Party substitutions applied once during later group selection.
    aliases: PartyAliases,
}

impl BattleVm {
    /// Selects a party group through the session's current substitution.
    pub fn resolve_party_group(&self, group: &PartyGroup) -> Result<PartyGroup> {
        self.aliases.resolve(group)
    }

    /// Zeroes the scratch bank of `actor` before a new combatant takes its lane.
    ///
    /// Battle orchestration calls this when it replaces the actors of a lane
    /// during a session. Other lanes and the party aliases keep their values.
    pub fn reset_scratch(&mut self, actor: &ActorSlot) {
        self.scratch.reset(actor);
    }

    /// Executes a script to its end opcode and returns the instruction count.
    ///
    /// Orchestration calls this during the 30 Hz logic tick after preparing host
    /// masks. Formation invocations retain the preceding global masks. The
    /// instruction limit terminates loops with an error. Errors include source
    /// counters, retain earlier host writes, and discard the invocation stack.
    pub fn run(
        &mut self,
        invocation: &Invocation<'_>,
        host: &mut impl BattleHost,
        limit: NonZeroU32,
    ) -> Result<u32> {
        let mut stack = Stack::default();
        let mut pc = 0;
        for count in 1..=limit.get() {
            let entry = invocation
                .script
                .instructions
                .get(&pc)
                .with_context(|| format!("AI byte counter {pc:#x} has no instruction"))?;
            let mut next = entry.next;
            let ended = (|| -> Result<bool> {
                if operations::execute(&mut stack, &entry.instruction)? {
                    return Ok(false);
                }
                match &entry.instruction {
                    Instruction::Load { width, address } => {
                        let address = u32::from(*address);
                        let value = if address < 0x4000 {
                            Value::Scalar {
                                width: *width,
                                value: self.scratch.read(
                                    host,
                                    &invocation.actor,
                                    width,
                                    address,
                                )?,
                            }
                        } else {
                            let mask = ActorMask::from(0x03ff);
                            let mut values = [0; 10];
                            for actor in mask.actors() {
                                *values
                                    .get_mut(actor.index)
                                    .context("AI load lane is absent")? =
                                    self.scratch.read(host, &actor, width, address)?;
                            }
                            Value::Vector {
                                width: *width,
                                mask,
                                values,
                            }
                        };
                        stack.push(value)?;
                    }
                    Instruction::Store => {
                        let value = stack.pop()?.first_selected()?;
                        let destination = stack.pop()?;
                        let address = destination.lane_zero()?;
                        let width = destination.memory_width()?;
                        if address < 0x4000 {
                            self.scratch
                                .write(host, &invocation.actor, &width, address, value)?;
                        } else {
                            let source = stack.pop()?;
                            let mask = self.scratch.read(
                                host,
                                &invocation.actor,
                                &source.memory_width()?,
                                source.lane_zero()?,
                            )?;
                            for actor in ActorMask::from(mask as u16).actors() {
                                self.scratch.write(host, &actor, &width, address, value)?;
                            }
                        }
                    }
                    Instruction::JumpZero { target } => {
                        if stack.pop()?.first_selected()? == 0 {
                            next = usize::from(*target);
                        }
                    }
                    Instruction::JumpNotEqual { target } => {
                        let right = stack.pop()?.first_selected()?;
                        if stack.peek()?.first_selected()? != right {
                            next = usize::from(*target);
                        }
                    }
                    Instruction::Jump { target } => next = usize::from(*target),
                    Instruction::End => return Ok(true),
                    Instruction::PartyAlias => {
                        let value = stack.pop()?.lane_zero()? as u8;
                        if let Some(group) = &invocation.party_group {
                            self.aliases.set(group, value)?;
                        }
                    }
                    instruction => side_effects::execute(
                        &self.scratch,
                        &mut stack,
                        host,
                        &invocation.actor,
                        instruction,
                    )?,
                }
                Ok(false)
            })()
            .with_context(|| {
                format!(
                    "AI actor {}, entry {:#x}, counter {pc:#x}, opcode {:#04x}",
                    usize::from(&invocation.actor),
                    invocation.script.source_offset,
                    entry.opcode
                )
            })?;
            if ended {
                return Ok(count);
            }
            pc = next;
        }
        bail!(
            "AI actor {}, entry {:#x}, counter {pc:#x} exceeds {} instructions",
            usize::from(&invocation.actor),
            invocation.script.source_offset,
            limit
        )
    }
}
