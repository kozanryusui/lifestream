//! Parses the world arctangent lookup table in native angle units.
//!
//! The table owns quantized angles. Callers supply quadrant and heading logic.

use crate::world::read::resource_bytes;
use crate::Parsable;

use anyhow::{ensure, Result};
use binrw::{BinRead, BinWrite};
use std::f64::consts::TAU;
use std::io::{Cursor, Read, Seek};

/// Supplies the 512 quantized arctangent samples used by world geometry.
#[derive(Debug)]
pub struct WorldAngleTable {
    /// Samples in 4096 units per turn, indexed by the caller's scaled component ratio.
    pub angles: [u16; 512],
}

impl WorldAngleTable {
    /// Returns the table that the stock resource holds.
    ///
    /// `angle[i] = floor(atan(i / 256) * 4096 / (2 * pi))`; all 512 stock
    /// words follow this formula.
    pub fn generate() -> Self {
        let mut angles = [0u16; 512];
        for (index, angle) in angles.iter_mut().enumerate() {
            let ratio = index as f64 / 256.0;
            // atan of a ratio below 2 stays below a quarter turn, so the value fits u16.
            *angle = (ratio.atan() * 4096.0 / TAU).floor() as u16;
        }
        Self { angles }
    }

    /// Returns the 1024 resource bytes.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut writer = Cursor::new(Vec::with_capacity(1024));
        self.angles.write_le(&mut writer)?;
        Ok(writer.into_inner())
    }
}

impl Parsable for WorldAngleTable {
    /// Recognizes the native arctangent table name.
    fn is_supported_file_name(filename: &str) -> bool {
        filename.eq_ignore_ascii_case("atn.tbl")
    }

    /// Requires all 512 angle samples without transforming their values.
    fn from_reader<R: Read + Seek>(reader: &mut R) -> Result<Self> {
        let bytes = resource_bytes(reader)?;
        ensure!(bytes.len() == 1024, "atn.tbl requires 512 angle words");
        Ok(Self {
            angles: <[u16; 512]>::read_le(&mut Cursor::new(bytes))?,
        })
    }
}
