//! Applies checked world operand addressing to persistent and temporary memory.
//!
//! Persistent bytes stay with the shared memory owner. All nonzero write banks
//! alias the session's temporary bytes, including system-variable read tags.

use crate::WorldVm;

use anyhow::{bail, ensure, Context, Result};
use lifestream_state::{FF7Memory, WorldAccess};

/// Decodes assignment access widths without treating system tags as writable getters.
pub(super) fn access(tag: u16) -> Result<WorldAccess> {
    match tag & !3 {
        0x114 => Ok(WorldAccess::Bit),
        0x118 => Ok(WorldAccess::Byte),
        0x11c => Ok(WorldAccess::SignedWord),
        _ => bail!("operand tag {tag:#05x} is not a writable reference"),
    }
}

impl WorldVm {
    /// Reads a checked reference from persistent bytes or the aliased temporary bank.
    pub(super) fn read_reference(&self, memory: &FF7Memory, tag: u16, address: u16) -> Result<i32> {
        let access = access(tag)?;
        if tag & 3 == 0 {
            return memory.read_world(address, &access);
        }
        let offset = usize::from(if access == WorldAccess::Bit {
            address >> 3
        } else {
            address
        });
        let byte = *self
            .temporary
            .get(offset)
            .context("temporary address outside 64 bytes")?;
        Ok(match access {
            WorldAccess::Bit => i32::from((byte >> (address & 7)) & 1),
            WorldAccess::Byte => i32::from(byte),
            WorldAccess::SignedWord => {
                ensure!(offset % 2 == 0, "temporary word address must be even");
                let high = *self
                    .temporary
                    .get(offset + 1)
                    .context("temporary word outside 64 bytes")?;
                i32::from(i16::from_le_bytes([byte, high]))
            }
        })
    }

    /// Writes a checked reference with native bit truth and integer narrowing.
    pub(super) fn write_reference(
        &mut self,
        memory: &mut FF7Memory,
        tag: u16,
        address: u16,
        value: i32,
    ) -> Result<()> {
        let access = access(tag)?;
        if tag & 3 == 0 {
            return memory.write_world(address, &access, value);
        }
        let offset = usize::from(if access == WorldAccess::Bit {
            address >> 3
        } else {
            address
        });
        match access {
            WorldAccess::SignedWord => {
                ensure!(offset % 2 == 0, "temporary word address must be even");
                let bytes = self
                    .temporary
                    .get_mut(offset..offset + 2)
                    .context("temporary word outside 64 bytes")?;
                bytes.copy_from_slice(&(value as i16).to_le_bytes());
            }
            WorldAccess::Bit | WorldAccess::Byte => {
                let byte = self
                    .temporary
                    .get_mut(offset)
                    .context("temporary address outside 64 bytes")?;
                *byte = if access == WorldAccess::Bit {
                    (*byte & !(1 << (address & 7))) | (u8::from(value != 0) << (address & 7))
                } else {
                    value as u8
                };
            }
        }
        Ok(())
    }
}
