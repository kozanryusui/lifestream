//! Dumps field scripts, dialogs, and entity metadata for analysis.
//!
//! Given a field name or numeric field ID, prints all dialogs, entity
//! metadata (name, model index, script entry offsets), and disassembled
//! scripts for every entity in the field.

use crate::data::DataPath;

use anyhow::{anyhow, Result};
use binrw::{BinRead, Endian};
use clap::Args;
use lifestream_formats::{MapList, FLD};
use lifestream_vfs::{VFSPath, VFS};
use lifestream_vm_field::FieldOpcode;
use std::io::Cursor;

/// Dump field scripts and data for analysis.
#[derive(Args)]
pub struct Options {
    /// Field name (e.g. `md1stin`) or numeric field ID from maplist.
    #[arg(short, long)]
    field: String,
}

/// Prints the dump of the selected field.
pub fn run(args: Options, data: &DataPath) -> Result<()> {
    let vfs = data.vfs()?;

    // Resolve numeric field IDs via maplist.
    let field_name = resolve_field_name(&vfs, &args.field)?;
    let field_path = VFSPath::from(format!("ff7/data/field/{field_name}"));
    if !vfs.file_exists(&field_path) {
        return Err(anyhow!("field '{field_name}' does not exist in VFS"));
    }
    let field = vfs.get_parsed::<FLD>(&field_path)?;

    print_header(&field);
    print_dialogs(&field);
    print_entities(&field);
    print_scripts(&field);

    Ok(())
}

/// Resolves a field argument that may be a name or a numeric ID.
fn resolve_field_name(vfs: &VFS, input: &str) -> Result<String> {
    if let Ok(id) = input.parse::<usize>() {
        let maplist_path = VFSPath::from("ff7/data/field/maplist");
        let maplist = vfs.get_parsed::<MapList>(&maplist_path)?;
        let name = maplist.fields.get(id).ok_or_else(|| {
            anyhow!(
                "field ID {id} is out of range (maplist has {} entries)",
                maplist.fields.len()
            )
        })?;
        Ok(name.clone())
    } else {
        Ok(input.to_string())
    }
}

fn print_header(field: &FLD) {
    println!("=== Field: {} ===", field.name);
    println!(
        "Entities: {}  Models: {}  Dialogs: {}  Script arena: {} bytes",
        field.entities.len(),
        field.models.len(),
        field.dialogs.len(),
        field.script_arena.len(),
    );
    println!();
}

fn print_dialogs(field: &FLD) {
    if field.dialogs.is_empty() {
        return;
    }

    println!("--- Dialogs ---");
    for (i, dialog) in field.dialogs.iter().enumerate() {
        // Replace newlines in dialog text with a visible marker for readability.
        let text = format!("{dialog}");
        let escaped = text.replace('\n', "\\n");
        println!("[{i:3}] {escaped}");
    }
    println!();
}

fn print_entities(field: &FLD) {
    println!("--- Entities ---");
    for (i, entity) in field.entities.iter().enumerate() {
        // Determine the range of distinct script offsets to show which
        // slots actually have unique code.
        let first_offset = entity.script_entry_offsets[0];
        let unique_count = entity
            .script_entry_offsets
            .iter()
            .filter(|o| **o != first_offset)
            .count()
            + 1;

        // Find the associated model index if any. Models are assigned in
        // order of the Char opcode, but for display purposes show the
        // entity's position among the first N entities where N = model count.
        let model_info = if i < field.models.len() {
            let model = &field.models[i];
            format!("  model={}({})", i, model.name)
        } else {
            String::new()
        };

        println!(
            "  [{i:2}] \"{name}\"{model_info}  scripts={unique_count} distinct entry points",
            name = entity.name,
        );

        // Print script slot offsets in a compact table.
        print!("       offsets:");
        for (slot, offset) in entity.script_entry_offsets.iter().enumerate() {
            if slot % 8 == 0 && slot > 0 {
                print!("\n               ");
            }
            match offset {
                Some(offset) => print!(" {slot:2}={offset:04X}"),
                None => print!(" {slot:2}=INVALID"),
            }
        }
        println!();
    }
    println!();
}

fn print_scripts(field: &FLD) {
    let boundaries = collect_script_boundaries(field);

    println!("--- Scripts ---");
    for (entity_index, entity) in field.entities.iter().enumerate() {
        // Collect unique script offsets for this entity so we only
        // disassemble each distinct block once, annotated with which
        // slots map to it.
        let mut seen_offsets: Vec<(u16, Vec<u8>)> = Vec::new();
        for (slot, offset) in entity.script_entry_offsets.iter().enumerate() {
            let Some(offset) = offset else {
                continue;
            };
            if let Some(entry) = seen_offsets.iter_mut().find(|(o, _)| *o == *offset) {
                entry.1.push(slot as u8);
            } else {
                seen_offsets.push((*offset, vec![slot as u8]));
            }
        }

        for (offset, slots) in &seen_offsets {
            let script_start = usize::from(*offset);
            let script_end = boundaries
                .iter()
                .copied()
                .filter(|o| *o > script_start)
                .min()
                .unwrap_or(field.script_arena.len());

            let script_bytes = match field.script_arena.get(script_start..script_end) {
                Some(bytes) => bytes,
                None => continue,
            };

            // Skip trivially empty scripts (just a Ret or empty slice).
            if script_bytes.is_empty() {
                continue;
            }
            if script_bytes.len() == 1 && script_bytes[0] == 0x00 {
                continue;
            }

            let slot_list: Vec<String> = slots.iter().map(|s| format!("{s}")).collect();
            println!(
                "entity {entity_index} (\"{name}\") script [{slots}] @ {script_start:04X}:",
                name = entity.name,
                slots = slot_list.join(","),
            );

            disassemble_script(script_bytes, script_start);
            println!();
        }
    }
}

/// Disassembles a script byte slice and prints each opcode.
fn disassemble_script(script: &[u8], base_offset: usize) {
    let mut cursor = Cursor::new(script);
    while (cursor.position() as usize) < script.len() {
        let local_offset = cursor.position() as usize;
        let offset = base_offset + local_offset;
        match FieldOpcode::read_options(&mut cursor, Endian::Little, ()) {
            Ok(opcode) => {
                let next = cursor.position() as usize;
                let size = next.saturating_sub(local_offset);
                println!("  {offset:04X} (+{size:02X}) {opcode:?}");
            }
            Err(error) => {
                println!("  {offset:04X} decode error: {error}");
                break;
            }
        }
    }
}

/// Collects sorted unique script entry offsets from all entities.
fn collect_script_boundaries(field: &FLD) -> Vec<usize> {
    let mut boundaries: Vec<usize> = field
        .entities
        .iter()
        .flat_map(|entity| entity.script_entry_offsets.iter().flatten().cloned())
        .map(usize::from)
        .filter(|offset| *offset <= field.script_arena.len())
        .collect();
    boundaries.sort_unstable();
    boundaries.dedup();
    boundaries
}
