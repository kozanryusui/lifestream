//! Executes installation-backed AI scripts against a deterministic console host.
//!
//! The caller selects an arena, actor, script group and invocation order. The
//! console retains scratch, aliases and host memory across repeated invocations.
//! Fixture writes let callers inspect branches without running the game.

mod cli;
mod fixture;
mod host;

use crate::data::DataPath;

use cli::Arena;
pub use cli::Options;

use lifestream_vm_battle::{
    actor::ActorSlot, memory::MemoryAccess, party::PartyGroup, BattleVm, Invocation,
};

use anyhow::{ensure, Context, Result};
use std::num::NonZeroU32;

/// Loads an arena and executes the requested invocation sequence with operation traces.
pub fn run(args: Options, data: &DataPath) -> Result<()> {
    ensure!(args.seed != 0, "console random seed must be nonzero");
    ensure!(
        args.kind.iter().all(|kind| *kind < 16),
        "script kinds must lie within zero through fifteen"
    );
    ensure!(args.repeat > 0, "console repeat count must be nonzero");
    let limit = NonZeroU32::new(args.limit).context("instruction limit must be nonzero")?;
    let actor = ActorSlot::try_from(match args.actor {
        Some(index) => index,
        None => match args.arena {
            Arena::Party => 0,
            Arena::Enemy => 4,
            Arena::Formation => 3,
        },
    })?;
    let vfs = data.vfs()?;
    let (program, mut host) = fixture::load(&vfs, &args)?;
    let party = if matches!(args.arena, Arena::Party) {
        Some(PartyGroup::try_from(args.group)?)
    } else {
        None
    };
    let mut vm = BattleVm::default();
    println!(
        "fixture: neutral affinities, HP 1000, MP 100, level 10, seed {}",
        args.seed
    );
    for pass in 0..args.repeat {
        for kind in &args.kind {
            let selected = match &party {
                Some(group) => Some(vm.resolve_party_group(group)?),
                None => None,
            };
            let group = match &selected {
                Some(group) => usize::from(group),
                None => args.group,
            };
            let Some(script) = program.script(group, usize::from(*kind)) else {
                println!("pass {pass}, group {group}, kind {kind}: absent");
                continue;
            };
            if !matches!(args.arena, Arena::Formation) {
                let lane = usize::from(&actor);
                let party_side = 0x0007;
                let enemy_side = 0x03f0;
                let (same, opponent) = if lane < 3 {
                    (party_side, enemy_side)
                } else {
                    (enemy_side, party_side)
                };
                for (byte, value) in [
                    (0x0a, party_side | enemy_side),
                    (0x0c, 1 << lane),
                    (0x0e, opponent),
                    (0x10, same),
                    (0x12, 0),
                    (0x14, opponent),
                    (0x16, 0),
                    (0x18, party_side),
                    (0x1a, enemy_side),
                    (0x1c, party_side | enemy_side),
                ] {
                    MemoryAccess::Word { byte }.write(&mut host.memory.globals, value)?;
                }
            }
            for operands in args.global.chunks_exact(3) {
                fixture::fixture_write(&mut host.memory.globals, operands, 0x2000)?;
            }
            let count = vm.run(
                &Invocation {
                    script,
                    actor,
                    party_group: selected,
                },
                &mut host,
                limit,
            )?;
            println!("pass {pass}, group {group}, kind {kind}: {count} instructions");
        }
    }
    Ok(())
}
