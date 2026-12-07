//! PC save containers retain fifteen raw game-state slots.
//!
//! This module validates the container size and signature. Slot checksums are
//! reported separately so damaged or empty slots remain available for inspection.
//! Memory owns interpretation of each slot's game state.

use crate::Parsable;

use anyhow::{ensure, Result};
use binrw::{BinRead, BinReaderExt, BinWrite};
use std::{
    array,
    io::{Read, Seek, SeekFrom},
};

/// Number of game-state bytes in a PC save slot, including its checksum.
pub const PC_SAVE_SLOT_SIZE: usize = 0x10F4;
/// Number of slots in a PC save container.
pub const PC_SAVE_SLOT_COUNT: usize = 15;
/// Expected PC save container length in bytes.
pub const PC_SAVE_SIZE: usize = 9 + PC_SAVE_SLOT_COUNT * PC_SAVE_SLOT_SIZE;

/// Retains the PC container header and every slot, including unoccupied data.
#[derive(Debug, Clone, PartialEq, Eq, BinRead, BinWrite)]
#[brw(little, magic = 0x06277371u32)]
pub struct PcSave {
    /// Save menu position that the file restores.
    #[br(map = |raw: u8| SaveSelection { first: raw >> 4, row: raw & 0x0f })]
    #[bw(map = |selection: &SaveSelection| (selection.first << 4) | (selection.row & 0x0f))]
    pub selection: SaveSelection,
    /// Slots that hold a game state.
    pub occupied_slots: SlotOccupancy,
    /// Game-state records in file order, retained even when occupancy is clear.
    pub slots: [PcSaveSlot; PC_SAVE_SLOT_COUNT],
}

/// Selects the save menu position: the first listed slot and the visible row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaveSelection {
    /// First slot listed on screen, from zero through 15.
    pub first: u8,
    /// Visible row of the cursor, from zero through 15.
    pub row: u8,
}

/// Lists the occupied slots of a PC save container.
///
/// The file stores one bit per slot in a word; the other bits are kept for writing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, BinRead, BinWrite)]
pub struct SlotOccupancy {
    /// Occupancy word as stored.
    word: u32,
}

impl SlotOccupancy {
    /// Reports whether slot `index` holds a game state.
    pub fn contains(&self, index: usize) -> bool {
        u32::try_from(index).is_ok_and(|bit| bit < 32 && self.word & (1 << bit) != 0)
    }

    /// Marks slot `index` as occupied; indices past the word are ignored.
    pub fn insert(&mut self, index: usize) {
        if let Some(bit) = u32::try_from(index).ok().filter(|bit| *bit < 32) {
            self.word |= 1 << bit;
        }
    }

    /// Reports whether no slot is occupied.
    pub fn is_empty(&self) -> bool {
        self.word == 0
    }
}

/// Retains game-state bytes without interpreting unknown fields.
#[derive(Debug, Clone, PartialEq, Eq, BinRead, BinWrite)]
pub struct PcSaveSlot {
    /// Original slot bytes, including the four-byte checksum field.
    pub bytes: [u8; PC_SAVE_SLOT_SIZE],
}

impl Default for PcSave {
    /// Creates an empty container with zeroed unoccupied slots and selection.
    fn default() -> Self {
        Self {
            selection: SaveSelection { first: 0, row: 0 },
            occupied_slots: SlotOccupancy::default(),
            slots: array::from_fn(|_| PcSaveSlot {
                bytes: [0; PC_SAVE_SLOT_SIZE],
            }),
        }
    }
}

impl PcSaveSlot {
    /// Reports whether the stored low sixteen checksum bits match the payload.
    pub fn checksum_matches(&self) -> bool {
        let stored = u16::from_le_bytes([self.bytes[0], self.bytes[1]]);
        stored == self.payload_checksum()
    }

    /// Calculates the complemented sixteen-bit checksum over the payload.
    pub fn payload_checksum(&self) -> u16 {
        let mut crc = 0xFFFFu16;
        for byte in &self.bytes[4..] {
            crc ^= u16::from(*byte) << 8;
            for _ in 0..8 {
                crc = if crc & 0x8000 != 0 {
                    (crc << 1) ^ 0x1021
                } else {
                    crc << 1
                };
            }
        }
        !crc
    }
}

impl Parsable for PcSave {
    /// Recognizes the PC save extension without case sensitivity.
    fn is_supported_file_extension(ext: &str) -> bool {
        ext.eq_ignore_ascii_case("ff7")
    }

    /// Reads a container after validating the remaining byte length and magic.
    fn from_reader<R: Read + Seek>(reader: &mut R) -> Result<Self> {
        let start = reader.stream_position()?;
        let end = reader.seek(SeekFrom::End(0))?;
        ensure!(
            end.saturating_sub(start) == PC_SAVE_SIZE as u64,
            "invalid PC save length"
        );
        reader.seek(SeekFrom::Start(start))?;
        Ok(reader.read_le()?)
    }
}
