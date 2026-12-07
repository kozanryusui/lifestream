//! Edits character statistics in a native PC save slot in place.
//!
//! The tool decodes the selected slot's savemap, applies the requested values to
//! all character records, refreshes the slot checksum and overwrites the source
//! file. Other slots and all unedited bytes stay unchanged. The file is written
//! only after the edited container encodes successfully.
//!
//! The engine derives maximum HP and MP from the base values plus materia
//! modifiers. The tool sets base, maximum and current values together so the
//! edit survives later recalculation. Equipped materia can still raise the
//! derived maximum above the requested value.

use anyhow::{bail, ensure, Context, Result};
use binrw::BinWriterExt;
use clap::{value_parser, Args};
use lifestream_formats::{Parsable, PcSave, Savemap, PC_SAVE_SLOT_COUNT, SAVEMAP_SIZE};
use std::{fs, io::Cursor, path::PathBuf};

/// Selects the save container, slot and statistic values to write.
#[derive(Args)]
pub struct Options {
    /// Filesystem path to the PC save container; the file is overwritten.
    path: PathBuf,
    /// Zero-based occupied slot to edit.
    #[arg(long, value_parser = value_parser!(u8).range(0..PC_SAVE_SLOT_COUNT as i64))]
    slot: u8,
    /// Base, maximum and current HP for every character; the game caps HP at 9999.
    #[arg(long, value_parser = value_parser!(u16).range(1..=9999))]
    hp: Option<u16>,
    /// Base, maximum and current MP for every character; the game caps MP at 999.
    #[arg(long, value_parser = value_parser!(u16).range(0..=999))]
    mp: Option<u16>,
}

/// Applies the requested statistics to the selected slot and rewrites the file.
pub fn run(args: Options) -> Result<()> {
    ensure!(
        args.hp.is_some() || args.mp.is_some(),
        "nothing to edit; pass --hp or --mp"
    );
    let bytes = fs::read(&args.path).with_context(|| format!("read {}", args.path.display()))?;
    let mut save = PcSave::from_bytes(&bytes)?;
    let index = usize::from(args.slot);
    ensure!(save.occupied_slots.contains(index), "slot {index} is empty");
    let Some(slot) = save.slots.get_mut(index) else {
        bail!("slot {index} is outside the container");
    };
    ensure!(
        slot.checksum_matches(),
        "slot {index} checksum mismatch; refusing to edit"
    );

    let mut savemap_bytes = [0; SAVEMAP_SIZE];
    savemap_bytes.copy_from_slice(&slot.bytes[..SAVEMAP_SIZE]);
    let mut savemap = Savemap::from_savemap_bytes(&savemap_bytes).context("decode slot savemap")?;
    for record in &mut savemap.character_records {
        if let Some(hp) = args.hp {
            record.hp_base = hp;
            record.hp_max = hp;
            record.hp_current = hp;
        }
        if let Some(mp) = args.mp {
            record.mp_base = mp;
            record.mp_max = mp;
            record.mp_current = mp;
        }
    }
    // The save browser shows the preview values, so they follow the edited records.
    if let Some(hp) = args.hp {
        savemap.preview.lead_current_hp = hp;
        savemap.preview.lead_max_hp = hp;
    }
    if let Some(mp) = args.mp {
        savemap.preview.lead_current_mp = mp;
        savemap.preview.lead_max_mp = mp;
    }

    slot.bytes[..SAVEMAP_SIZE].copy_from_slice(&savemap.to_savemap_bytes()?);
    // The checksum covers every byte after the four-byte checksum field.
    let checksum = u32::from(slot.payload_checksum());
    slot.bytes[..4].copy_from_slice(&checksum.to_le_bytes());

    let mut encoded = Cursor::new(Vec::new());
    encoded
        .write_le(&save)
        .context("encode PC save container")?;
    fs::write(&args.path, encoded.get_ref())
        .with_context(|| format!("write {}", args.path.display()))?;
    println!(
        "slot={index} hp={:?} mp={:?} records={} wrote {}",
        args.hp,
        args.mp,
        savemap.character_records.len(),
        args.path.display()
    );
    Ok(())
}
