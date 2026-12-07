//! Decodes reachable AI instructions and their bounded bytecode operands.
//!
//! The compiler supplies a script-relative byte slice and counter. Operand reads
//! use little-endian source values. Inline text scanning follows token widths so
//! parameter bytes cannot terminate a display instruction.

use crate::instruction::{Arithmetic, Boolean, Comparison, Instruction, ProgramEntry, ValueWidth};

use anyhow::{bail, Context, Result};
use binrw::BinRead;
use std::io::Cursor;

/// Decodes an instruction at a checked script-relative byte counter.
pub(super) fn instruction(bytes: &[u8], pc: usize) -> Result<ProgramEntry> {
    let source = bytes.get(pc..).context("AI counter exceeds the arena")?;
    let mut reader = Cursor::new(source);
    let opcode = u8::read(&mut reader)?;
    let instruction = match opcode {
        0x00..=0x03 => Instruction::Load {
            width: match opcode {
                0 => ValueWidth::Bit,
                1 => ValueWidth::Byte,
                2 => ValueWidth::Word,
                _ => ValueWidth::Dword,
            },
            address: u16::read_le(&mut reader)?,
        },
        0x10..=0x1f => Instruction::Immediate {
            width: opcode & 0xf,
            value: u16::read_le(&mut reader)?,
        },
        0x30..=0x36 => Instruction::Arithmetic {
            operation: match opcode {
                0x30 => Arithmetic::Add,
                0x31 => Arithmetic::Subtract,
                0x32 => Arithmetic::Multiply,
                0x33 => Arithmetic::Divide,
                0x34 => Arithmetic::Modulo,
                0x35 => Arithmetic::BitAnd,
                _ => Arithmetic::BitOr,
            },
        },
        0x37 => Instruction::BitNot,
        0x40..=0x45 => Instruction::Compare {
            operation: match opcode {
                0x40 => Comparison::Equal,
                0x41 => Comparison::NotEqual,
                0x42 => Comparison::GreaterOrEqual,
                0x43 => Comparison::LessOrEqual,
                0x44 => Comparison::Greater,
                _ => Comparison::Less,
            },
        },
        0x50..=0x52 => Instruction::Boolean {
            operation: match opcode {
                0x50 => Boolean::And,
                0x51 => Boolean::Or,
                _ => Boolean::Not,
            },
        },
        0x60 => Instruction::Literal {
            width: ValueWidth::Byte,
            value: u32::from(u8::read(&mut reader)?),
        },
        0x61 => Instruction::Literal {
            width: ValueWidth::Word,
            value: u32::from(u16::read_le(&mut reader)?),
        },
        0x62 => {
            let [a, b, c] = <[u8; 3]>::read(&mut reader)?;
            Instruction::Literal {
                width: ValueWidth::Dword,
                value: u32::from_le_bytes([a, b, c, 0]),
            }
        }
        0x70 => Instruction::JumpZero {
            target: u16::read_le(&mut reader)?,
        },
        0x71 => Instruction::JumpNotEqual {
            target: u16::read_le(&mut reader)?,
        },
        0x72 => Instruction::Jump {
            target: u16::read_le(&mut reader)?,
        },
        0x73 => Instruction::End,
        0x74 | 0x91 => Instruction::Discard,
        0x75 => Instruction::PartyAlias,
        0x80 => Instruction::NarrowMask,
        0x81 => Instruction::RandomWord,
        0x82 => Instruction::RandomMaskBit,
        0x83 => Instruction::CountMaskOrFirst,
        0x84 => Instruction::MaximumActors,
        0x85 => Instruction::MinimumActors,
        0x86 => Instruction::AttackMpCost,
        0x87 => Instruction::ActorIndexMask,
        0x90 => Instruction::Store,
        0x92 => Instruction::QueueAction,
        0x93 => {
            let mut bytes = Vec::new();
            loop {
                let byte = u8::read(&mut reader)?;
                bytes.push(byte);
                if byte == 0xff {
                    break;
                }
                if (0xea..=0xf1).contains(&byte) {
                    bytes.extend(<[u8; 2]>::read(&mut reader)?);
                }
            }
            Instruction::Text { bytes }
        }
        0x94 => Instruction::CopyActorState,
        0x95 => Instruction::TransferByte,
        0x96 => Instruction::ElementResponse,
        0xa0 => {
            let count = u8::read(&mut reader)?;
            let mut text = Vec::new();
            loop {
                match u8::read(&mut reader)? {
                    0 => break,
                    byte => text.push(byte),
                }
            }
            Instruction::DiscardArguments {
                count,
                text: Some(text),
            }
        }
        0xa1 => Instruction::DiscardArguments {
            count: 2,
            text: None,
        },
        _ => bail!("unsupported AI opcode {opcode:#04x}"),
    };
    let next = pc
        .checked_add(usize::try_from(reader.position())?)
        .context("AI counter overflow")?;
    Ok(ProgramEntry {
        opcode,
        next,
        instruction,
    })
}
