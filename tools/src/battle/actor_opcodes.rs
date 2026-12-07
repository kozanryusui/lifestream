//! Counts actor-stream opcode use across all split actor `.B` members.
//!
//! The tool reads every four-letter `??ab` member in the battle directory and
//! decodes each main stream linearly from its entry. Decoding stops at a stream
//! end, a restart, a marker jump or a decode failure, so branch targets reached
//! only through control flow can be missed. Battle stage members have no stream
//! table and are skipped. The output is a markdown table of opcodes with their
//! decoded variant, site count and the first members using it. Enemy members show
//! the enemy name from `scene.bin`.

use crate::data::DataPath;

use anyhow::Result;
use clap::Args;
use lifestream_formats::{
    battle::{
        decode_actor_instruction, ActorInstruction, ActorScriptLayout, ActorScripts, StreamSlot,
    },
    Scene,
};
use lifestream_vfs::VFSPath;
use std::collections::{BTreeMap, HashMap};

/// Members listed per opcode.
const EXAMPLES: usize = 6;

/// Command-line options for the opcode survey.
#[derive(Args)]
pub struct Options {}

/// Usage of a single opcode across members.
#[derive(Default)]
struct Usage {
    /// Decoded variant name.
    variant: String,
    /// Instruction sites found by the linear scan.
    sites: usize,
    /// Distinct members, in scan order.
    members: Vec<String>,
}

/// Scans the members and prints the opcode table.
pub fn run(_args: Options, data: &DataPath) -> Result<()> {
    let vfs = data.vfs()?;
    let scene = vfs.get_parsed::<Scene>(&VFSPath::from("ff7/data/lang-en/battle/scene.bin"))?;
    // Enemy id n uses the member prefix of n in two base-26 letters, `aa` for 0.
    let mut enemies = HashMap::new();
    for collection in &scene.battle_collections {
        for (id, data) in collection.enemy_ids.iter().zip(&collection.enemy_data) {
            if *id < 26 * 26 {
                let prefix: String = [id / 26, id % 26]
                    .iter()
                    .filter_map(|letter| u8::try_from(*letter).ok())
                    .map(|letter| char::from(b'a' + letter))
                    .collect();
                enemies
                    .entry(prefix)
                    .or_insert_with(|| data.name.to_string().trim().to_string());
            }
        }
    }
    let mut paths: Vec<_> = vfs
        .file_list()
        .filter(|path| {
            let name = path.filename();
            path.parent().ends_with("/battle/") && name.len() == 4 && name.ends_with("ab")
        })
        .cloned()
        .collect();
    paths.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    let mut usage: BTreeMap<u8, Usage> = BTreeMap::new();
    let mut skipped = Vec::new();
    for path in &paths {
        let name = match enemies.get(path.filename().get(..2).unwrap_or_default()) {
            Some(enemy) => format!("{} ({enemy})", path.filename()),
            None => path.filename().to_string(),
        };
        let bytes = vfs.get(path)?;
        // Party members use the long stream table; enemies use the short one.
        let scripts = ActorScripts::from_bytes(&bytes, &ActorScriptLayout::Enemy)
            .or_else(|_| ActorScripts::from_bytes(&bytes, &ActorScriptLayout::Party));
        let Ok(scripts) = scripts else {
            skipped.push(name);
            continue;
        };
        for slot in &scripts.streams {
            let StreamSlot::Entry { offset } = slot else {
                continue;
            };
            let mut pc = 0u8;
            for _ in 0..256 {
                let Ok(entry) = decode_actor_instruction(&scripts.bytes, *offset, pc) else {
                    break;
                };
                if !matches!(entry.instruction, ActorInstruction::PlayMotion { .. }) {
                    let record = usage.entry(entry.opcode).or_default();
                    if record.variant.is_empty() {
                        let text = format!("{:?}", entry.instruction);
                        // Keeps the inner variant name, such as `Movement { operation: MoveY`.
                        record.variant = text
                            .split_once("operation: ")
                            .map_or(text.as_str(), |(_, inner)| inner)
                            .split([' ', '{', '('])
                            .next()
                            .unwrap_or_default()
                            .to_string();
                    }
                    record.sites += 1;
                    if !record.members.contains(&name) {
                        record.members.push(name.clone());
                    }
                }
                // Stream ends, restarts and marker jumps leave linear decoding.
                if matches!(entry.opcode, 0xc1 | 0xee | 0xf1 | 0xfe | 0xff) {
                    break;
                }
                if entry.next_pc <= pc {
                    break;
                }
                pc = entry.next_pc;
            }
        }
    }
    println!("Scanned {} members.", paths.len() - skipped.len());
    if !skipped.is_empty() {
        println!(
            "Skipped members without a valid stream table: {}",
            skipped.join(", ")
        );
    }
    println!();
    println!("| Opcode | Variant | Sites | Members | Examples |");
    println!("| --- | --- | ---: | ---: | --- |");
    for (opcode, record) in &usage {
        let examples: Vec<_> = record.members.iter().take(EXAMPLES).cloned().collect();
        println!(
            "| `{opcode:02x}` | {} | {} | {} | {} |",
            record.variant,
            record.sites,
            record.members.len(),
            examples.join(", ")
        );
    }
    Ok(())
}
