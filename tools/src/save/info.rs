//! Inspects native PC saves through the game-memory loading and writing API.
//!
//! Occupied slots must pass checksum and byte-preservation checks. Statistics
//! come from loaded memory. Optional output writes a refreshed selected slot to
//! a new file; the reference save is never overwritten.

use anyhow::{ensure, Context, Result};
use binrw::BinWriterExt;
use clap::Args;
use lifestream_formats::{
    common::text::{Field, Text},
    Parsable, PcSave,
};
use lifestream_state::{FF7Memory, PcSaveSlotIndex};
use std::{
    fs::{self, OpenOptions},
    io::{Cursor, Write},
    path::PathBuf,
};

/// Selects reference data and optional native-save output.
#[derive(Args)]
pub struct Options {
    /// Filesystem path to the PC save container.
    path: PathBuf,
    /// Zero-based occupied slot to inspect; omission inspects all occupied slots.
    #[arg(long)]
    slot: Option<usize>,
    /// New output file containing the selected slot with refreshed preview and checksum.
    #[arg(long, requires = "slot")]
    output: Option<PathBuf>,
}

/// Loads selected slots through memory, reports statistics, and verifies writers.
pub fn run(args: Options) -> Result<()> {
    let bytes = fs::read(&args.path).context("read PC save")?;
    let save = PcSave::from_bytes(&bytes)?;
    let mut encoded = Cursor::new(Vec::new());
    encoded.write_le(&save)?;
    ensure!(
        encoded.into_inner() == bytes,
        "container round trip changed bytes"
    );
    if let Some(index) = args.slot {
        PcSaveSlotIndex::new(index)?;
        ensure!(
            save.occupied_slots.contains(index),
            "selected slot is empty"
        );
    }
    let occupied: Vec<usize> = (0..save.slots.len())
        .filter(|index| save.occupied_slots.contains(*index))
        .collect();
    println!(
        "bytes={} selection=first {} row {} occupied={occupied:?}",
        bytes.len(),
        save.selection.first,
        save.selection.row,
    );
    for (index, slot) in save.slots.iter().enumerate() {
        if !save.occupied_slots.contains(index)
            || args.slot.is_some_and(|selected| selected != index)
        {
            continue;
        }
        let selected = PcSaveSlotIndex::new(index)?;
        let mut memory = FF7Memory::for_inspection();
        memory.load_pc_save_slot(&save, &selected)?;
        let roundtrip = memory.to_pc_save_slot()?;
        ensure!(
            roundtrip.bytes == slot.bytes,
            "slot {index}: memory round trip changed bytes"
        );

        let mut written = Vec::new();
        memory.write_pc_save(&mut written, &save, &selected)?;
        let mut reloaded = FF7Memory::for_inspection();
        let saved = reloaded.load_pc_save(&mut Cursor::new(&written), &selected)?;
        for (other_index, (before, after)) in save.slots.iter().zip(&saved.slots).enumerate() {
            if other_index == index {
                ensure!(
                    before.bytes[0x48..] == after.bytes[0x48..],
                    "writer changed non-preview state in slot {index}"
                );
            } else {
                ensure!(
                    before.bytes == after.bytes,
                    "writer changed unrelated slot {other_index}"
                );
            }
        }
        ensure!(
            reloaded.to_pc_save_slot()?.bytes == saved.slots[index].bytes,
            "written slot failed memory round trip"
        );
        print_statistics(index, &memory)?;
        if let Some(output) = &args.output {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(output)
                .with_context(|| format!("create {}", output.display()))?;
            file.write_all(&written)?;
            file.sync_all()?;
            println!("wrote {}", output.display());
        }
    }
    Ok(())
}

/// Prints persistent progression, placement, inventory, party, and configuration.
fn print_statistics(index: usize, memory: &FF7Memory) -> Result<()> {
    let savemap = memory.savemap();
    let config = memory.config();
    let location = Text::<Field>::parse(&savemap.preview.location_text)?.to_utf8();
    println!("slot={index} checksum=ok memory_roundtrip=ok writer_reload=ok");
    println!(
        "  gil={} seconds={} disc={} module={} location={} ({location})",
        savemap.gil,
        savemap.total_seconds_played,
        memory.get_disk(),
        savemap.current_module,
        savemap.current_location
    );
    println!(
        "  field_position=({}, {}) triangle={} direction={}",
        savemap.field_position_x,
        savemap.field_position_y,
        savemap.field_walkmesh_id,
        savemap.field_direction
    );
    println!(
        "  menu_party={:?} field_party={:?}",
        memory.party_members(),
        memory.field_party_members()
    );
    println!(
        "  item_slots={} stock_materia={} stolen_materia={} available={:#06x} locked={:#06x}",
        memory.iter_items().filter(|item| !item.is_empty()).count(),
        memory.iter_party_materia().flatten().count(),
        memory.iter_stolen_materia().flatten().count(),
        config.available_characters_mask,
        config.phs_locking_mask
    );
    println!(
        "  speeds: battle={} battle_message={} field_message={} options={:02x}{:02x}",
        config.settings.battle_speed,
        config.settings.battle_message_speed,
        config.settings.message_speed,
        config.settings.general_configuration_2,
        config.settings.general_configuration_1
    );
    for id in memory.party_members() {
        if let Some(record) = memory.character_record(&id) {
            let name = Text::<Field>::parse(&record.name)?.to_utf8();
            println!("  {id:?} {name}: level={} HP={}/{} MP={}/{} EXP={} weapon={:?} armor={:?} accessory={:?} row={:?}",
                record.level, record.hp_current, record.hp_max, record.mp_current, record.mp_max,
                record.exp_current, record.weapon, record.armor, record.accessory, record.row);
        }
    }
    Ok(())
}
