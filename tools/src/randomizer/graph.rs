//! Prints the connections between fields.
//!
//! Each output line is tab-separated:
//!
//! `field  kind  destination  source  conditions`
//!
//! | Kind | Source |
//! | --- | --- |
//! | `exit` | Exit slot of the map section; always active unless a script moves the player away first |
//! | `mapjump` | `MAPJUMP` opcode with the owning entity, slots and offset |
//!
//! Fields print under their maplist names. Destinations with maplist ids 1 to
//! 64 are the world map entries `wm0` to `wm63`; their maplist id selects the
//! world map arrival point.

use super::sites::{conditions, script_of, script_pcs};
use crate::data::DataPath;

use anyhow::Result;
use clap::Args;
use lifestream_formats::{MapList, FLD};
use lifestream_vfs::VFSPath;
use lifestream_vm_field::{FieldOpcode, ParsedArena};
use log::error;

/// Destination field id that marks an unused exit slot.
const UNUSED_EXIT: u16 = 0x7FFF;

/// Graph command line arguments.
#[derive(Args)]
pub struct Options {
    /// Prints only this field.
    #[arg(short, long)]
    field: Option<String>,
}

/// Prints the connections of all fields.
pub fn run(args: Options, data: &DataPath) -> Result<()> {
    let vfs = data.vfs()?;
    let maplist = vfs.get_parsed::<MapList>(&VFSPath::from("ff7/data/field/maplist"))?;
    let name_of = |id: u16| {
        maplist
            .fields
            .get(usize::from(id))
            .cloned()
            .unwrap_or_else(|| format!("#{id}"))
    };

    println!("field\tkind\tdestination\tsource\tconditions");
    for field_name in &maplist.fields {
        if args.field.as_ref().is_some_and(|only| only != field_name) {
            continue;
        }
        let field_path = VFSPath::from(format!("ff7/data/field/{field_name}"));
        if !vfs.file_exists(&field_path) {
            continue;
        }
        let field = vfs.get_parsed::<FLD>(&field_path)?;

        for (slot, exit) in field.raw_exits.iter().enumerate() {
            if exit.destination_field_id == UNUSED_EXIT {
                continue;
            }
            println!(
                "{}\texit\t{}\tslot {slot}\t",
                field_name,
                name_of(exit.destination_field_id)
            );
        }

        if field.entities.is_empty() {
            continue;
        }
        let arena =
            match ParsedArena::from_entities_and_bytecode(&field.entities, &field.script_arena) {
                Ok(arena) => arena,
                Err(err) => {
                    error!("parse failed field={}: {}", field.name, err);
                    continue;
                }
            };
        for pc in 0..arena.len() {
            let Some((offset, FieldOpcode::MapJump { field: target, .. })) = arena.get(pc) else {
                continue;
            };
            let Some(script) = script_of(&field, *offset) else {
                continue;
            };
            let pcs = script_pcs(&arena, &script);
            println!(
                "{}\tmapjump\t{}\t{} [{}] {:#06x}\t{}",
                field_name,
                name_of(*target),
                script.entity,
                script.slots,
                offset,
                conditions(&arena, &pcs, *offset).join(" & ")
            );
        }
    }
    Ok(())
}
