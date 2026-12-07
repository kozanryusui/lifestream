//! Supplies world selection inputs and checked persistent script access.
//!
//! The engine reads a snapshot when selecting resources. The world interpreter
//! accesses contiguous persistent bytes through [`WorldAccess`]. [`FF7Memory`]
//! owns those bytes and retains the existing save representation.

use crate::FF7Memory;
pub(crate) mod selection;
pub(crate) mod snapshot;
pub(crate) mod vehicle;

use anyhow::{ensure, Context, Result};

/// Selects world script access width and address units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldAccess {
    /// Addresses a bit in the contiguous persistent bank span.
    Bit,
    /// Addresses an unsigned byte in the contiguous persistent bank span.
    Byte,
    /// Addresses a signed little-endian word at an even byte offset.
    SignedWord,
}

/// Captures the story inputs used to choose world model resources.
#[derive(Debug, Clone, Copy, Default)]
pub struct WorldStory {
    /// Unsigned story progress from persistent script memory.
    pub progress: u16,
    /// Persistent cannon relocation branch flag.
    pub cannon_relocated: bool,
    /// Persistent upgraded Highwind branch flag.
    pub highwind_upgraded: bool,
}

impl FF7Memory {
    /// Reads world persistent memory without truncating offsets to a field-bank byte.
    pub fn read_world(&self, address: u16, access: &WorldAccess) -> Result<i32> {
        let offset = if *access == WorldAccess::Bit {
            usize::from(address >> 3)
        } else {
            usize::from(address)
        };
        let bank = self
            .field_banks
            .get(offset / 256)
            .context("world persistent address exceeds 0x500 bytes")?;
        let byte = *bank
            .get(offset % 256)
            .context("world persistent byte missing")?;
        Ok(match access {
            WorldAccess::Bit => i32::from((byte >> (address & 7)) & 1),
            WorldAccess::Byte => i32::from(byte),
            WorldAccess::SignedWord => {
                ensure!(offset % 2 == 0, "world word address must be even");
                let high = *bank
                    .get(offset % 256 + 1)
                    .context("world persistent word exceeds bank")?;
                i32::from(i16::from_le_bytes([byte, high]))
            }
        })
    }

    /// Writes world persistent memory with native bit truth and integer narrowing.
    pub fn write_world(&mut self, address: u16, access: &WorldAccess, value: i32) -> Result<()> {
        let offset = if *access == WorldAccess::Bit {
            usize::from(address >> 3)
        } else {
            usize::from(address)
        };
        if *access == WorldAccess::SignedWord {
            ensure!(offset % 2 == 0, "world word address must be even");
        }
        // World scripts write the field banks; protected bytes keep their value.
        let protected = |byte: usize| {
            self.extension
                .write_guard
                .protects(offset / 256, byte % 256)
        };
        if protected(offset) || (*access == WorldAccess::SignedWord && protected(offset + 1)) {
            return Ok(());
        }
        let bank = self
            .field_banks
            .get_mut(offset / 256)
            .context("world persistent address exceeds 0x500 bytes")?;
        match access {
            WorldAccess::SignedWord => {
                let bytes = bank
                    .get_mut(offset % 256..offset % 256 + 2)
                    .context("world persistent word exceeds bank")?;
                bytes.copy_from_slice(&(value as i16).to_le_bytes());
            }
            WorldAccess::Byte | WorldAccess::Bit => {
                let byte = bank
                    .get_mut(offset % 256)
                    .context("world persistent byte missing")?;
                *byte = if *access == WorldAccess::Bit {
                    (*byte & !(1 << (address & 7))) | (u8::from(value != 0) << (address & 7))
                } else {
                    value as u8
                };
            }
        }
        Ok(())
    }

    /// Captures current world resource-selection inputs without changing memory.
    pub fn world_story(&self) -> WorldStory {
        WorldStory {
            progress: self.game_moment(),
            cannon_relocated: self.field_banks[0][0x7a] & 1 != 0,
            highwind_upgraded: self.field_banks[3][0x86] & 0x10 != 0,
        }
    }
}
