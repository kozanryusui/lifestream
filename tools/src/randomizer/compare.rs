//! Compares the field scripts of two game data sets per entity.
//!
//! The patch base check of the randomizer must accept every supported release
//! and language. This command shows where the entity code of a second data set
//! differs from the base data set:
//!
//! | Class | Meaning |
//! | --- | --- |
//! | `same` | The code bytes of the entity are identical. |
//! | `operands` | The opcode sequence is identical; some operand values differ. |
//! | `structure` | The opcode sequence differs. |
//!
//! The report ends with the opcode variants whose operands differ in
//! `operands` entities and a line per `structure` entity.

use crate::data::DataPath;

use anyhow::{bail, Result};
use clap::Args;
use lifestream_formats::{MapList, FLD};
use lifestream_vfs::{Language, VFSPath, STEAM, VFS};
use lifestream_vm_field::{FieldOpcode, ParsedArena};
use log::error;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

/// Compare command line arguments.
#[derive(Args)]
pub struct Options {
    /// Data set to compare against the base data set from `--data-path`.
    #[arg(long)]
    other: PathBuf,
    /// Language of the base data set: `en`, `fr`, `de`, `es` or `ja`.
    #[arg(long, default_value = "en")]
    language: String,
    /// Language of the other data set.
    #[arg(long, default_value = "en")]
    other_language: String,
    /// Directory that receives the opcode listings of both sides for each `structure` entity.
    #[arg(long)]
    dump_dir: Option<PathBuf>,
}

/// Opcode sequence of an entity with the code bytes it was decoded from.
struct EntityCode {
    name: String,
    bytes: Vec<u8>,
    opcodes: Vec<FieldOpcode>,
}

/// Prints the per-entity differences between the two data sets.
pub fn run(args: Options, data: &DataPath) -> Result<()> {
    let base = VFS::localized(&data.data_path, &STEAM, language(&args.language)?)?;
    let other = VFS::localized(&args.other, &STEAM, language(&args.other_language)?)?;
    let maplist = base.get_parsed::<MapList>(&VFSPath::from("ff7/data/field/maplist"))?;

    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut operand_variants: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut structure = Vec::new();
    for field_name in &maplist.fields {
        let path = VFSPath::from(format!("ff7/data/field/{field_name}"));
        if !base.file_exists(&path) {
            continue;
        }
        if !other.file_exists(&path) {
            *counts.entry("field missing in other").or_default() += 1;
            continue;
        }
        let other_field = match other.get_parsed::<FLD>(&path) {
            Ok(field) => field,
            Err(err) => {
                error!("other data set: {field_name} does not parse: {err}");
                structure.push(format!(
                    "{field_name}\tdoes not parse in the other data set"
                ));
                *counts.entry("field not parsable").or_default() += 1;
                continue;
            }
        };
        let (Some(base_code), Some(other_code)) = (
            entity_code(&base.get_parsed::<FLD>(&path)?),
            entity_code(&other_field),
        ) else {
            *counts.entry("field not decodable").or_default() += 1;
            continue;
        };
        if base_code.len() != other_code.len() {
            structure.push(format!(
                "{field_name}\tentity count {} -> {}",
                base_code.len(),
                other_code.len()
            ));
            *counts.entry("structure").or_default() += 1;
            continue;
        }
        for (index, (a, b)) in base_code.iter().zip(&other_code).enumerate() {
            if a.bytes == b.bytes {
                *counts.entry("same").or_default() += 1;
                continue;
            }
            let same_sequence = a.opcodes.len() == b.opcodes.len()
                && a.opcodes
                    .iter()
                    .zip(&b.opcodes)
                    .all(|(x, y)| x.variant_name() == y.variant_name());
            if !same_sequence {
                *counts.entry("structure").or_default() += 1;
                if let Some(dir) = &args.dump_dir {
                    for (side, code) in [("base", a), ("other", b)] {
                        let listing: String =
                            code.opcodes.iter().map(|op| format!("{op:?}\n")).collect();
                        let path = dir.join(format!("{field_name}.{index}.{side}.txt"));
                        fs::write(&path, listing)?;
                    }
                }
                structure.push(format!(
                    "{field_name}\t{index}({})\t{} -> {} opcodes",
                    a.name,
                    a.opcodes.len(),
                    b.opcodes.len()
                ));
                continue;
            }
            *counts.entry("operands").or_default() += 1;
            for (x, y) in a.opcodes.iter().zip(&b.opcodes) {
                if format!("{x:?}") != format!("{y:?}") {
                    *operand_variants.entry(x.variant_name()).or_default() += 1;
                }
            }
        }
    }

    for (class, count) in &counts {
        println!("{class}\t{count}");
    }
    println!("--- opcodes with differing operands");
    for (variant, count) in &operand_variants {
        println!("{variant}\t{count}");
    }
    println!("--- structure differences");
    for line in &structure {
        println!("{line}");
    }
    Ok(())
}

/// Maps a language code to the VFS language.
pub(super) fn language(code: &str) -> Result<Language> {
    Ok(match code {
        "en" => Language::En,
        "fr" => Language::Fr,
        "de" => Language::De,
        "es" => Language::Es,
        "ja" => Language::Ja,
        _ => bail!("unknown language {code}"),
    })
}

/// Splits the script arena into the code blocks of the entities.
///
/// An entity block runs from its lowest entry offset to the next block start,
/// or to the arena end. Returns `None` when the arena does not decode.
fn entity_code(field: &FLD) -> Option<Vec<EntityCode>> {
    if field.entities.is_empty() {
        return Some(Vec::new());
    }
    let arena = match ParsedArena::from_entities_and_bytecode(&field.entities, &field.script_arena)
    {
        Ok(arena) => arena,
        Err(err) => {
            error!("parse failed field={}: {}", field.name, err);
            return None;
        }
    };
    let starts: Vec<Option<usize>> = field
        .entities
        .iter()
        .map(|entity| {
            entity
                .script_entry_offsets
                .iter()
                .flatten()
                .map(|offset| usize::from(*offset))
                .min()
        })
        .collect();
    let mut sorted: Vec<usize> = starts.iter().flatten().copied().collect();
    sorted.sort_unstable();
    sorted.dedup();

    let mut code = Vec::new();
    for (entity, start) in field.entities.iter().zip(&starts) {
        let Some(start) = *start else {
            code.push(EntityCode {
                name: entity.name.clone(),
                bytes: Vec::new(),
                opcodes: Vec::new(),
            });
            continue;
        };
        let end = sorted
            .iter()
            .copied()
            .find(|offset| *offset > start)
            .unwrap_or(field.script_arena.len());
        let opcodes = (0..arena.len())
            .filter_map(|pc| arena.get(pc))
            .filter(|(offset, _)| (start..end).contains(offset))
            .map(|(_, opcode)| opcode.clone())
            .collect();
        code.push(EntityCode {
            name: entity.name.clone(),
            bytes: field.script_arena.get(start..end)?.to_vec(),
            opcodes,
        });
    }
    Some(code)
}
