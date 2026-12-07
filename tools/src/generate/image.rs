//! Reads data from the game executable by virtual address.
//!
//! The generators address executable tables the way the reverse-engineering
//! notes do: by virtual address. [`ExecutableImage`] maps such an address
//! through the PE section table to the file bytes.

use anyhow::{bail, ensure, Context, Result};
use std::path::Path;

/// Holds the bytes of the game executable.
pub struct ExecutableImage {
    /// File bytes.
    bytes: Vec<u8>,
}

impl ExecutableImage {
    /// Reads the executable at `path`.
    pub fn read(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path).with_context(|| format!("{}", path.display()))?;
        Ok(Self { bytes })
    }

    /// Returns `length` bytes from the virtual address `address`.
    pub fn bytes(&self, address: u32, length: usize) -> Result<&[u8]> {
        let start = self.file_offset(address)?;
        self.bytes
            .get(start..start.saturating_add(length))
            .with_context(|| format!("region {address:#x}+{length:#x} exceeds the file"))
    }

    /// Returns the little-endian `u16` at `address`.
    pub fn u16(&self, address: u32) -> Result<u16> {
        Ok(u16::from_le_bytes(self.bytes(address, 2)?.try_into()?))
    }

    /// Returns the little-endian `i16` at `address`.
    pub fn i16(&self, address: u32) -> Result<i16> {
        Ok(i16::from_le_bytes(self.bytes(address, 2)?.try_into()?))
    }

    /// Returns the little-endian `u32` at `address`.
    pub fn u32(&self, address: u32) -> Result<u32> {
        Ok(u32::from_le_bytes(self.bytes(address, 4)?.try_into()?))
    }

    /// Returns the little-endian `i32` at `address`.
    pub fn i32(&self, address: u32) -> Result<i32> {
        Ok(i32::from_le_bytes(self.bytes(address, 4)?.try_into()?))
    }

    /// Returns the little-endian `f32` at `address`.
    pub fn f32(&self, address: u32) -> Result<f32> {
        Ok(f32::from_bits(self.u32(address)?))
    }

    /// Returns the NUL-terminated Latin-1 string at `address`.
    pub fn c_string(&self, address: u32) -> Result<String> {
        let start = self.file_offset(address)?;
        let tail = self
            .bytes
            .get(start..)
            .with_context(|| format!("string at {address:#x} exceeds the file"))?;
        let end = tail
            .iter()
            .position(|byte| *byte == 0)
            .with_context(|| format!("string at {address:#x} has no terminator"))?;
        Ok(tail
            .iter()
            .take(end)
            .map(|byte| char::from(*byte))
            .collect())
    }

    /// Returns the string that the pointer at `address` points to.
    pub fn string_pointer(&self, address: u32) -> Result<String> {
        self.c_string(self.u32(address)?)
    }

    /// Maps a virtual address to a file offset through the section table.
    fn file_offset(&self, address: u32) -> Result<usize> {
        let image = &self.bytes;
        let u16_at = |offset: usize| -> Result<u16> {
            let bytes = image
                .get(offset..offset + 2)
                .context("PE header is truncated")?;
            Ok(u16::from_le_bytes(bytes.try_into()?))
        };
        let u32_at = |offset: usize| -> Result<u32> {
            let bytes = image
                .get(offset..offset + 4)
                .context("PE header is truncated")?;
            Ok(u32::from_le_bytes(bytes.try_into()?))
        };
        let header = usize::try_from(u32_at(0x3c)?)?;
        ensure!(
            image.get(header..header + 4) == Some(b"PE\0\0"),
            "input is not a PE executable"
        );
        let sections = usize::from(u16_at(header + 6)?);
        let optional = usize::from(u16_at(header + 20)?);
        let base = u32_at(header + 24 + 28)?;
        let relative = address
            .checked_sub(base)
            .context("address precedes the image base")?;
        let table = header + 24 + optional;
        for section in 0..sections {
            let entry = table + section * 40;
            let virtual_address = u32_at(entry + 12)?;
            let raw_size = u32_at(entry + 16)?;
            let raw_offset = u32_at(entry + 20)?;
            if (virtual_address..virtual_address.saturating_add(raw_size)).contains(&relative) {
                return Ok(usize::try_from(raw_offset + (relative - virtual_address))?);
            }
        }
        bail!("address {address:#x} lies outside the file-backed sections")
    }
}
