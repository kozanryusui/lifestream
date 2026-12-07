//! Loads console AI arenas and initializes byte-backed fixture values.
//!
//! Kernel and collection data provide scripts and MP costs. Actors start with
//! neutral affinities, HP 1000, MP 100 and level 10. Caller status overrides apply
//! once; global overrides apply after mask refresh before each invocation.

use super::{
    cli::{Arena, Options},
    host::{ConsoleHost, MemoryImage},
};

use lifestream_vm_battle::{instruction::ValueWidth, memory::MemoryAccess, BattleProgram};

use anyhow::{bail, ensure, Context, Result};
use lifestream_formats::{
    battle::{AiArenaLayout, AiScriptArena},
    Kernel1, Scene,
};
use lifestream_vfs::{VFSPath, VFS};
use std::collections::BTreeMap;

/// Applies a fixture write using source bit-address alignment.
pub(super) fn fixture_write(bytes: &mut [u8], operands: &[u32], base: u32) -> Result<()> {
    let [address, code, value] = operands else {
        bail!("fixture write requires three operands");
    };
    let width = match code {
        0 => ValueWidth::Bit,
        1 => ValueWidth::Byte,
        2 => ValueWidth::Word,
        3 => ValueWidth::Dword,
        _ => bail!("fixture width {code} exceeds supported widths"),
    };
    let relative = address
        .checked_sub(base)
        .context("fixture address is below its region")?;
    MemoryAccess::from_bit_address(relative, &width).write(bytes, *value)
}

/// Loads a program and initializes console host values from the caller's arguments.
pub(super) fn load(vfs: &VFS, args: &Options) -> Result<(BattleProgram, ConsoleHost)> {
    let kernel: Kernel1 = vfs.get_parsed(VFSPath::from("ff7/data/lang-en/kernel/kernel.bin"))?;
    let mut costs = BTreeMap::new();
    for (id, attack) in kernel.attacks.iter().enumerate() {
        costs.insert(u16::try_from(id)?, attack.mp_cost());
    }
    let arena = match args.arena {
        Arena::Party => {
            AiScriptArena::from_bytes(&kernel.character_ai_data, &AiArenaLayout::Party)?
        }
        _ => {
            let scene: Scene =
                vfs.get_parsed(VFSPath::from("ff7/data/lang-en/battle/scene.bin"))?;
            let collection = scene
                .battle_collections
                .get(args.collection)
                .context("collection is absent")?;
            for (id, attack) in collection.attack_id.iter().zip(&collection.attack_data) {
                if let Some(id) = id.filter(|id| *id >= 0x100) {
                    costs.entry(id).or_insert_with(|| attack.mp_cost());
                }
            }
            match args.arena {
                Arena::Enemy => {
                    ensure!(args.group < 3, "enemy group exceeds arena");
                    AiScriptArena::from_parts(
                        &collection.enemy_script_offsets,
                        &collection.enemy_script_data,
                        &AiArenaLayout::Enemy,
                    )?
                }
                Arena::Formation => {
                    ensure!(args.group < 4, "formation group exceeds arena");
                    AiScriptArena::from_parts(
                        &collection.formation_script_offsets,
                        &collection.formation_script_data,
                        &AiArenaLayout::Formation,
                    )?
                }
                Arena::Party => bail!("party arena reached scene selection"),
            }
        }
    };
    let program = BattleProgram::compile(arena)?;
    let mut host = ConsoleHost {
        memory: MemoryImage {
            globals: [0; 0x3c],
            statuses: [[0; 0x68]; 10],
            persistent: [0; 0x500],
        },
        random: args.seed,
        costs,
    };
    for status in &mut host.memory.statuses {
        for (byte, value) in [(0x2c, 1000), (0x30, 1000)] {
            MemoryAccess::Dword { byte }.write(status, value)?;
        }
        for (byte, value) in [(0x28, 100), (0x2a, 100)] {
            MemoryAccess::Word { byte }.write(status, value)?;
        }
        MemoryAccess::Byte { byte: 9 }.write(status, 10)?;
    }
    for operands in args.status.chunks_exact(4) {
        let lane = operands.first().context("fixture actor is absent")?;
        let status = host
            .memory
            .statuses
            .get_mut(*lane as usize)
            .context("fixture actor exceeds lanes")?;
        fixture_write(
            status,
            operands.get(1..).context("fixture operands are absent")?,
            0x4000,
        )?;
    }
    Ok((program, host))
}
