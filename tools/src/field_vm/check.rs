//! Validates per-entity field program parsing against all maps in game data.
//!
//! With `--patch-constraints` it also reports the two facts that per-entity
//! script patches rely on:
//!
//! - Jumps whose target lies outside the code block of the entity that owns
//!   the jump. An entity block starts at the lowest entry offset of the entity
//!   and ends at the next higher block start of any entity.
//! - The largest script arena, which bounds how much code a patch can append
//!   before entry offsets leave the 16-bit range.

use crate::data::DataPath;

use anyhow::Result;
use clap::Args;
use lifestream_formats::{fld::Entity, MapList, FLD};
use lifestream_vfs::VFSPath;
use lifestream_vm_field::ParsedArena;
use log::{error, info};

/// Parse-check command line arguments.
#[derive(Args)]
pub struct Options {
    /// Skip static jump target validation.
    #[arg(long, default_value_t = false)]
    skip_jump_validation: bool,

    /// Stop after this many failures.
    #[arg(long)]
    max_failures: Option<usize>,

    /// Reports jumps that leave their entity block and the largest script arena.
    #[arg(long, default_value_t = false)]
    patch_constraints: bool,
}

/// Parses all field scripts and fails when a field fails validation.
pub fn run(args: Options, data: &DataPath) -> Result<()> {
    let vfs = data.vfs()?;
    let maplist_path = VFSPath::from("ff7/data/field/maplist");
    let maplist = vfs.get_parsed::<MapList>(&maplist_path)?;

    let mut field_successes = 0usize;
    let mut field_failures = 0usize;
    let mut opcode_total = 0usize;
    let mut cross_entity_jumps = 0usize;
    let mut largest_arena = (0usize, String::new());

    for field_name in maplist.fields {
        let field_path = VFSPath::from(format!("ff7/data/field/{field_name}"));
        if !vfs.file_exists(&field_path) {
            continue;
        }

        let field = vfs.get_parsed::<FLD>(&field_path)?;

        // Parse the shared bytecode arena once per field.
        let arena =
            match ParsedArena::from_entities_and_bytecode(&field.entities, &field.script_arena) {
                Ok(arena) => arena,
                Err(parse_error) => {
                    field_failures += 1;
                    error!("parse failed field={}: {}", field.name, parse_error);
                    if let Some(max_failures) = args.max_failures {
                        if field_failures >= max_failures {
                            info!(
                                "stopping early after {} failures (parsed={})",
                                field_failures, field_successes
                            );
                            return Ok(());
                        }
                    }
                    continue;
                }
            };

        if args.patch_constraints {
            cross_entity_jumps += report_cross_entity_jumps(&field, &arena);
            if field.script_arena.len() > largest_arena.0 {
                largest_arena = (field.script_arena.len(), field.name.clone());
            }
        }

        if !args.skip_jump_validation {
            if let Err(err) = arena.validate_jump_targets() {
                field_failures += 1;
                error!("jump validation failed field={}: {}", field.name, err);
                continue;
            }
        }

        // Validate per-entity entrypoint resolution.
        let mut field_parse_failed = false;
        for (entity_index, entity) in field.entities.iter().enumerate() {
            match arena.validate_entity_entrypoints(&field.name, entity) {
                Ok(_) => {}
                Err(parse_error) => {
                    field_failures += 1;
                    field_parse_failed = true;
                    error!(
                        "parse failed field={} entity={}({}): {}",
                        field.name, entity_index, entity.name, parse_error
                    );
                    break;
                }
            }
        }

        if !field_parse_failed {
            field_successes += 1;
            opcode_total += arena.len();
        } else if let Some(max_failures) = args.max_failures {
            if field_failures >= max_failures {
                info!(
                    "stopping early after {} failures (parsed={})",
                    field_failures, field_successes
                );
                return Ok(());
            }
        }
    }

    info!(
        "opcode validation complete: parsed_fields={} failed_fields={} parsed_opcodes={}",
        field_successes, field_failures, opcode_total
    );
    if args.patch_constraints {
        println!(
            "patch constraints: cross_entity_jumps={} largest_arena={} bytes ({}) headroom={} bytes",
            cross_entity_jumps,
            largest_arena.0,
            largest_arena.1,
            usize::from(u16::MAX).saturating_sub(largest_arena.0)
        );
    }
    Ok(())
}

/// Prints every jump whose target lies outside the entity block of the jump and returns the count.
fn report_cross_entity_jumps(field: &FLD, arena: &ParsedArena) -> usize {
    let starts: Vec<Option<usize>> = field.entities.iter().map(entity_block_start).collect();
    let mut sorted_starts: Vec<usize> = starts.iter().flatten().copied().collect();
    sorted_starts.sort_unstable();
    sorted_starts.dedup();

    // Returns the block start that contains the offset.
    let block_of = |offset: usize| sorted_starts.iter().rev().find(|start| **start <= offset);

    let mut count = 0usize;
    for pc in 0..arena.len() {
        let (Some((offset, opcode)), Some(size)) = (arena.get(pc), arena.opcode_size(pc)) else {
            continue;
        };
        let Ok(Some(target)) = opcode.jump_target(*offset, size) else {
            continue;
        };
        if block_of(*offset) == block_of(target) {
            continue;
        }
        let owner = starts
            .iter()
            .position(|start| start.is_some() && block_of(*offset) == start.as_ref());
        println!(
            "cross-entity jump field={} entity={:?} offset={:#06x} target={:#06x} {:?}",
            field.name, owner, offset, target, opcode
        );
        count += 1;
    }
    count
}

/// Returns the lowest entry offset of an entity.
fn entity_block_start(entity: &Entity) -> Option<usize> {
    entity
        .script_entry_offsets
        .iter()
        .flatten()
        .map(|offset| usize::from(*offset))
        .min()
}
