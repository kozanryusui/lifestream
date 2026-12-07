//! Decodes actor instructions while preserving wrapping byte program counters.
//!
//! The compiler reads the member arena through checked entry points. Instruction
//! families expose operands; runtime state chooses conditional scans,
//! stream replacement and effect waits. Raw marker searches remain byte searches.

mod control;
mod motion;
mod movement;
mod presentation;

use anyhow::{bail, Context, Result};
use binrw::BinRead;
use std::io::Cursor;

pub use control::ActorControl;
pub use motion::ActorMotion;
pub use movement::ActorMovement;
pub use presentation::{ActorPresentation, GunfireWindow};

/// Describes an actor operation selected from a byte.
#[derive(Debug, Clone)]
pub enum ActorInstruction {
    /// Selects a motion and yields the actor stream.
    PlayMotion {
        /// Motion slot from the default byte-dispatch path, checked during asset binding.
        motion: u8,
    },
    /// Supplies a typed control operation.
    Control {
        /// Operation decoded from the member's byte arena.
        operation: ActorControl,
    },
    /// Supplies a typed motion operation.
    Motion {
        /// Operation decoded from the member's byte arena.
        operation: ActorMotion,
    },
    /// Supplies a typed movement operation.
    Movement {
        /// Operation decoded from the member's byte arena.
        operation: ActorMovement,
    },
    /// Supplies a typed presentation operation.
    Presentation {
        /// Operation decoded from the member's byte arena.
        operation: ActorPresentation,
    },
}

/// Supplies an instruction and the byte counter after its fixed operands.
#[derive(Debug, Clone)]
pub struct ActorInstructionEntry {
    /// Operation decoded from the member arena.
    pub instruction: ActorInstruction,
    /// Opcode byte used for listings and alias distinctions.
    pub opcode: u8,
    /// Wrapping byte counter after the opcode and fixed operands.
    pub next_pc: u8,
}

/// Decodes an instruction with operands fetched through a wrapping byte counter.
///
/// Explicit opcode truncation returns an error. Default bytes select motions;
/// their validity depends on the actor's bound motion bank. Conditional scans
/// and the 0xfe restart-token peek run after the instruction is selected.
pub fn decode_actor_instruction(
    bytes: &[u8],
    entry: usize,
    pc: u8,
) -> Result<ActorInstructionEntry> {
    let opcode = actor_byte(bytes, entry, pc)?;
    // Opcode 0xb5 has the longest fixed body: 1 opcode byte + 11 operand bytes.
    let mut input = Vec::with_capacity(12);
    for offset in 0u8..12 {
        let address = entry
            .checked_add(usize::from(pc.wrapping_add(offset)))
            .context("actor byte address overflow")?;
        let Some(byte) = bytes.get(address) else {
            break;
        };
        input.push(*byte);
    }
    let mut reader = Cursor::new(input.as_slice());
    let instruction = match opcode {
        0x9e | 0xa2 | 0xaa | 0xb2 | 0xb3 | 0xc1 | 0xc5 | 0xc6 | 0xc7 | 0xc9 | 0xca | 0xce
        | 0xd6 | 0xda | 0xe8 | 0xeb | 0xec | 0xee | 0xf1 | 0xf2 | 0xf3 | 0xf4 | 0xf5 | 0xf8
        | 0xfe | 0xff => ActorInstruction::Control {
            operation: ActorControl::read(&mut reader)?,
        },
        0xa7 | 0xa9 | 0xb6 => ActorInstruction::Motion {
            operation: ActorMotion::read(&mut reader)?,
        },
        0x94 | 0x95 | 0x99 | 0x9a | 0xa0 | 0xa6 | 0xa8 | 0xab | 0xae | 0xaf | 0xb0 | 0xb1
        | 0xb4 | 0xba | 0xbd | 0xc4 | 0xc8 | 0xcc | 0xcf | 0xd0 | 0xd1 | 0xd4 | 0xd5 | 0xdf
        | 0xe3 | 0xe4 | 0xe5 | 0xe9 | 0xed | 0xf9 | 0xfa | 0xfb | 0xfc | 0xfd => {
            ActorInstruction::Movement {
                operation: ActorMovement::read(&mut reader)?,
            }
        }
        0x8e | 0x8f | 0x90 | 0x91 | 0x92 | 0x93 | 0x96 | 0x97 | 0x98 | 0x9b | 0x9c | 0x9d
        | 0x9f | 0xa1 | 0xa3 | 0xa4 | 0xa5 | 0xac | 0xad | 0xb5 | 0xb7 | 0xb8 | 0xb9 | 0xbc
        | 0xbe | 0xbf | 0xc2 | 0xc3 | 0xcb | 0xd7 | 0xd8 | 0xdb | 0xdc | 0xdd | 0xde | 0xe0
        | 0xe1 | 0xe2 | 0xe6 | 0xe7 | 0xea | 0xf0 | 0xf6 | 0xf7 => ActorInstruction::Presentation {
            operation: ActorPresentation::read(&mut reader)?,
        },
        motion => {
            reader.set_position(1);
            ActorInstruction::PlayMotion { motion }
        }
    };
    let consumed =
        u8::try_from(reader.position()).context("actor instruction exceeds byte counter")?;
    Ok(ActorInstructionEntry {
        instruction,
        opcode,
        next_pc: pc.wrapping_add(consumed),
    })
}

/// Reads a member-relative byte selected by a wrapping stream counter.
pub fn actor_byte(bytes: &[u8], entry: usize, pc: u8) -> Result<u8> {
    let address = entry
        .checked_add(usize::from(pc))
        .context("actor byte address overflow")?;
    bytes
        .get(address)
        .cloned()
        .with_context(|| format!("actor stream read exceeds member at {address:#x}"))
}

/// Searches raw bytes through a marker and returns the following byte counter.
///
/// The search checks at most 256 bytes and reports a missing marker on wrap.
/// Marker-looking operand bytes terminate the search, matching control flow.
pub fn scan_actor_marker(bytes: &[u8], entry: usize, start_pc: u8, marker: u8) -> Result<u8> {
    let mut pc = start_pc;
    for _ in 0..256 {
        let byte = actor_byte(bytes, entry, pc)?;
        pc = pc.wrapping_add(1);
        if byte == marker {
            return Ok(pc);
        }
    }
    bail!("actor marker {marker:#x} is absent from the wrapping byte arena")
}
