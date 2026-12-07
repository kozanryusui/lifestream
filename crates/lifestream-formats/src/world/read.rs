//! Reads bounded world resource bytes for format-specific validation.

use anyhow::Result;
use std::io::{Read, Seek};

/// Reads the remaining resource without interpreting its binary records.
pub(super) fn resource_bytes<R: Read + Seek>(reader: &mut R) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes)?;
    Ok(bytes)
}
