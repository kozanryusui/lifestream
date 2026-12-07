//! Edits AKAO song identifiers while preserving decompressed field bytes.
//!
//! [`EditableField`] owns the decompressed FLD blob and records the song-ID
//! offsets derived from the script section's AKAO pointer table. Other field
//! sections remain opaque and retain their original bytes.

use crate::common::{compression::decompress_lzss, lzss::compress_lzss};
use anyhow::{bail, Context, Result};

/// Owns decompressed field bytes and validated AKAO song-ID offsets.
pub struct EditableField {
    /// Decompressed FLD bytes containing all nine field sections.
    data: Vec<u8>,
    /// Song-ID offsets indexed by the AKAO pointer-table index.
    akao_id_offsets: Vec<Option<usize>>,
}

impl EditableField {
    /// Parses a compressed FLD blob and locates its existing AKAO song identifiers.
    pub fn from_compressed(data: &[u8]) -> Result<Self> {
        let decompressed = decompress_lzss(data).context("invalid compressed FLD")?;
        let akao_id_offsets = locate_akao_ids(&decompressed)?;
        Ok(Self {
            data: decompressed,
            akao_id_offsets,
        })
    }

    /// Returns the AKAO pointer-table length, including non-song tutorial entries.
    pub fn akao_entry_count(&self) -> usize {
        self.akao_id_offsets.len()
    }

    /// Returns a song identifier by AKAO pointer-table index.
    /// Values use zero-based `music.idx` IDs rather than one-based AKAO header values.
    pub fn akao_id(&self, index: usize) -> Result<Option<u16>> {
        let offset = self
            .akao_id_offsets
            .get(index)
            .context("AKAO entry index is out of bounds")?;
        offset
            .map(|offset| read_u16(&self.data, offset).and_then(decode_akao_song_id))
            .transpose()
    }

    /// Iterates AKAO pointer-table indices and their song identifiers.
    /// Values use zero-based `music.idx` IDs rather than one-based AKAO header values.
    pub fn akao_ids(&self) -> impl Iterator<Item = (usize, u16)> + '_ {
        self.akao_id_offsets
            .iter()
            .enumerate()
            .filter_map(|(index, offset)| {
                offset
                    .and_then(|offset| read_u16(&self.data, offset).ok())
                    .and_then(|stored_id| decode_akao_song_id(stored_id).ok())
                    .map(|id| (index, id))
            })
    }

    /// Changes a song identifier after verifying the bytes still contain the expected value.
    /// The expected and replacement values are zero-based `music.idx` song IDs.
    pub fn set_akao_id(&mut self, index: usize, expected: u16, replacement: u16) -> Result<()> {
        let expected = encode_akao_song_id(expected)?;
        let replacement = encode_akao_song_id(replacement)?;
        let offset = self
            .akao_id_offsets
            .get(index)
            .context("AKAO entry index is out of bounds")?
            .as_ref()
            .context("selected AKAO entry does not contain a song identifier")?;
        let actual = read_u16(&self.data, *offset)?;
        if actual != expected {
            bail!(
                "AKAO entry {index} contains stored ID {actual}, expected {expected}; field bytes were not changed"
            );
        }
        let target = self
            .data
            .get_mut(*offset..offset.checked_add(2).context("AKAO ID offset overflow")?)
            .context("AKAO ID bytes are outside the field data")?;
        target.copy_from_slice(&replacement.to_le_bytes());
        Ok(())
    }

    /// Compresses the preserved field bytes into an FLD member payload.
    pub fn to_compressed(&self) -> Result<Vec<u8>> {
        compress_lzss(&self.data)
    }
}

/// Converts an AKAO header value to its zero-based `music.idx` song ID.
fn decode_akao_song_id(stored_id: u16) -> Result<u16> {
    if stored_id > u16::from(u8::MAX) {
        bail!("AKAO stored music reference {stored_id} exceeds the byte range");
    }
    stored_id
        .checked_sub(1)
        .context("AKAO music reference 0 cannot address a music.idx song")
}

/// Converts a zero-based `music.idx` song ID to its one-based AKAO header value.
fn encode_akao_song_id(song_id: u16) -> Result<u16> {
    let stored_id = song_id
        .checked_add(1)
        .context("music.idx song ID cannot be encoded as an AKAO reference")?;
    if stored_id > u16::from(u8::MAX) {
        bail!("music.idx song ID {song_id} exceeds the AKAO reference range");
    }
    Ok(stored_id)
}

