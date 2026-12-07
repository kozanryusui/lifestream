//! Scans all game text for extended character usage (0xFA-0xFD).
//!
//! Checks field dialogs, kernel2 text tables, and reports any
//! [`Character::ExtendedChar`] entries found.

use crate::data::DataPath;

use anyhow::Result;
use clap::Args;
use lifestream_formats::common::text::Character;
use lifestream_formats::fld::FLD;
use lifestream_formats::{Kernel2, MapList};
use lifestream_vfs::VFSPath;

#[derive(Args)]
pub struct Options {}

/// Checks a text slice for extended characters and prints any found.
fn check_text(source: &str, label: &str, text: &[Character], count: &mut usize) {
    for ch in text {
        if let Character::ExtendedChar(prefix, second) = ch {
            *count += 1;
            println!(
                "  {} {}: prefix=0x{:02X} second=0x{:02X}",
                source, label, prefix, second
            );
        }
    }
}

/// Prints every extended character in field dialogs and kernel text and the total count.
pub fn run(_args: Options, data: &DataPath) -> Result<()> {
    let vfs = data.vfs()?;

    let mut total = 0usize;

    // -- Field dialogs --
    let maplist: MapList = vfs.get_parsed("ff7/data/field/maplist")?;
    let mut field_count = 0usize;
    for field_name in &maplist.fields {
        let path = VFSPath::from(format!("ff7/data/field/{}", field_name));
        if !vfs.file_exists(&path) {
            continue;
        }
        let fld: FLD = match vfs.get_parsed(&path) {
            Ok(f) => f,
            Err(_) => continue,
        };
        field_count += 1;
        for (i, dialog) in fld.dialogs.iter().enumerate() {
            check_text(
                field_name,
                &format!("dialog #{}", i),
                &dialog.text,
                &mut total,
            );
        }
    }
    println!("Fields: {} files scanned.", field_count);

    // -- Kernel2 text tables --
    let k2: Kernel2 = vfs.get_parsed("ff7/data/lang-en/kernel/kernel2.bin")?;
    // Check all Field-type tables.
    for (name, texts) in &[
        ("command_names", &k2.command_names),
        ("item_names", &k2.item_names),
        ("weapon_names", &k2.weapon_names),
        ("armor_names", &k2.armor_names),
        ("accessory_names", &k2.accessory_names),
        ("material_names", &k2.material_names),
        ("key_item_names", &k2.key_item_names),
        ("summon_names", &k2.summon_names),
    ] {
        for (i, t) in texts.iter().enumerate() {
            check_text("kernel2", &format!("{} #{}", name, i), &t.text, &mut total);
        }
    }

    // Check all Battle-type tables.
    for (name, texts) in &[
        ("command_descs", &k2.command_descs),
        ("magic_descs", &k2.magic_descs),
        ("item_descs", &k2.item_descs),
        ("weapon_descs", &k2.weapon_descs),
        ("armor_descs", &k2.armor_descs),
        ("accessory_descs", &k2.accessory_descs),
        ("material_descs", &k2.material_descs),
        ("key_item_descs", &k2.key_item_descs),
        ("skill_names", &k2.skill_names),
        ("battle_texts", &k2.battle_texts),
    ] {
        for (i, t) in texts.iter().enumerate() {
            check_text("kernel2", &format!("{} #{}", name, i), &t.text, &mut total);
        }
    }
    println!("Kernel2: all tables scanned.");

    println!("Total extended characters found: {}", total);

    Ok(())
}
