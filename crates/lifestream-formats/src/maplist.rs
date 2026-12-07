//! Parser for the FF7 field map list (`maplist`).
//!
//! The `maplist` file is a simple binary table that maps numeric field IDs
//! (used by encounter tables, exit triggers, etc.) to human-readable field
//! names (e.g. `"md1stin"`, `"ancnt1"`). The format is:
//!
//! - `u16` — number of entries
//! - Repeated fixed-size 32-byte NUL-padded ASCII strings
//!
//! Field IDs throughout the game data are indices into this list.
//! [`MapList::to_bytes`] writes the list back; every stock name is NUL-padded
//! ASCII, so the writer reproduces the stock file.
use crate::Parsable;
use anyhow::{ensure, Context, Result};
use binrw::{BinRead, BinWrite};
use log::{info, trace};
use std::io::Cursor;

/// Size of a name record in bytes.
const NAME_SIZE: usize = 32;

/// List of field map identifiers.
pub struct MapList {
    /// Field names in the order stored in the file.
    pub fields: Vec<String>,
}

impl Parsable for MapList {
    fn is_supported_file_name(filename: &str) -> bool {
        filename.eq_ignore_ascii_case("maplist")
    }

    fn from_reader<R: std::io::Read + std::io::Seek>(reader: &mut R) -> Result<Self> {
        let reader = MapListReader::read_le(reader)?;
        info!("loaded {:?} fields", reader.map_count);
        trace!(
            "{:?}",
            reader
                .fields
                .iter()
                .enumerate()
                .collect::<Vec<(usize, &String)>>()
        );
        Ok(Self {
            fields: reader.fields,
        })
    }
}

impl MapList {
    /// Returns the bytes of the `maplist` file.
    ///
    /// Fails for more than 65535 names and for names that are not ASCII
    /// without NUL or longer than 31 bytes.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut names = Vec::with_capacity(self.fields.len());
        for name in &self.fields {
            ensure!(
                name.is_ascii() && !name.contains('\0') && name.len() < NAME_SIZE,
                "map name `{name}` is not ASCII text of at most 31 bytes"
            );
            let mut record = [0u8; NAME_SIZE];
            record
                .get_mut(..name.len())
                .context("map name exceeds its record")?
                .copy_from_slice(name.as_bytes());
            names.push(record);
        }
        let writer = MapListWriter {
            map_count: u16::try_from(names.len())
                .context("the map list has more than 65535 names")?,
            fields: names,
        };
        let mut cursor = Cursor::new(Vec::new());
        writer.write_le(&mut cursor)?;
        Ok(cursor.into_inner())
    }
}

/// Serialized form of the map list for writing.
#[derive(BinWrite)]
struct MapListWriter {
    /// Number of names.
    map_count: u16,
    /// NUL-padded name records.
    fields: Vec<[u8; NAME_SIZE]>,
}

#[derive(BinRead, Debug)]
struct MapListReader {
    map_count: u16,
    #[br(count = map_count as usize, map = |v: Vec<[u8; 32]>| v.iter().map(|s| String::from_utf8_lossy(s).replace('\0', "")).collect())]
    fields: Vec<String>,
}