/// Locates music-reference byte offsets from the script section's AKAO pointer table.
fn locate_akao_ids(data: &[u8]) -> Result<Vec<Option<usize>>> {
    if read_u16(data, 0)? != 0 {
        bail!("FLD header does not start with the required zero value");
    }
    let section_count = usize::try_from(read_u32(data, 2)?)?;
    if section_count == 0 {
        bail!("FLD does not contain a script section");
    }
    let table_end = 6usize
        .checked_add(
            section_count
                .checked_mul(4)
                .context("FLD section table overflow")?,
        )
        .context("FLD section table overflow")?;
    if table_end > data.len() {
        bail!("FLD section table extends beyond the decompressed data");
    }

    let section_offset = usize::try_from(read_u32(data, 6)?)?;
    let section_length = usize::try_from(read_u32(data, section_offset)?)?;
    let script_start = section_offset
        .checked_add(4)
        .context("FLD script-section offset overflow")?;
    let script_end = script_start
        .checked_add(section_length)
        .context("FLD script-section length overflow")?;
    if script_end > data.len() {
        bail!("FLD script section extends beyond the decompressed data");
    }
    if read_u16(data, script_start)? != 0x0502 {
        bail!("FLD script section has an invalid format value");
    }

    let entity_count = usize::from(read_u8(data, script_start + 2)?);
    let akao_count = usize::from(read_u16(data, script_start + 6)?);
    let pointer_table = script_start
        .checked_add(32)
        .and_then(|offset| offset.checked_add(entity_count * 8))
        .context("FLD AKAO pointer-table offset overflow")?;
    let pointer_table_end = pointer_table
        .checked_add(
            akao_count
                .checked_mul(4)
                .context("FLD AKAO pointer-table overflow")?,
        )
        .context("FLD AKAO pointer-table overflow")?;
    if pointer_table_end > script_end {
        bail!("FLD AKAO pointer table extends beyond the script section");
    }
    let mut offsets = Vec::with_capacity(akao_count);
    for index in 0..akao_count {
        let pointer_offset = pointer_table + index * 4;
        let entry_pointer = usize::try_from(read_u32(data, pointer_offset)?)?;
        let entry_offset = script_start
            .checked_add(entry_pointer)
            .context("FLD AKAO entry offset overflow")?;
        let magic_end = entry_offset
            .checked_add(4)
            .context("FLD AKAO entry magic offset overflow")?;
        let magic = data.get(entry_offset..magic_end).with_context(|| {
            format!(
                "FLD AKAO entry {index} pointer {entry_pointer} resolves outside script section {script_start}..{script_end}"
            )
        })?;
        let id_offset = if magic == b"AKAO" {
            Some(entry_offset + 4)
        } else if magic.get(..3) == Some(b"KAO") || magic.get(..3) == Some(b"AKA") {
            Some(entry_offset + 3)
        } else if magic == 0x0a000a12u32.to_le_bytes() {
            None
        } else {
            bail!("FLD AKAO entry {index} has unknown magic {magic:02x?}");
        };
        if let Some(offset) = id_offset {
            let _ = read_u16(data, offset)?;
        }
        offsets.push(id_offset);
    }
    Ok(offsets)
}

/// Reads a byte at a validated decompressed-field offset.
fn read_u8(data: &[u8], offset: usize) -> Result<u8> {
    data.get(offset)
        .cloned()
        .context("byte offset is outside the decompressed field data")
}

/// Reads a little-endian 16-bit value at a decompressed-field offset.
fn read_u16(data: &[u8], offset: usize) -> Result<u16> {
    let bytes: [u8; 2] = data
        .get(offset..offset.checked_add(2).context("u16 offset overflow")?)
        .context("u16 extends beyond the decompressed field data")?
        .try_into()?;
    Ok(u16::from_le_bytes(bytes))
}

/// Reads a little-endian 32-bit value at a decompressed-field offset.
fn read_u32(data: &[u8], offset: usize) -> Result<u32> {
    let bytes: [u8; 4] = data
        .get(offset..offset.checked_add(4).context("u32 offset overflow")?)
        .context("u32 extends beyond the decompressed field data")?
        .try_into()?;
    Ok(u32::from_le_bytes(bytes))
}
