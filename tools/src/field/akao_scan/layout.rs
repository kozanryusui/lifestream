//! Reads bounded field script layouts for the AKAO archive report.
//!
//! Offsets in records are bytes from the script payload start unless a field
//! says otherwise. The reader preserves table order and partitions physical
//! extents at the next distinct pointer or the next outer section offset.

use super::dialog::{self, DialogLayout};

use anyhow::{ensure, Context, Result};
use binrw::BinRead;
use serde::Serialize;
use std::collections::BTreeMap;
use std::io::Cursor;

/// Describes a script section and every slot in its AKAO pointer table.
#[derive(Serialize)]
pub(super) struct FieldLayout {
    /// Archive member name.
    pub name: String,
    /// Absolute byte offset of the script payload in the decompressed field.
    pub section_start: usize,
    /// Declared script payload length in bytes.
    pub section_size: usize,
    /// Script payload bytes before section 2, or the declared end when section 2 is absent.
    pub physical_section_size: usize,
    /// Bytes from the script payload start to section 2's length word.
    pub next_section_distance: Option<i64>,
    /// Bytes from the declared script payload end to section 2's length word.
    pub section_gap: Option<i64>,
    /// Entity count from the script header.
    pub entity_count: usize,
    /// Byte offset of the AKAO pointer table.
    pub pointer_table_start: usize,
    /// Byte offset following the entity script entry tables.
    pub script_arena_start: usize,
    /// Whether pointer-table offsets appear in nondecreasing order.
    pub pointers_sorted: bool,
    /// Slot-index groups that address the same byte offset.
    pub aliases: Vec<Vec<usize>>,
    /// Entity, script-slot, and offset triples whose entrypoints lie in the block region.
    pub script_entries_in_block_region: Vec<[usize; 3]>,
    /// Dialog boundaries and any gap before the first block.
    pub dialog: DialogLayout,
    /// AKAO entries in pointer-table slot order.
    pub entries: Vec<EntryLayout>,
}

/// Describes a pointer-table slot and the extent that starts at its pointer.
#[derive(Serialize)]
pub(super) struct EntryLayout {
    /// Pointer-table slot index.
    pub index: usize,
    /// Section-relative byte offset from the pointer table.
    pub offset: usize,
    /// Byte offset modulo four.
    pub alignment: usize,
    /// Recognized magic or `other` for unknown and truncated data.
    pub signature: String,
    /// Leading bytes of the physical extent in hexadecimal.
    pub prefix: String,
    /// Up to four bytes before the pointer in hexadecimal.
    pub prefix_before: String,
    /// Byte at pointer plus four, when it lies inside the script section.
    pub pc_byte4: Option<u8>,
    /// Header ID at plus four, or plus three for shortened magic.
    pub semantic_id: Option<u16>,
    /// Payload length declared by a recognized music header, in bytes.
    pub payload_length: Option<u16>,
    /// Recognized music header size in bytes, including its magic.
    pub header_size: Option<usize>,
    /// Header size plus declared payload length, in bytes.
    pub declared_size: Option<usize>,
    /// Bytes to the next distinct pointer or the next outer section offset.
    pub physical_size: usize,
    /// Physical size minus declared size, in bytes; negative values overlap the next extent.
    pub declared_delta: Option<i64>,
    /// Classification of bytes after the declared block when they fit in the extent.
    pub tail: Option<ByteClass>,
}

/// Classifies bytes without assigning padding semantics to their contents.
#[derive(Serialize)]
pub(super) struct ByteClass {
    /// Number of bytes in the range.
    pub length: usize,
    /// Number of zero bytes in the range.
    pub zero: usize,
    /// Number of `0xFF` bytes in the range.
    pub ff: usize,
    /// Number of bytes other than zero and `0xFF`.
    pub other: usize,
    /// First 32 bytes in hexadecimal.
    pub prefix: String,
}

/// Owns an extent for byte-for-byte duplicate comparisons across fields.
pub(super) struct PhysicalBlock {
    /// Section-relative byte offset of the extent.
    pub offset: usize,
    /// Bytes from the pointer through the next distinct pointer or next outer section offset.
    pub bytes: Vec<u8>,
    /// Recognized music header size plus its payload length, in bytes.
    pub declared_size: Option<usize>,
}

