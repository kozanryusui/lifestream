//! Dispatches host-dependent AI utility operations and output requests.
//!
//! Invocation execution supplies its stack and actor. This module latches
//! action selection and text words before handing requests to the host.
//! Persistent transfers stay inside the five field banks.

use crate::{
    actor::{ActorMask, ActorSlot},
    host::{ActionRequest, BattleHost, TextRequest},
    instruction::{Instruction, ValueWidth},
    memory::{MemoryAccess, Scratch},
    stack::Stack,
    value::Value,
};

use anyhow::{bail, ensure, Context, Result};

/// Executes a host-dependent instruction after stack and control-flow dispatch.
pub(crate) fn execute(
    scratch: &Scratch,
    stack: &mut Stack,
    host: &mut impl BattleHost,
    actor: &ActorSlot,
    instruction: &Instruction,
) -> Result<()> {
    match instruction {
        Instruction::RandomWord => stack.push(Value::Scalar {
            width: ValueWidth::Word,
            value: u32::from(host.random_word()?),
        })?,
        Instruction::RandomMaskBit => {
            let mask = stack.pop()?.lane_zero()? as u16;
            let count = mask.count_ones();
            let mut result = 0;
            if count != 0 {
                let ordinal = u32::from(host.random_byte()?) % count;
                let mut selected = 0;
                for index in 0..16 {
                    let bit = 1u16 << index;
                    if mask & bit != 0 {
                        if selected == ordinal {
                            result = u32::from(bit);
                            break;
                        }
                        selected += 1;
                    }
                }
            }
            stack.push(Value::Scalar {
                width: ValueWidth::Word,
                value: result,
            })?;
        }
        Instruction::AttackMpCost => {
            let attack = stack.pop()?.lane_zero()? as u16;
            stack.push(Value::Scalar {
                width: ValueWidth::Word,
                value: u32::from(host.attack_mp_cost(attack)?),
            })?;
        }
        Instruction::QueueAction => {
            let attack = stack.pop()?.lane_zero()? as u16;
            let command = stack.pop()?.lane_zero()? as u16;
            let source = scratch.read(host, actor, &ValueWidth::Word, 0x2060)? as u16;
            let source = ActorMask::from(source)
                .actors()
                .next()
                .context("AI action has no source actor")?;
            let targets =
                ActorMask::from(scratch.read(host, actor, &ValueWidth::Word, 0x2070)? as u16);
            host.queue_action(ActionRequest {
                actor: source,
                targets,
                command,
                attack,
            })?;
        }
        Instruction::Text { bytes } => {
            let mut bytes = bytes.clone();
            let mut cursor = 0usize;
            let mut parameter_address = 0x21a0u32;
            loop {
                let token = *bytes.get(cursor).context("AI text has no terminator")?;
                cursor += 1;
                if token == 0xff {
                    break;
                }
                if (0xea..=0xf1).contains(&token) {
                    let end = cursor
                        .checked_add(2)
                        .context("AI text parameter extent overflow")?;
                    let parameter = bytes
                        .get_mut(cursor..end)
                        .context("AI text parameter is truncated")?;
                    if parameter.iter().all(|byte| *byte == 0xff) {
                        let value =
                            scratch.read(host, actor, &ValueWidth::Word, parameter_address)? as u16;
                        parameter.copy_from_slice(&value.to_be_bytes());
                        parameter_address = parameter_address
                            .checked_add(0x10)
                            .context("AI text parameter address overflow")?;
                    }
                    cursor = end;
                } else if token == 0xf9 {
                    // The formatter consumes a payload byte after this text token.
                    bytes
                        .get(cursor)
                        .context("AI text token 0xf9 has no payload")?;
                    cursor += 1;
                }
            }
            host.display_text(TextRequest {
                actor: *actor,
                bytes,
            })?;
        }
        Instruction::CopyActorState => {
            let sources = ActorMask::from(stack.pop()?.lane_zero()? as u16);
            let destinations = ActorMask::from(stack.pop()?.lane_zero()? as u16);
            for source in sources.actors() {
                for destination in destinations.actors() {
                    host.copy_actor_state(&destination, &source)?;
                }
            }
        }
        Instruction::TransferByte => {
            let index = stack.pop()?.lane_zero()? as usize;
            let mode = stack.pop()?.lane_zero()?;
            match mode {
                0 => {
                    ensure!(
                        index < 0x500,
                        "AI persistent byte index {index:#x} exceeds field banks"
                    );
                    let value = host.read_persistent_byte(index)?;
                    host.write_global(&MemoryAccess::Byte { byte: 2 }, u32::from(value))?;
                }
                1 => {
                    ensure!(
                        index < 0x500,
                        "AI persistent byte index {index:#x} exceeds field banks"
                    );
                    let value = host.read_global(&MemoryAccess::Byte { byte: 2 })? as u8;
                    host.write_persistent_byte(index, value)?;
                }
                _ => {}
            }
        }
        Instruction::ElementResponse => {
            let elements = stack.pop()?.lane_zero()? as u16;
            let actors = ActorMask::from(stack.pop()?.lane_zero()? as u16);
            host.element_response(&actors, elements)?;
        }
        _ => bail!("AI instruction reached incompatible host dispatch"),
    }
    Ok(())
}
