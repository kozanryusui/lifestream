//! Parses world encounter headers and area/terrain tables.
//!
//! Resources preserve formation ordering and packed comparisons.
//! [`WorldEncounters::table`] selects the table of a triangle from its
//! encounter area and terrain type; [`WorldEncounters::yuffie_chance`] gives
//! the chance of the Yuffie branch per area. Runtime owners apply story state
//! and advance encounter counters.

pub mod formation;
pub mod table;

use crate::world::read::resource_bytes;
use crate::world::terrain::attributes::TerrainType;
use crate::Parsable;
use formation::{ChocoboEncounter, YuffieEncounter};
use table::WorldEncounterTable;

use anyhow::{ensure, Context, Result};
use binrw::{BinRead, BinWrite};
use std::io::{Cursor, Read, Seek};

/// Supplies world battle formations and encounter-rate tables.
#[derive(BinRead, BinWrite, Debug)]
pub struct WorldEncounters {
    /// Eight Cloud-level thresholds and their Yuffie formations.
    pub yuffie: [YuffieEncounter; 8],
    /// Thirty-two formation/rating associations for chocobo encounters.
    pub chocobo: [ChocoboEncounter; 32],
    /// Sixteen encounter areas, each containing four terrain slots.
    pub areas: [[WorldEncounterTable; 4]; 16],
}

/// Terrain types of the four table slots per encounter area; unmatched terrain uses slot 0.
const AREA_TERRAIN_SLOTS: [[TerrainType; 4]; 16] = [
    [
        TerrainType::Grass,
        TerrainType::Wasteland,
        TerrainType::Grass,
        TerrainType::Beach,
    ],
    [
        TerrainType::Grass,
        TerrainType::Grass,
        TerrainType::Grass,
        TerrainType::Beach,
    ],
    [
        TerrainType::Grass,
        TerrainType::Wasteland,
        TerrainType::Forest,
        TerrainType::Beach,
    ],
    [
        TerrainType::Grass,
        TerrainType::MountainPass,
        TerrainType::Grass,
        TerrainType::Beach,
    ],
    [
        TerrainType::Grass,
        TerrainType::Wasteland,
        TerrainType::Desert,
        TerrainType::Beach,
    ],
    [
        TerrainType::Grass,
        TerrainType::Grass,
        TerrainType::Jungle,
        TerrainType::Beach,
    ],
    [
        TerrainType::Grass,
        TerrainType::Wasteland,
        TerrainType::Canyon,
        TerrainType::Beach,
    ],
    [
        TerrainType::Grass,
        TerrainType::Grass,
        TerrainType::Forest,
        TerrainType::Beach,
    ],
    [
        TerrainType::Grass,
        TerrainType::Grass,
        TerrainType::Forest,
        TerrainType::Beach,
    ],
    [
        TerrainType::Grass,
        TerrainType::Wasteland,
        TerrainType::WutaiBridge,
        TerrainType::Beach,
    ],
    [
        TerrainType::Grass,
        TerrainType::Wasteland,
        TerrainType::Jungle,
        TerrainType::Beach,
    ],
    [
        TerrainType::Grass,
        TerrainType::Snow,
        TerrainType::Wasteland,
        TerrainType::Beach,
    ],
    [
        TerrainType::Grass,
        TerrainType::Wasteland,
        TerrainType::Jungle,
        TerrainType::Beach,
    ],
    [
        TerrainType::Grass,
        TerrainType::Grass,
        TerrainType::Desert,
        TerrainType::Riverside,
    ],
    [
        TerrainType::Grass,
        TerrainType::Grass,
        TerrainType::Desert,
        TerrainType::Grass,
    ],
    [
        TerrainType::Grass,
        TerrainType::Grass,
        TerrainType::Forest,
        TerrainType::Grass,
    ],
];

/// Yuffie encounter chance per encounter area, compared against a random byte.
const YUFFIE_CHANCE: [u8; 16] = [
    0x00, 0x00, 0x20, 0x00, 0x00, 0x40, 0x00, 0x40, 0xff, 0x00, 0x80, 0x00, 0x80, 0x00, 0x00, 0x80,
];

impl WorldEncounters {
    /// Returns the Yuffie encounter chance of the encounter area 0 to 31,
    /// out of 256; areas above 15 use area 15.
    ///
    /// A successful encounter roll on forest or jungle terrain starts a
    /// Yuffie battle when a random byte is below the chance.
    pub fn yuffie_chance(area: u8) -> u8 {
        // `area.min(15)` stays below the array length.
        YUFFIE_CHANCE[usize::from(area.min(15))]
    }

    /// Returns the table that a triangle with the encounter area 0 to 31 and
    /// the terrain type uses.
    ///
    /// Areas above 15 use area 15. Hillsides use the grass slot and the Gold
    /// Saucer desert the desert slot; terrain without a slot of its own uses
    /// slot 0.
    pub fn table(&self, area: u8, terrain: TerrainType) -> &WorldEncounterTable {
        let area = usize::from(area.min(15));
        let terrain = match terrain {
            TerrainType::Hillside => TerrainType::Grass,
            TerrainType::GoldSaucerDesert => TerrainType::Desert,
            terrain => terrain,
        };
        // Both indices stay below the array lengths: `area` is at most 15
        // and `position` returns an index of a four-element array.
        let slot = AREA_TERRAIN_SLOTS[area]
            .iter()
            .position(|candidate| *candidate == terrain)
            .unwrap_or(0);
        &self.areas[area][slot]
    }

    /// Returns the `0x8a0` resource bytes.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut writer = Cursor::new(Vec::with_capacity(0x8a0));
        self.write_le(&mut writer)?;
        Ok(writer.into_inner())
    }
}

impl Parsable for WorldEncounters {
    /// Recognizes the world encounter resource name.
    fn is_supported_file_name(filename: &str) -> bool {
        filename.eq_ignore_ascii_case("enc_w.bin")
    }

    /// Requires the fixed encounter header and all sixty-four tables.
    fn from_reader<R: Read + Seek>(reader: &mut R) -> Result<Self> {
        let bytes = resource_bytes(reader)?;
        ensure!(bytes.len() == 0x8a0, "enc_w.bin requires 0x8a0 bytes");
        Self::read_le(&mut Cursor::new(bytes)).context("enc_w.bin records")
    }
}
