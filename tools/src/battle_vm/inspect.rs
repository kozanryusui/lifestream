//! Compiles party and scene AI arenas and prints source instruction listings.
//!
//! The tool loads game data through the VFS and the format parsers. Compilation
//! checks every declared entry's reachable bytecode. Optional listings retain
//! group, kind, arena address and script-relative byte counters.

use crate::data::DataPath;

use lifestream_vm_battle::{instruction::Instruction, BattleProgram};

use anyhow::{Context, Result};
use clap::Args;
use lifestream_formats::battle::{AiArenaLayout, AiScriptArena};
use lifestream_formats::common::text::{Battle, Text};
use lifestream_formats::{Kernel1, Scene};
use lifestream_vfs::VFSPath;
use std::collections::BTreeSet;

/// Selects game data, arena scope and listing detail.
#[derive(Args)]
pub struct Options {
    /// Scene collection index; absence compiles all collections.
    #[arg(long, conflicts_with = "party_only")]
    collection: Option<usize>,
    /// Limits compilation to kernel party AI.
    #[arg(long)]
    party_only: bool,
    /// Prints typed instructions for every selected group and kind.
    #[arg(long)]
    listing: bool,
    /// Decodes inline battle text and prints its retained substitution values.
    #[arg(long)]
    text: bool,
}

/// Compiles declared arenas and returns an error for invalid reachable bytecode.
pub fn run(args: Options, data: &DataPath) -> Result<()> {
    let vfs = data.vfs()?;
    let kernel: Kernel1 = vfs.get_parsed(VFSPath::from("ff7/data/lang-en/kernel/kernel.bin"))?;
    let party = AiScriptArena::from_bytes(&kernel.character_ai_data, &AiArenaLayout::Party)?;
    report("party", party, args.listing, args.text)?;
    if args.party_only {
        return Ok(());
    }
    let scene: Scene = vfs.get_parsed(VFSPath::from("ff7/data/lang-en/battle/scene.bin"))?;
    if let Some(index) = args.collection {
        scene
            .battle_collections
            .get(index)
            .context("selected collection does not exist")?;
    }
    for (index, collection) in scene.battle_collections.iter().enumerate() {
        if args.collection.is_some_and(|selected| selected != index) {
            continue;
        }
        let formation = AiScriptArena::from_parts(
            &collection.formation_script_offsets,
            &collection.formation_script_data,
            &AiArenaLayout::Formation,
        )?;
        report(
            &format!("collection {index} formation"),
            formation,
            args.listing,
            args.text,
        )?;
        let enemy = AiScriptArena::from_parts(
            &collection.enemy_script_offsets,
            &collection.enemy_script_data,
            &AiArenaLayout::Enemy,
        )?;
        report(
            &format!("collection {index} enemy"),
            enemy,
            args.listing,
            args.text,
        )?;
    }
    Ok(())
}

/// Prints selector counts, byte-counter listings and inline text for an arena.
fn report(label: &str, arena: AiScriptArena, listing: bool, text: bool) -> Result<()> {
    let program = BattleProgram::compile(arena).with_context(|| label.to_owned())?;
    let mut unique = BTreeSet::new();
    let mut instructions = 0;
    for (_, _, script) in program.entries() {
        if unique.insert(script.source_offset) {
            instructions += script.listing().count();
            if text {
                for (pc, entry) in script.listing() {
                    if let Instruction::Text { bytes } = &entry.instruction {
                        let expanded = Text::<Battle>::decompress(bytes, bytes, 0)?;
                        let decoded = Text::<Battle>::parse(&expanded)
                            .with_context(|| format!("{label} text at {pc:#x}"))?;
                        println!("  text {:#x}+{pc:#x}: {decoded}", script.source_offset);
                    }
                }
            }
        }
    }
    println!(
        "{label}: {} selectors, {} distinct scripts, {instructions} instructions",
        program.entries().count(),
        unique.len()
    );
    if listing {
        for (group, kind, script) in program.entries() {
            println!(
                "group {group}, kind {kind}, arena entry {:#x}",
                script.source_offset
            );
            for (pc, entry) in script.listing() {
                println!(
                    "  {pc:#06x} [{:#04x}]: {:?}",
                    entry.opcode, entry.instruction
                );
            }
        }
    }
    Ok(())
}
