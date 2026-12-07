//! Decodes instructions from validated resource words.
//!
//! The format parser supplies word values and addresses. Native defaults remain
//! explicit no-ops while unsupported expression operators produce diagnostics.

use crate::opcode::{native::NativeOpcode, operator::Operator, DecodedInstruction, Instruction};

use anyhow::{Context, Result};

/// Reads an instruction and its encoded operands at an absolute word PC.
pub(super) fn instruction(words: &[u16], pc: u16) -> Result<DecodedInstruction> {
    let mut source = words
        .get(usize::from(pc)..)
        .context("instruction outside word arena")?
        .iter();
    let opcode = *source.next().context("missing opcode")?;
    let instruction = match opcode {
        0..=0xff => Instruction::Operator(Operator::decode(opcode)?),
        0x100 => Instruction::Reset,
        0x101..=0x1ff => Instruction::Push {
            tag: opcode,
            payload: *source.next().context("missing operand payload")?,
        },
        0x200 => Instruction::Jump(*source.next().context("missing jump target")?),
        0x201 => Instruction::JumpZero(*source.next().context("missing branch target")?),
        0x203 => Instruction::Return,
        0x202 | 0x204..=0x2ff => Instruction::Request(opcode.wrapping_sub(0x204) as u8),
        _ => match NativeOpcode::decode(opcode) {
            Some(command) => Instruction::Native(command),
            None => Instruction::NoOp(opcode),
        },
    };
    Ok(DecodedInstruction {
        opcode,
        next: u16::try_from(words.len() - source.len())?,
        instruction,
    })
}
