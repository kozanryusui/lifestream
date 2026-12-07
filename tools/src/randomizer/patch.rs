//! Applies field patches to a data set and reports the result.
//!
//! For each patch file the command loads the patch's field from the data set,
//! prints the fingerprint of every entity the patch names, applies the patch
//! and prints the reward dialogs and the decoded code of the patched
//! entities. A failing patch fails the command.
//!
//! With `--update`, the command adds the fingerprints of the data set to the
//! `.accept` lines of the patch file before it applies the patch, so one run
//! per release and language collects every accepted version.

use crate::data::DataPath;

use super::compare::language;
use anyhow::{bail, Context, Result};
use clap::Args;
use lifestream_formats::FLD;
use lifestream_lang::field::patch::{self, decode_entity, entity_index, fingerprint, Patch};
use lifestream_vfs::{VFSPath, STEAM, VFS};
use lifestream_vm_field::ParsedArena;
use std::fs;
use std::path::PathBuf;

/// Patch command line arguments.
#[derive(Args)]
pub struct Options {
    /// Patch files to apply.
    #[arg(required = true)]
    patches: Vec<PathBuf>,
    /// Language of the data set: `en`, `fr`, `de`, `es` or `ja`.
    #[arg(long, default_value = "en")]
    language: String,
    /// Adds the fingerprints of this data set to the `.accept` lines of each patch.
    #[arg(long)]
    update: bool,
}

/// Applies the patches and prints the results.
pub fn run(args: Options, data: &DataPath) -> Result<()> {
    let vfs = VFS::localized(&data.data_path, &STEAM, language(&args.language)?)?;
    let set = format!("{} {}", data.data_path.display(), args.language);
    let mut failures = 0;
    for path in &args.patches {
        let text =
            fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        let patch = patch::parse(path.clone(), text.clone())?;
        let mut field =
            vfs.get_parsed::<FLD>(&VFSPath::from(format!("ff7/data/field/{}", patch.field)))?;
        println!("== {} ({})", path.display(), patch.field);
        let found = fingerprints(&patch, &field)?;
        for (entity, value) in &found {
            println!("fingerprint {entity} {value:016x}");
        }
        let patch = match args.update {
            true => {
                let updated = with_accepted(&text, &patch, &found, &set);
                fs::write(path, &updated)?;
                patch::parse(path.clone(), updated)?
            }
            false => patch,
        };
        match patch::apply(&patch, &mut field, &|other| {
            vfs.get_parsed::<FLD>(&VFSPath::from(format!("ff7/data/field/{other}")))
        }) {
            Ok(applied) => {
                for reward in &applied.rewards {
                    let kind = match reward.template {
                        Some(_) => "templated",
                        None => "received",
                    };
                    println!("reward {} dialog {} {kind}", reward.entity, reward.dialog);
                }
                for hint in &applied.hints {
                    println!("hint {} dialog {}", hint.entity, hint.dialog);
                }
                for menu in &applied.menus {
                    println!("menu dialog {}", menu.dialog);
                }
                print_patched(&patch, &field)?;
            }
            Err(error) => {
                failures += 1;
                println!("FAILED {error:#}");
            }
        }
    }
    if failures > 0 {
        bail!("{failures} patches failed");
    }
    Ok(())
}

/// Returns the fingerprint of each entity of the field that the patch
/// changes; new entities have none.
fn fingerprints(patch: &Patch, field: &FLD) -> Result<Vec<(String, u64)>> {
    let mut found = Vec::new();
    for entity_patch in patch
        .entities
        .iter()
        .filter(|entity_patch| !entity_patch.new)
    {
        let index = entity_index(field, &entity_patch.name)
            .with_context(|| format!("field {} entity {}", patch.field, entity_patch.name))?;
        let ops = decode_entity(field, index)?;
        found.push((entity_patch.name.clone(), fingerprint(&ops)));
    }
    Ok(found)
}

/// Returns the patch text with an `.accept` line for every new fingerprint.
fn with_accepted(text: &str, patch: &Patch, found: &[(String, u64)], set: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let insert_at = lines
        .iter()
        .rposition(|line| line.starts_with(".accept") || line.starts_with(".field"))
        .map_or(lines.len(), |index| index + 1);
    let new: Vec<String> = found
        .iter()
        .filter(|(entity, value)| !patch.accept.contains(&(entity.clone(), *value)))
        .map(|(entity, value)| format!(".accept {entity} {value:016x} # {set}"))
        .collect();
    for (offset, line) in new.into_iter().enumerate() {
        lines.insert(insert_at + offset, line);
    }
    lines.join("\n") + "\n"
}

/// Prints the decoded code of the patched entities.
fn print_patched(patch: &Patch, field: &FLD) -> Result<()> {
    let arena = ParsedArena::from_entities_and_bytecode(&field.entities, &field.script_arena)?;
    arena.validate_jump_targets()?;
    for entity_patch in &patch.entities {
        let Some(entity) = entity_index(field, &entity_patch.name)
            .ok()
            .and_then(|index| field.entities.get(index))
        else {
            continue;
        };
        let Some(start) = entity
            .script_entry_offsets
            .iter()
            .flatten()
            .map(|offset| usize::from(*offset))
            .min()
        else {
            continue;
        };
        println!("-- {} slots {:?}", entity.name, entity.script_entry_offsets);
        for pc in 0..arena.len() {
            if let Some((offset, opcode)) = arena.get(pc) {
                if *offset >= start {
                    println!("  {offset:04X} {opcode:?}");
                }
            }
        }
    }
    Ok(())
}
