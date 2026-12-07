//! Inspects and decodes a script entry slice from a field script arena.

use crate::data::DataPath;

use anyhow::{anyhow, Result};
use binrw::{BinRead, Endian};
use clap::Args;
use lifestream_formats::FLD;
use lifestream_vfs::VFSPath;
use lifestream_vm_field::{FieldOpcode, ScriptIndex};
use std::io::Cursor;

/// CLI arguments for script inspection.
#[derive(Args)]
pub struct Options {
    /// Field file name (for example: `md1stin`).
    #[arg(short, long)]
    field: String,

    /// Entity index in the field.
    #[arg(short, long)]
    entity: usize,

    /// Script index in the entity.
    #[arg(short, long)]
    script: u8,
}

/// Prints the selected entity script slot.
pub fn run(args: Options, data: &DataPath) -> Result<()> {
    let vfs = data.vfs()?;
    let field_path = VFSPath::from(format!("ff7/data/field/{}", args.field));
    let field = vfs.get_parsed::<FLD>(&field_path)?;

    let entity = field
        .entities
        .get(args.entity)
        .ok_or_else(|| anyhow!("entity index out of range: {}", args.entity))?;
    let script_index = ScriptIndex::from_u8(args.script);
    let raw_offset = entity.script_entry_offsets[script_index.as_index()]
        .ok_or_else(|| anyhow!("script entry is outside the field arena"))?;
    let script_start = usize::from(raw_offset);
    if script_start > field.script_arena.len() {
        return Err(anyhow!(
            "script offset out of range: {} > {}",
            script_start,
            field.script_arena.len()
        ));
    }

    let boundaries = collect_script_boundaries(&field);
    let script_end = boundaries
        .iter()
        .copied()
        .filter(|offset| *offset > script_start)
        .min()
        .unwrap_or(field.script_arena.len());
    let script = field
        .script_arena
        .get(script_start..script_end)
        .ok_or_else(|| anyhow!("failed to build script slice at offset {script_start}"))?;

    println!(
        "field={} entity={}({}) script={} start={} end={} bytes={}",
        field.name,
        args.entity,
        entity.name,
        script_index.as_u8(),
        script_start,
        script_end,
        script.len()
    );
    print_hex(script, script_start);

    let mut cursor = Cursor::new(script);
    while (cursor.position() as usize) < script.len() {
        let local_offset = cursor.position() as usize;
        let offset = script_start + local_offset;
        match FieldOpcode::read_options(&mut cursor, Endian::Little, ()) {
            Ok(opcode) => {
                let next = cursor.position() as usize;
                println!(
                    "{offset:04X} (+{:02}) {:?}",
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

fn print_hex(bytes: &[u8], start_offset: usize) {
    for (line_index, chunk) in bytes.chunks(16).enumerate() {
        let base = start_offset + line_index * 16;
        print!("{base:04X}: ");
        for byte in chunk {
            print!("{byte:02X} ");
        }
        println!();
    }
}