/// Validates the container bounds and records its script-section layout.
pub(super) fn scan(name: &str, bytes: &[u8]) -> Result<(FieldLayout, Vec<PhysicalBlock>)> {
    ensure!(read_u16(bytes, 0)? == 0, "invalid field container magic");
    let section_count = usize::try_from(read_u32(bytes, 2)?)?;
    ensure!(section_count > 0, "field has no sections");
    ensure!(
        section_count <= bytes.len().saturating_sub(6) / 4,
        "section table exceeds field"
    );
    let section_offset = usize::try_from(read_u32(bytes, 6)?)?;
    ensure!(
        section_offset >= 6 + section_count * 4,
        "script section overlaps container header"
    );
    let section_size = usize::try_from(read_u32(bytes, section_offset)?)?;
    let section_start = section_offset
        .checked_add(4)
        .context("script offset overflow")?;
    let section_end = section_start
        .checked_add(section_size)
        .context("script length overflow")?;
    ensure!(
        section_end <= bytes.len(),
        "declared script section exceeds field"
    );
    let next_section_offset = if section_count > 1 {
        Some(usize::try_from(read_u32(bytes, 10)?)?)
    } else {
        None
    };
    // Outer section offsets bound the stored bytes when the length word disagrees.
    let physical_end = next_section_offset.unwrap_or(section_end);
    let section = bytes
        .get(section_start..physical_end)
        .context("physical script section exceeds field or has a reversed boundary")?;
    let physical_section_size = section.len();
    ensure!(
        read_u16(section, 0)? == 0x0502,
        "invalid script-section format"
    );
    let entity_count = usize::from(*section.get(2).context("missing entity count")?);
    let count = usize::from(read_u16(section, 6)?);
    let pointer_table_start = 32 + entity_count * 8;
    let pointer_table_end = pointer_table_start + count * 4;
    let script_arena_start = pointer_table_end + entity_count * 64;
    ensure!(
        script_arena_start <= section.len(),
        "entity script table exceeds section"
    );
    let mut offsets = Vec::with_capacity(count);
    let mut slots_by_offset = BTreeMap::<usize, Vec<usize>>::new();
    for index in 0..count {
        let offset = usize::try_from(read_u32(section, pointer_table_start + index * 4)?)?;
        ensure!(
            offset <= section.len(),
            "AKAO slot {index} pointer {offset} exceeds section"
        );
        offsets.push(offset);
        slots_by_offset.entry(offset).or_default().push(index);
    }
    let sorted_offsets: Vec<_> = slots_by_offset.keys().cloned().collect();
    let mut extents = BTreeMap::new();
    let mut blocks = Vec::new();
    for (index, offset) in sorted_offsets.iter().enumerate() {
        let end = sorted_offsets
            .get(index + 1)
            .cloned()
            .unwrap_or(section.len());
        let extent = section
            .get(*offset..end)
            .context("invalid physical extent")?;
        let signature = if extent.starts_with(b"AKAO") {
            "AKAO"
        } else if extent.starts_with(b"KAO") {
            "KAO"
        } else if extent.starts_with(b"AKA") {
            "AKA"
        } else if extent.starts_with(&[0x12, 0x0a, 0, 0x0a]) {
            "tutorial"
        } else {
            "other"
        };
        let header_size = match signature {
            "AKAO" => Some(16),
            "KAO" | "AKA" => Some(15),
            _ => None,
        };
        let id_offset = header_size.map(|size| size - 12);
        let semantic_id = id_offset.and_then(|position| read_u16(extent, position).ok());
        let payload_length = id_offset.and_then(|position| read_u16(extent, position + 2).ok());
        let declared_size = header_size
            .zip(payload_length)
            .map(|(size, length)| size + usize::from(length));
        extents.insert(
            *offset,
            (
                extent,
                signature,
                header_size,
                semantic_id,
                payload_length,
                declared_size,
            ),
        );
        blocks.push(PhysicalBlock {
            offset: *offset,
            bytes: extent.to_vec(),
            declared_size,
        });
    }
    let mut entries = Vec::with_capacity(count);
    for (index, offset) in offsets.iter().enumerate() {
        let (extent, signature, header_size, semantic_id, payload_length, declared_size) =
            extents.get(offset).context("missing physical extent")?;
        let declared_delta = declared_size
            .map(|size| {
                i64::try_from(extent.len())
                    .and_then(|length| i64::try_from(size).map(|size| length - size))
            })
            .transpose()?;
        let tail = declared_size
            .and_then(|size| extent.get(size..))
            .map(classify_bytes);
        entries.push(EntryLayout {
            index,
            offset: *offset,
            alignment: offset % 4,
            signature: (*signature).to_owned(),
            prefix: classify_bytes(extent).prefix,
            prefix_before: section
                .get(offset.saturating_sub(4)..*offset)
                .map(classify_bytes)
                .map(|range| range.prefix)
                .context("missing bytes before block")?,
            pc_byte4: offset
                .checked_add(4)
                .and_then(|position| section.get(position))
                .cloned(),
            semantic_id: *semantic_id,
            payload_length: *payload_length,
            header_size: *header_size,
            declared_size: *declared_size,
            physical_size: extent.len(),
            declared_delta,
            tail,
        });
    }
    let next_section_distance = next_section_offset
        .map(|offset| {
            i64::try_from(offset)
                .and_then(|offset| i64::try_from(section_start).map(|start| offset - start))
        })
        .transpose()?;
    let section_gap = next_section_offset
        .map(|offset| {
            i64::try_from(offset)
                .and_then(|offset| i64::try_from(section_end).map(|end| offset - end))
        })
        .transpose()?;
    let dialog = dialog::scan(section, sorted_offsets.first().cloned());
    let mut script_entries_in_block_region = Vec::new();
    if let Some(first) = sorted_offsets.first() {
        for entity in 0..entity_count {
            for slot in 0..32 {
                let offset = usize::from(read_u16(
                    section,
                    pointer_table_end + entity * 64 + slot * 2,
                )?);
                if offset >= *first && offset < section.len() {
                    script_entries_in_block_region.push([entity, slot, offset]);
                }
            }
        }
    }
    Ok((
        FieldLayout {
            name: name.to_owned(),
            section_start,
            section_size,
            physical_section_size,
            next_section_distance,
            section_gap,
            entity_count,
            pointer_table_start,
            script_arena_start,
            pointers_sorted: offsets
                .iter()
                .zip(offsets.iter().skip(1))
                .all(|(left, right)| left <= right),
            aliases: slots_by_offset
                .into_values()
                .filter(|slots| slots.len() > 1)
                .collect(),
            script_entries_in_block_region,
            dialog,
            entries,
        },
        blocks,
    ))
}

/// Counts zero, `0xFF`, and other bytes and records a hexadecimal prefix.
pub(super) fn classify_bytes(bytes: &[u8]) -> ByteClass {
    let zero = bytes.iter().filter(|value| **value == 0).count();
    let ff = bytes.iter().filter(|value| **value == 0xff).count();
    ByteClass {
        length: bytes.len(),
        zero,
        ff,
        other: bytes.len() - zero - ff,
        prefix: bytes
            .iter()
            .take(32)
            .map(|value| format!("{value:02x}"))
            .collect(),
    }
}

/// Reads a bounded little-endian word with the binary format reader.
pub(super) fn read_u16(bytes: &[u8], offset: usize) -> Result<u16> {
    let bytes = bytes.get(offset..).context("word offset exceeds data")?;
    Ok(u16::read_le(&mut Cursor::new(bytes))?)
}

/// Reads a bounded little-endian double word with the binary format reader.
fn read_u32(bytes: &[u8], offset: usize) -> Result<u32> {
    let bytes = bytes
        .get(offset..)
        .context("double-word offset exceeds data")?;
    Ok(u32::read_le(&mut Cursor::new(bytes))?)
}
