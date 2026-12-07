//! Inspects shipped world programs through the production decoder.
//!
//! This tool reports reachable instruction counts and optionally prints the event
//! directory, word PCs, opcodes, and typed operands. It performs no native world
//! operations.

use crate::data::DataPath;

use anyhow::Result;
use clap::Args;
use lifestream_formats::world::{events::key::WorldEventKey, WorldEvents};
use lifestream_vm_world::WorldProgram;

/// Selects the source data and listing verbosity.
#[derive(Args)]
pub struct Options {
    /// Inspects all three world resource families.
    #[arg(long)]
    all: bool,
    /// Prints the event directory, then each decoded instruction and its original word address.
    #[arg(long)]
    listing: bool,
}

/// Validates selected programs and prints their coverage without executing scripts.
pub fn run(args: Options, data: &DataPath) -> Result<()> {
    let vfs = data.vfs()?;
    let families: &[u8] = if args.all { &[0, 2, 3] } else { &[0] };
    for family in families {
        let source: WorldEvents = vfs.get_parsed(format!("ff7/data/wm/wm{family}.ev"))?;
        let program = WorldProgram::compile(source)?;
        println!(
            "wm{family}: entries={} instructions={} maximum_stack={}",
            program.entries().count(),
            program.listing().count(),
            program.maximum_stack
        );
        if args.listing {
            for (key, pc) in program.entries() {
                println!("entry {:?} -> {pc:04x}", WorldEventKey::from(*key));
            }
            for (pc, instruction) in program.listing() {
                println!(
                    "{pc:04x}: {:03x} {:?}",
                    instruction.opcode, instruction.instruction
                );
            }
        }
    }
    Ok(())
}
