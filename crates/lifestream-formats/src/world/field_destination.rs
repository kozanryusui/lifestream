//! Parses world-to-field placement records and validates destination selection.
//!
//! Placements retain field coordinates. The module router owns transitions and
//! treats requests without placement separately from table destinations.

use crate::world::read::resource_bytes;
use crate::Parsable;

use anyhow::{ensure, Context, Error, Result};
use binrw::{BinRead, BinWrite};
use std::io::{Cursor, Read, Seek};

/// Selects an entrance within a destination pair.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldEntrySelection {
    /// Low destination bit 0 selects the first placement.
    First,
    /// Low destination bit 1 selects the second placement.
    Second,
}

/// Identifies a valid placement in the world field-destination table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorldFieldDestination {
    /// Zero-based pair index below 64, derived from the incoming code.
    pair: usize,
    /// Entrance selected by the incoming code's low bit.
    pub selection: FieldEntrySelection,
}

impl TryFrom<u16> for WorldFieldDestination {
    /// Reports a code whose destination pair lies outside the table.
    type Error = Error;

    /// Rejects codes whose high byte does not name a destination pair.
    fn try_from(code: u16) -> Result<Self> {
        let number = code >> 8;
        ensure!(
            (1..=64).contains(&number),
            "invalid field destination {code:#06x}"
        );
        // Only the low bit selects an entrance; the other low-byte bits are ignored.
        Ok(Self {
            pair: usize::from(number - 1),
            selection: if code & 1 == 0 {
                FieldEntrySelection::First
            } else {
                FieldEntrySelection::Second
            },
        })
    }
}

impl WorldFieldDestination {
    /// Returns the destination number, 1 to 64, as world scripts write it.
    pub fn number(&self) -> u8 {
        // The pair index stays below 64, so the number fits a byte.
        u8::try_from(self.pair + 1).unwrap_or(u8::MAX)
    }
}

/// Places the player on a destination field's walkmesh.
#[derive(BinRead, BinWrite, Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorldFieldPlacement {
    /// Native field X coordinate in field units.
    pub x: i16,
    /// Native field Y coordinate in field units.
    pub y: i16,
    /// Walkmesh triangle index, checked against the destination when it loads.
    pub triangle: u16,
    /// Field map-list index supplied by the destination resource.
    pub field: u16,
    /// Facing in 256 units per turn, retained without axis conversion.
    pub facing: u8,
    /// Unconsumed record bytes whose meaning is unknown; stock records repeat the facing byte three times.
    pub unused: [u8; 3],
}

/// Supplies paired field placements for world exit requests.
#[derive(Clone, Debug)]
pub struct WorldFieldDestinations {
    /// Sixty-four destination pairs, each containing first and second entrances.
    pub placements: [[WorldFieldPlacement; 2]; 64],
}

impl WorldFieldDestinations {
    /// Resolves a validated destination to its native field placement.
    pub fn resolve(&self, destination: &WorldFieldDestination) -> Option<&WorldFieldPlacement> {
        self.placements
            .get(destination.pair)
            .map(|[first, second]| match destination.selection {
                FieldEntrySelection::First => first,
                FieldEntrySelection::Second => second,
            })
    }
}

impl WorldFieldDestinations {
    /// Returns the `0x600` resource bytes.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut writer = Cursor::new(Vec::with_capacity(0x600));
        self.placements.write_le(&mut writer)?;
        Ok(writer.into_inner())
    }
}

impl Parsable for WorldFieldDestinations {
    /// Recognizes the world field-destination table name.
    fn is_supported_file_name(filename: &str) -> bool {
        filename.eq_ignore_ascii_case("field.tbl")
    }

    /// Requires all 128 field placement records.
    fn from_reader<R: Read + Seek>(reader: &mut R) -> Result<Self> {
        let bytes = resource_bytes(reader)?;
        ensure!(
            bytes.len() == 0x600,
            "field.tbl requires 128 placement records"
        );
        Ok(Self {
            placements: <[[WorldFieldPlacement; 2]; 64]>::read_le(&mut Cursor::new(bytes))
                .context("field.tbl placements")?,
        })
    }
}
