//! Compressed KERNEL.BIN section framing.
//!
//! This module decodes section headers and compressed payloads. Archive
//! assembly and required-section validation stay in [`super::parser`].

use crate::common::compression::decompress_gzip;

use anyhow::Result;
use binrw::{binread, BinRead};

/// Stores a compressed KERNEL.BIN section packet.
#[binread]
#[derive(Debug)]
pub(super) struct CompressedKernelSection {
    /// Compressed payload length in bytes.
    #[br(temp)]
    length_compressed: u16,
    /// Expected decompressed payload length in bytes.
    length_uncompressed: u16,
    /// Semantic section identity.
    pub(super) section_type: KernelSectionType,
    /// Gzip-compressed section payload.
    #[br(count = length_compressed)]
    data: Vec<u8>,
}

impl CompressedKernelSection {
    /// Decompresses the section and validates its expected byte count.
    pub(super) fn decompress(&self) -> Result<Vec<u8>> {
        decompress_gzip(&self.data, usize::from(self.length_uncompressed))
    }
}

/// Identifies KERNEL.BIN section packets.
#[derive(BinRead, Debug, PartialEq, Eq)]
#[br(repr = u16)]
pub(super) enum KernelSectionType {
    /// Type 0: battle command definitions.
    Command = 0,
    /// Type 1: attack and ability definitions.
    Attack,
    /// Type 2: character base stats and growth data.
    Character,
    /// Type 3: initial game-state values.
    Init,
    /// Type 4: item definitions.
    Item,
    /// Type 5: weapon definitions.
    Weapon,
    /// Type 6: armor definitions.
    Armor,
    /// Type 7: accessory definitions.
    Accessory,
    /// Type 8: materia definitions.
    Materia,
    /// Type 9: ignored text payload.
    Text,
}
