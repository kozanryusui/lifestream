//! Lossless layer of `kernel2.bin`.
//!
//! The file is an LZSS stream behind a `u32` payload size. The decoded
//! stream holds 18 sections, each a `u32` byte count and the encoded text
//! table: a `u16` offset table and `0xFF`-terminated entries.
//! [`TextArchive`] keeps each table's encoded bytes; writing it compresses
//! the stream canonically.

use super::KERNEL2_SECTION_COUNT;
use crate::common::compression::decompress_lzss;
use crate::common::lzss::compress_lzss;
use crate::Parsable;

use anyhow::{ensure, Context, Result};
use std::io::{Read, Seek};

/// Encoded text tables of `kernel2.bin`.
#[derive(Debug, Clone)]
pub struct TextArchive {
    /// The 18 text tables in order, as encoded bytes.
    pub tables: Vec<Vec<u8>>,
}

impl TextArchive {
    /// Reads a compressed `kernel2.bin`.
    pub fn from_compressed(data: &[u8]) -> Result<Self> {
        Self::from_decoded(&decompress_lzss(data)?)
    }

    /// Reads the decoded section stream.
    pub fn from_decoded(stream: &[u8]) -> Result<Self> {
        let mut tables = Vec::with_capacity(KERNEL2_SECTION_COUNT);
        let mut offset = 0usize;
        while offset < stream.len() {
            let bytes: [u8; 4] = stream
                .get(offset..offset + 4)
                .context("kernel2.bin ends inside a section length")?
                .try_into()?;
            let length = usize::try_from(u32::from_le_bytes(bytes))?;
            let table = stream
                .get(offset + 4..offset + 4 + length)
                .context("a kernel2.bin section exceeds the stream")?;
            tables.push(table.to_vec());
            offset += 4 + length;
        }
        ensure!(
            tables.len() == KERNEL2_SECTION_COUNT,
            "kernel2.bin has {} sections instead of {KERNEL2_SECTION_COUNT}",
            tables.len()
        );
        Ok(Self { tables })
    }

    /// Returns the decoded section stream.
    pub fn to_decoded(&self) -> Result<Vec<u8>> {
        let mut stream = Vec::new();
        for table in &self.tables {
            stream.extend_from_slice(&u32::try_from(table.len())?.to_le_bytes());
            stream.extend_from_slice(table);
        }
        Ok(stream)
    }

    /// Returns the compressed `kernel2.bin`.
    pub fn to_compressed(&self) -> Result<Vec<u8>> {
        compress_lzss(&self.to_decoded()?)
    }
}

impl Parsable for TextArchive {
    fn is_supported_file_name(filename: &str) -> bool {
        filename.eq_ignore_ascii_case("kernel2.bin")
    }

    fn from_reader<R: Read + Seek>(reader: &mut R) -> Result<Self> {
        let mut data = Vec::new();
        reader.read_to_end(&mut data)?;
        Self::from_compressed(&data)
    }
}
