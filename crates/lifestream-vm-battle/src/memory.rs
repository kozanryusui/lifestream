//! Resolves AI bit addresses into bounded scratch and host-owned memory access.
//!
//! The VM owns 0x80 scratch bytes per actor. The host owns global and combat
//! values. Global addresses that overlap actor status resolve to the same host
//! status access, so writes remain visible through either address window.

use crate::{actor::ActorSlot, host::BattleHost, instruction::ValueWidth};

use anyhow::{ensure, Context, Result};
use std::ops::Range;

/// Selects an aligned source memory access within an owner's byte representation.
///
/// Hosts translate these accesses to combat fields. Byte offsets and bit indices
/// describe script-visible units. [`MemoryAccess::read`] and
/// [`MemoryAccess::write`] provide bounded access for byte-backed owners.
#[derive(Debug, Clone)]
pub enum MemoryAccess {
    /// Selects a bit within a byte.
    Bit {
        /// Owner-relative byte index.
        byte: usize,
        /// Bit index within zero through seven.
        bit: u8,
    },
    /// Selects an unsigned byte.
    Byte {
        /// Owner-relative byte index.
        byte: usize,
    },
    /// Selects a little-endian 16-bit word.
    Word {
        /// Owner-relative byte index, aligned to two bytes by address resolution.
        byte: usize,
    },
    /// Selects a little-endian 32-bit word.
    Dword {
        /// Owner-relative byte index, aligned to four bytes by address resolution.
        byte: usize,
    },
}

impl MemoryAccess {
    /// Resolves an owner-relative bit address using the alignment of [`ValueWidth`].
    ///
    /// Owner bounds are checked when the access is read or written.
    pub fn from_bit_address(address: u32, width: &ValueWidth) -> Self {
        let address = address as usize;
        match width {
            ValueWidth::Bit => Self::Bit {
                byte: address / 8,
                bit: (address & 7) as u8,
            },
            ValueWidth::Byte => Self::Byte { byte: address / 8 },
            ValueWidth::Word => Self::Word {
                byte: (address / 16) * 2,
            },
            ValueWidth::Dword => Self::Dword {
                byte: (address / 32) * 4,
            },
        }
    }

    /// Returns the byte interval touched within the owner's representation.
    fn extent(&self) -> Result<Range<usize>> {
        let (start, count) = match self {
            Self::Bit { byte, bit } => {
                ensure!(*bit < 8, "AI bit index exceeds byte");
                (*byte, 1)
            }
            Self::Byte { byte } => (*byte, 1),
            Self::Word { byte } => (*byte, 2),
            Self::Dword { byte } => (*byte, 4),
        };
        Ok(start
            ..start
                .checked_add(count)
                .context("AI memory extent overflow")?)
    }

    /// Reads unsigned bits from bounded owner bytes.
    pub fn read(&self, bytes: &[u8]) -> Result<u32> {
        let selected = bytes
            .get(self.extent()?)
            .context("AI memory read exceeds owner")?;
        let mut result = 0u32;
        for (index, byte) in selected.iter().enumerate() {
            result |= u32::from(*byte) << (index * 8);
        }
        Ok(match self {
            Self::Bit { bit, .. } => (result >> bit) & 1,
            _ => result,
        })
    }

    /// Writes a truncated unsigned value while preserving unrelated owner bits.
    pub fn write(&self, bytes: &mut [u8], value: u32) -> Result<()> {
        let selected = bytes
            .get_mut(self.extent()?)
            .context("AI memory write exceeds owner")?;
        match self {
            Self::Bit { bit, .. } => {
                let byte = selected.first_mut().context("AI bit access has no byte")?;
                let mask = 1u8 << bit;
                *byte = (*byte & !mask) | if value != 0 { mask } else { 0 };
            }
            _ => {
                for (index, byte) in selected.iter_mut().enumerate() {
                    *byte = (value >> (index * 8)) as u8;
                }
            }
        }
        Ok(())
    }
}

/// Owns actor-local scratch bytes for the lifetime of a battle session.
pub(crate) struct Scratch {
    /// Lane-indexed scratch banks, initialized to zero and retained across scripts.
    actors: [[u8; 0x80]; 10],
}

impl Default for Scratch {
    /// Initializes scratch banks for a new battle session.
    fn default() -> Self {
        Self {
            actors: [[0; 0x80]; 10],
        }
    }
}

/// Selects the owner of a resolved AI memory access.
enum Region {
    /// Selects current actor scratch.
    Scratch,
    /// Selects the host's sixty global bytes.
    Global,
    /// Selects the host's 0x68-byte combat representation for an actor.
    Status {
        /// Actor whose live combat values supply the access.
        actor: ActorSlot,
    },
}

/// Resolves an absolute VM bit address to an owner and aligned access.
fn resolve(actor: &ActorSlot, width: &ValueWidth, address: u32) -> Result<(Region, MemoryAccess)> {
    let (region, offset, length) = if address < 0x2000 {
        (Region::Scratch, address, 0x80)
    } else if address < 0x21e0 {
        (Region::Global, address - 0x2000, 0x3c)
    } else if address < 0x4000 {
        let offset = address - 0x21e0;
        let status_actor = ActorSlot::try_from((offset / (0x68 * 8)) as usize)?;
        (
            Region::Status {
                actor: status_actor,
            },
            offset % (0x68 * 8),
            0x68,
        )
    } else {
        (Region::Status { actor: *actor }, address - 0x4000, 0x68)
    };
    let access = MemoryAccess::from_bit_address(offset, width);
    ensure!(
        access.extent()?.end <= length,
        "AI address {address:#x} exceeds memory owner"
    );
    Ok((region, access))
}

impl Scratch {
    /// Zeroes the scratch bank of `actor`, as a new battle session does.
    pub(crate) fn reset(&mut self, actor: &ActorSlot) {
        if let Some(bank) = self.actors.get_mut(actor.index) {
            *bank = [0; 0x80];
        }
    }

    /// Reads scratch or synchronous host state for the selected actor.
    pub(crate) fn read(
        &self,
        host: &mut impl BattleHost,
        actor: &ActorSlot,
        width: &ValueWidth,
        address: u32,
    ) -> Result<u32> {
        let (region, access) = resolve(actor, width, address)?;
        match region {
            Region::Scratch => access.read(
                self.actors
                    .get(actor.index)
                    .context("AI scratch actor is absent")?,
            ),
            Region::Global => host.read_global(&access),
            Region::Status { actor } => host.read_status(&actor, &access),
        }
    }

    /// Writes scratch or host state before the next instruction executes.
    pub(crate) fn write(
        &mut self,
        host: &mut impl BattleHost,
        actor: &ActorSlot,
        width: &ValueWidth,
        address: u32,
        value: u32,
    ) -> Result<()> {
        let (region, access) = resolve(actor, width, address)?;
        match region {
            Region::Scratch => access.write(
                self.actors
                    .get_mut(actor.index)
                    .context("AI scratch actor is absent")?,
                value,
            ),
            Region::Global => host.write_global(&access, value),
            Region::Status { actor } => host.write_status(&actor, &access, value),
        }
    }
}
