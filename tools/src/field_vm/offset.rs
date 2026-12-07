//! Inspects and decodes the script slice containing a byte offset.

use crate::data::DataPath;

use anyhow::{anyhow, Result};
use binrw::{BinRead, Endian};
use clap::Args;
use lifestream_formats::FLD;
use lifestream_vfs::VFSPath;
use lifestream_vm_field::{FieldOpcode, ScriptIndex};
use std::io::Cursor;

/// CLI arguments for offset inspection.
#[derive(Args)]
pub struct Options {
    /// Field file name (for example: `md1stin`).
    #[arg(short, long)]
    field: String,

    /// Absolute byte offset in the field script arena.
    #[arg(short, long)]
    offset: usize,
}

/// Prints the script slice that contains the selected offset.
pub fn run(args: Options, data: &DataPath) -> Result<()> {
    let vfs = data.vfs()?;
    let field_path = VFSPath::from(format!("ff7/data/field/{}", args.field));
    let field = vfs.get_parsed::<FLD>(&field_path)?;

    if args.offset >= field.script_arena.len() {
        return Err(anyhow!(
            "offset out of range: {} >= {}",
            args.offset,
            field.script_arena.len()
        ));
    }

    let boundaries = collect_script_boundaries(&field);
    let start = boundaries
        .iter()
        .copied()
        .filter(|candidate| *candidate <= args.offset)
        .max()
        .unwrap_or(0);
    let end = boundaries
        .iter()
        .copied()
        .filter(|candidate| *candidate > start)
        .min()
        .unwrap_or(field.script_arena.len());

    let script = field
        .script_arena
        .get(start..end)
        .ok_or_else(|| anyhow!("failed to build script slice at start offset {start}"))?;

    println!(
        "field={} requested_offset={} start={} end={} bytes={}",
        field.name,
        args.offset,
        start,
        end,
        script.len()
    );

    let owners = collect_entry_owners(&field, start);
    if owners.is_empty() {
        println!("entry owners: <none>");
    } else {
        println!("entry owners:");
        for owner in owners {
            println!(
                "  entity={}({}) script={} start={}",
                owner.0,
                owner.1,
                owner.2.as_u8(),
                start
            );
        }
    }

    print_hex(script, start, args.offset);

    let mut cursor = Cursor::new(script);
    while (cursor.position() as usize) < script.len() {
        let local_offset = cursor.position() as usize;
        let offset = start + local_offset;
        match FieldOpcode::read_options(&mut cursor, Endian::Little, ()) {
            Ok(opcode) => {
                let next = cursor.position() as usize;
                let marker = if args.offset >= offset && args.offset < start + next {
                    "*"
                } else {
                    " "
                };
                println!(
                    "{} {offset:04X} (+{:02}) {:?}",
                    marker,
                    next.saturating_sub(local_offset),
                    opcode
                );
            }
            Err(error) => {
                println!("decode error at byte {offset}: {error}");
                break;
            }
        }
    }

    Ok(())
}

/// Collects sorted unique script entry offsets from all entities.
fn collect_script_boundaries(field: &FLD) -> Vec<usize> {
    let mut boundaries = field
        .entities
        .iter()
        .flat_map(|entity| entity.script_entry_offsets.iter().flatten().cloned())
        .map(usize::from)
        .filter(|offset| *offset <= field.script_arena.len())
        .collect::<Vec<usize>>();
    boundaries.sort_unstable();
    boundaries.dedup();
    boundaries
}

/// Returns all entity/script slots that start at `target_offset`.
fn collect_entry_owners(field: &FLD, target_offset: usize) -> Vec<(usize, String, ScriptIndex)> {
    let mut owners = Vec::<(usize, String, ScriptIndex)>::new();
    for (entity_index, entity) in field.entities.iter().enumerate() {
        for (script_index, script_offset) in entity.script_entry_offsets.iter().enumerate() {
            if script_offset.is_some_and(|offset| usize::from(offset) == target_offset) {
                let Ok(script_index_raw) = u8::try_from(script_index) else {
                    continue;
                };

                owners.push((
                    entity_index,
                    entity.name.clone(),
                    ScriptIndex::from_u8(script_index_raw),
                ));
            }
        }
    }
    owners
}

fn print_hex(bytes: &[u8], start_offset: usize, highlight_offset: usize) {
    for (line_index, chunk) in bytes.chunks(16).enumerate() {
        let base = start_offset + line_index * 16;
        let marker = if highlight_offset >= base && highlight_offset < base + chunk.len() {
            "*"
        } else {
            " "
        };
        print!("{} {base:04X}: ", marker);
        for byte in chunk {
            print!("{byte:02X} ");
        }
        println!();
    }
}
