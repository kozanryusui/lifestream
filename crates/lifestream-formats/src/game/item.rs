//! Packed party-item values live here.
//!
//! [`ItemSlot`] owns the savemap binary representation. [`ItemInventorySlot`]
//! exposes validated inventory state to VM and engine consumers.

use super::ItemId;

use binrw::{BinRead, BinResult, BinWrite, Endian};
use serde::{Deserialize, Serialize};
use std::io::{Read, Seek, Write};

/// Maximum quantity in an item stack.
pub const ITEM_STACK_LIMIT: u8 = 99;

/// Packed item value used for empty savemap item positions.
const ITEM_EMPTY: u16 = 0xFFFF;
/// Bit mask for item identities stored in packed savemap positions.
pub const PACKED_ITEM_ID_MASK: u16 = 0x01FF;
/// Bit offset for item quantities stored in packed savemap positions.
const ITEM_COUNT_SHIFT: u16 = 9;
/// Bit mask for item quantities stored in packed savemap positions.
const ITEM_COUNT_MASK: u16 = 0x007F;

/// Occupied party-item inventory value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemStack {
    /// Unified item identity.
    pub item_id: ItemId,
    /// Stack quantity in item units `1..=99`.
    pub quantity: u8,
}

/// Typed state of a party-item inventory position.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ItemInventorySlot {
    /// Position stores the packed `0xFFFF` empty marker.
    Empty,
    /// Position stores a validated item stack.
    Occupied(ItemStack),
}

/// Decoded packed party-item position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemSlot {
    /// Item identity stored in bits `0..=8`.
    pub item_id: u16,
    /// Item quantity stored in bits `9..=15`.
    pub item_count: u8,
}

impl BinRead for ItemSlot {
    type Args<'a> = ();

    /// Reads a packed item value.
    fn read_options<R: Read + Seek>(
        reader: &mut R,
        endian: Endian,
        _args: Self::Args<'_>,
    ) -> BinResult<Self> {
        Ok(Self::from_packed(u16::read_options(reader, endian, ())?))
    }
}

impl BinWrite for ItemSlot {
    type Args<'a> = ();

    /// Writes the packed item value.
    fn write_options<W: Write + Seek>(
        &self,
        writer: &mut W,
        endian: Endian,
        _args: Self::Args<'_>,
    ) -> BinResult<()> {
        self.to_packed().write_options(writer, endian, ())
    }
}

impl Default for ItemSlot {
    fn default() -> Self {
        Self {
            item_id: PACKED_ITEM_ID_MASK,
            item_count: ITEM_COUNT_MASK as u8,
        }
    }
}

impl ItemSlot {
    /// Builds an [`ItemSlot`] from its packed representation.
    pub fn from_packed(raw: u16) -> Self {
        if raw == ITEM_EMPTY {
            return Self::default();
        }

        Self {
            item_id: raw & PACKED_ITEM_ID_MASK,
            item_count: ((raw >> ITEM_COUNT_SHIFT) & ITEM_COUNT_MASK) as u8,
        }
    }

    /// Returns the packed representation.
    pub fn to_packed(&self) -> u16 {
        if self.is_empty() {
            return ITEM_EMPTY;
        }

        let item_id = self.item_id & PACKED_ITEM_ID_MASK;
        let item_count = self.item_count.min(ITEM_COUNT_MASK as u8);
        item_id | (u16::from(item_count) << ITEM_COUNT_SHIFT)
    }

    /// Returns whether the position contains the packed empty marker.
    pub fn is_empty(&self) -> bool {
        self.item_id == PACKED_ITEM_ID_MASK && self.item_count == ITEM_COUNT_MASK as u8
    }

    /// Returns the validated inventory state.
    pub fn to_inventory_slot(&self) -> ItemInventorySlot {
        let Some(item_id) = ItemId::new(self.item_id) else {
            return ItemInventorySlot::Empty;
        };
        if self.is_empty() || self.item_count == 0 {
            return ItemInventorySlot::Empty;
        }
        ItemInventorySlot::Occupied(ItemStack {
            item_id,
            quantity: self.item_count.min(ITEM_STACK_LIMIT),
        })
    }
}
