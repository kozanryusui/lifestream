//! Native-save regression checks cover persistent bytes and rejected loads.
//!
//! Synthetic containers exercise invalid data without requiring user save files.

use crate::{FF7Memory, PcSaveSlotIndex};
use lifestream_formats::{CharacterId, Parsable, PcSave, SaveSelection};

use anyhow::{bail, ensure, Result};
use binrw::BinWriterExt;
use std::io::Cursor;

/// Saving updates the chosen slot and preview while preserving unrelated bytes.
#[test]
fn save_refreshes_preview_and_preserves_other_slots() -> Result<()> {
    let mut memory = FF7Memory::for_inspection();
    memory.set_gil(12345);
    memory.savemap.total_seconds_played = 234;
    memory.savemap.character_records[0].level = 12;
    memory.savemap.reserved_after_stolen_materia.fill(0xA5);
    memory.field_banks[4][255] = 0x5A;
    memory.config.unknown_z40.fill(0xC3);
    let mut source = PcSave::default();
    source.selection = SaveSelection { first: 4, row: 2 };
    source.slots[0].bytes.fill(0x77);
    let index = PcSaveSlotIndex::new(14)?;
    let mut bytes = Vec::new();
    memory.write_pc_save(&mut bytes, &source, &index)?;
    let mut loaded = FF7Memory::for_inspection();
    loaded.field_temp.fill(0xAB);
    let saved = loaded.load_pc_save(&mut Cursor::new(&bytes), &index)?;
    ensure!(
        saved.selection == SaveSelection { first: 4, row: 2 }
            && saved.occupied_slots.contains(14)
            && !saved.occupied_slots.contains(0)
    );
    ensure!(saved.slots[0].bytes == source.slots[0].bytes);
    ensure!(loaded.savemap.preview.gil == 12345);
    ensure!(loaded.savemap.preview.total_seconds_played == 234);
    ensure!(loaded.savemap.preview.lead_level == 12);
    ensure!(loaded.savemap.reserved_after_stolen_materia == [0xA5; 32]);
    ensure!(loaded.field_banks[4][255] == 0x5A);
    ensure!(loaded.config.unknown_z40 == [0xC3; 7]);
    ensure!(loaded.field_temp == [0; 256]);
    ensure!(memory.savemap.preview.gil == 0 && source.occupied_slots.is_empty());
    ensure!(loaded.to_pc_save_slot()?.bytes == saved.slots[14].bytes);
    Ok(())
}

/// Invalid header, occupancy, checksum, and typed data leave live memory unchanged.
#[test]
fn rejected_loads_are_atomic() -> Result<()> {
    let index = PcSaveSlotIndex::new(0)?;
    ensure!(PcSaveSlotIndex::new(15).is_err());
    let mut bytes = Vec::new();
    FF7Memory::for_inspection().write_pc_save(&mut bytes, &PcSave::default(), &index)?;
    let mut invalid_magic = bytes.clone();
    invalid_magic[0] ^= 1;
    let mut invalid_checksum = bytes.clone();
    invalid_checksum[9 + 4] ^= 1;
    let mut empty = bytes.clone();
    empty[5] = 0;
    let mut invalid_record = PcSave::from_bytes(&bytes)?;
    // Weapon id 0xFF is invalid even with a valid payload checksum.
    invalid_record.slots[0].bytes[0x54 + 0x1C] = 0xFF;
    let crc = u32::from(invalid_record.slots[0].payload_checksum());
    invalid_record.slots[0].bytes[..4].copy_from_slice(&crc.to_le_bytes());
    let mut invalid_record_bytes = Cursor::new(Vec::new());
    invalid_record_bytes.write_le(&invalid_record)?;
    let mut target = FF7Memory::for_inspection();
    target.set_gil(9001);
    target.field_temp.fill(0xC7);
    let before = target.clone();
    for invalid in [
        invalid_magic,
        invalid_checksum,
        empty,
        invalid_record_bytes.into_inner(),
        bytes[..20].to_vec(),
    ] {
        ensure!(target
            .load_pc_save(&mut Cursor::new(invalid), &index)
            .is_err());
        ensure!(target == before);
    }
    Ok(())
}

/// Character row edits preserve the upper bits seen in native Steam saves.
#[test]
fn row_edits_preserve_reserved_bits() -> Result<()> {
    let mut source = PcSave::default();
    source.occupied_slots.insert(0);
    source.slots[0] = FF7Memory::for_inspection().to_pc_save_slot()?;
    source.slots[0].bytes[0x74] = 0xFF;
    let crc = u32::from(source.slots[0].payload_checksum());
    source.slots[0].bytes[..4].copy_from_slice(&crc.to_le_bytes());
    let mut bytes = Cursor::new(Vec::new());
    bytes.write_le(&source)?;
    bytes.set_position(0);
    let mut memory = FF7Memory::for_inspection();
    memory.load_pc_save(&mut bytes, &PcSaveSlotIndex::new(0)?)?;
    ensure!(memory.to_pc_save_slot()?.bytes == source.slots[0].bytes);
    let row = memory
        .character_record(&CharacterId::Cloud)
        .map(|record| record.row);
    if let Some(row) = row {
        memory.savemap.character_records[0].row = row.toggled();
    } else {
        bail!("Cloud record is missing");
    }
    ensure!(memory.to_pc_save_slot()?.bytes[0x74] == 0xFE);
    Ok(())
}
