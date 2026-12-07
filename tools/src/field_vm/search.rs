//! Searches all field scripts for occurrences of a specific opcode.
//!
//! Iterates every field in the game data, parses the shared script arena once
//! per field, and prints every unique instance of the requested opcode with
//! its operands, field name, and the entity/script that owns it.
//!
//! Because FF7 entities share a single bytecode arena, an opcode at a given
//! byte offset may be reachable from multiple entities. This tool attributes
//! each opcode to the entity whose script entrypoint is closest (i.e. the
//! tightest enclosing script).

use crate::data::DataPath;

use anyhow::Result;
use clap::Args;
use lifestream_formats::{fld::ENTITY_SCRIPT_COUNT, MapList, FLD};
use lifestream_vfs::VFSPath;
use lifestream_vm_field::{ParsedArena, ScriptIndex};
use log::error;

/// CLI arguments for opcode search.
#[derive(Args)]
pub struct Options {
    /// Opcode variant name to search for (case-insensitive, e.g. `solid`, `Menu`).
    #[arg(short, long)]
    opcode: String,
    /// Also prints the raw instruction bytes in hexadecimal.
    #[arg(long)]
    raw: bool,
}

/// Prints every use of the selected opcode variant.
pub fn run(args: Options, data: &DataPath) -> Result<()> {
    let needle = args.opcode.to_lowercase();

    let vfs = data.vfs()?;
    let maplist_path = VFSPath::from("ff7/data/field/maplist");
    let maplist = vfs.get_parsed::<MapList>(&maplist_path)?;

    let mut match_count = 0usize;
    let mut field_count = 0usize;
    let mut parse_failures = 0usize;

    for field_name in &maplist.fields {
        let field_path = VFSPath::from(format!("ff7/data/field/{field_name}"));
        if !vfs.file_exists(&field_path) {
            continue;
        }

        let field = vfs.get_parsed::<FLD>(&field_path)?;
        field_count += 1;

        if field.entities.is_empty() {
            continue;
        }

        // Parse the arena once.
        let arena =
            match ParsedArena::from_entities_and_bytecode(&field.entities, &field.script_arena) {
                Ok(arena) => arena,
                Err(err) => {
                    parse_failures += 1;
                    error!("parse failed field={}: {}", field.name, err);
                    continue;
                }
            };

        // Collect all (entrypoint_offset, entity_index, entity_name,
        // script_slot) sorted by offset descending for quick lookup.
        let entrypoints = collect_entrypoints(&field);

        for pc in 0..arena.len() {
            let Some((offset, opcode)) = arena.get(pc) else {
                continue;
            };

            if opcode.variant_name().to_lowercase() != needle {
                continue;
            }

            let (entity_label, script_label) = find_owner(&entrypoints, *offset);
            let raw = if args.raw {
                // The next opcode's offset ends this instruction; the last one ends the arena.
                let end = arena
                    .get(pc + 1)
                    .map_or(field.script_arena.len(), |(next, _)| *next)
                    .min(field.script_arena.len());
                let bytes = field.script_arena.get(*offset..end).unwrap_or_default();
                let hex: Vec<String> = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
                format!(" raw={}", hex.join(""))
            } else {
                String::new()
            };
            println!(
                "field={} entity={} script={} offset={:#06x}{} {:?}",
                field.name, entity_label, script_label, offset, raw, opcode
            );
            match_count += 1;
        }
    }

    eprintln!(
        "search complete: {} matches across {} fields ({} parse failures)",
        match_count, field_count, parse_failures
    );
    Ok(())
}

/// A script entrypoint record.
struct EntryRecord {
    offset: usize,
    entity_index: usize,
    entity_name: String,
    script_slot: ScriptIndex,
}

/// Collects all script entrypoints, sorted by offset descending.
fn collect_entrypoints(field: &FLD) -> Vec<EntryRecord> {
    let mut entries = Vec::new();
    for (entity_index, entity) in field.entities.iter().enumerate() {
        for slot in 0..ENTITY_SCRIPT_COUNT {
            let Ok(slot_raw) = u8::try_from(slot) else {
                continue;
            };
            let script_slot = ScriptIndex::from_u8(slot_raw);
            let Some(offset) = entity.script_entry_offsets[script_slot.as_index()] else {
                continue;
            };
            let offset = usize::from(offset);
            if offset >= field.script_arena.len() {
                continue;
            }
            entries.push(EntryRecord {
                offset,
                entity_index,
                entity_name: entity.name.clone(),
                script_slot,
            });
        }
    }
    // Sort descending by offset so we can find the closest entrypoint first.
    entries.sort_by_key(|b| std::cmp::Reverse(b.offset));
    entries
}

/// Finds the best owner for an opcode at the given byte offset.
///
/// Searches for the entrypoint with the highest offset that is still at or
/// before the opcode. If multiple entities share the same closest entrypoint,
/// picks the one with the lowest entity index. Returns formatted entity and
/// script labels.
fn find_owner(entrypoints: &[EntryRecord], offset: usize) -> (String, String) {
    // Find the highest entrypoint offset <= the opcode offset.
    let best_offset = entrypoints
        .iter()
        .filter(|e| e.offset <= offset)
        .map(|e| e.offset)
        .max();

    let Some(best_offset) = best_offset else {
        return ("?".to_string(), "?".to_string());
    };

    // Collect all entries at this offset, grouped by entity.
    let mut matches: Vec<&EntryRecord> = entrypoints
        .iter()
        .filter(|e| e.offset == best_offset)
        .collect();
    matches.sort_by_key(|e| (e.entity_index, e.script_slot));

    if matches.is_empty() {
        return ("?".to_string(), "?".to_string());
    }

    // Pick the first entity (lowest index).
    let entity_index = matches[0].entity_index;
    let entity_name = &matches[0].entity_name;

    // Collect all script slots for this entity at this entrypoint.
    let slots: Vec<ScriptIndex> = matches
        .iter()
        .filter(|e| e.entity_index == entity_index)
        .map(|e| e.script_slot)
        .collect();

    let entity_label = format!("{entity_index}({entity_name})");
    let script_label = format_slots(&slots);
    (entity_label, script_label)
}

/// Formats a list of script slots as a compact string.
fn format_slots(slots: &[ScriptIndex]) -> String {
    if slots.len() == 1 {
        return slots[0].as_u8().to_string();
    }
    slots
        .iter()
        .map(|s| (*s).as_u8().to_string())
        .collect::<Vec<_>>()
        .join(",")
}
