//! Parser and writer for the field allocation table (`flevel.siz`).
//!
//! The file is a list of little-endian `u32` values, one per field ID. The
//! PC game allocates the value plus 2,000,000 bytes for the decompressed
//! field file of that field, so an edited field must fit that size. Fields
//! without a field file store 0. The stock table has one entry less than
//! `maplist`.

use crate::Parsable;
use anyhow::{ensure, Result};
use binrw::{BinRead, BinWrite};
use std::io::Cursor;

/// Bytes that the game adds to each allocation size.
pub const ALLOCATION_MARGIN: u32 = 2_000_000;

/// Allocation sizes of the field files, in bytes, by field ID.
pub struct FieldSizes {
    /// Allocation size of each field without [`ALLOCATION_MARGIN`].
    pub sizes: Vec<u32>,
}

impl Parsable for FieldSizes {
    fn is_supported_file_name(filename: &str) -> bool {
        filename.eq_ignore_ascii_case("flevel.siz")
    }

    fn from_reader<R: std::io::Read + std::io::Seek>(reader: &mut R) -> Result<Self> {
        let mut data = Vec::new();
        reader.read_to_end(&mut data)?;
        ensure!(
            data.len() % 4 == 0,
            "flevel.siz length is not a multiple of 4"
        );
        let mut cursor = Cursor::new(data.as_slice());
        let sizes = Vec::<u32>::read_le_args(
            &mut cursor,
            binrw::VecArgs::builder().count(data.len() / 4).finalize(),
        )?;
        Ok(Self { sizes })
    }
}

impl FieldSizes {
    /// Returns the bytes of the `flevel.siz` file.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut cursor = Cursor::new(Vec::new());
        self.sizes.write_le(&mut cursor)?;
        Ok(cursor.into_inner())
    }
}
