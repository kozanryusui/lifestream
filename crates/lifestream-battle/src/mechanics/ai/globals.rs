//! Retains script globals and refreshes actor-relative masks before invocation.
//!
//! Globals survive consecutive scripts and hold current action context, setup
//! flags, text parameters and scratch values. Actor invocations refresh side and
//! target masks; formation invocations retain the preceding context.

use crate::{
    action::target::{FormationMasks, TargetRelations, TargetingPolicy},
    combatant::{
        state::{ActorFlags, AiActor, TargetProperties},
        status::StatusState,
    },
};
use lifestream_app::game::GameMemory;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::StatusEffect;
use lifestream_vm_battle::{actor::ActorSlot, memory::MemoryAccess};

/// Retains the session's script-visible globals.
#[derive(Component)]
pub(crate) struct AiGlobals {
    /// Little-endian global values retained until scene teardown.
    pub bytes: [u8; 0x3c],
}

/// Holds the battle options that setup and formation scripts select.
///
/// The scripts write them to the setup word of the AI globals; the bits that
/// Lifestream does not use stay in the word.
#[derive(Default)]
pub(crate) struct SetupFlags {
    /// Saves and restores enemy HP across the split party battles and enables
    /// the party switch prompt (raw `0x04`).
    pub persists_enemy_hp: bool,
    /// Selects the final duel (raw `0x08`).
    pub final_duel: bool,
    /// Completes Cloud's Limits when the battle state is saved (raw `0x10`).
    pub completes_cloud_limits: bool,
    /// Suppresses the rewards (raw `0x20`).
    pub no_rewards: bool,
}

impl SetupFlags {
    /// Reads the setup options from the setup word of the AI globals.
    pub fn read(globals: &AiGlobals) -> Result<Self> {
        let word = MemoryAccess::Word { byte: 0x2c }.read(&globals.bytes)?;
        Ok(Self {
            persists_enemy_hp: word & 0x04 != 0,
            final_duel: word & 0x08 != 0,
            completes_cloud_limits: word & 0x10 != 0,
            no_rewards: word & 0x20 != 0,
        })
    }

    /// Reads the setup options of a scene; a scene without AI globals has none.
    pub fn of_scene(world: &World, root: Entity) -> Result<Self> {
        world
            .get::<AiGlobals>(root)
            .map_or(Ok(Self::default()), Self::read)
    }
}

/// Refreshes actor, side, target and gil inputs before actor-scoped execution.
///
/// Presence, Death, captivity and Petrify come from the [`FormationMasks`] sampled
/// at the last settled action boundary, so an actor killed or petrified during
/// an action, or whose flags an AI script changes, counts as before until that
/// action ends. Without a sample yet, this call takes the first sample.
pub(super) fn refresh(world: &mut World, root: Entity, actor: &ActorSlot) -> Result<()> {
    let mut membership = 0u16;
    let mut party = 0u16;
    let mut enemies = 0u16;
    let mut unavailable = 0u16;
    let mut targetable = 0u16;
    let mut same_party = usize::from(actor) < 4;
    let mut active = 0u16;
    let mut petrified = 0u16;
    let captivity = world
        .get::<TargetingPolicy>(root)
        .context("AI targeting policy is absent")?
        .captivity_mode;
    if world
        .get::<TargetingPolicy>(root)
        .is_some_and(|policy| policy.masks.is_none())
    {
        let mut sampled = world.query::<(&AiActor, &ActorFlags, &StatusState, &TargetProperties)>();
        let masks = FormationMasks::sample(
            sampled
                .iter(world)
                .map(|(ai, flags, statuses, properties)| {
                    (usize::from(&ai.slot), flags, statuses, properties)
                })
                .collect::<Vec<_>>()
                .into_iter(),
            captivity,
        );
        if let Some(mut policy) = world.get_mut::<TargetingPolicy>(root) {
            policy.masks = Some(masks);
        }
    }
    let masks = world
        .get::<TargetingPolicy>(root)
        .and_then(|policy| policy.masks)
        .context("AI formation masks are absent")?;
    let mut actors = world.query::<(&AiActor, &StatusState, &TargetRelations)>();
    for (lane, statuses, relations) in actors.iter(world) {
        if relations.excluded {
            continue;
        }
        let index = usize::from(&lane.slot);
        let mask = 1u16 << index;
        membership |= mask;
        if index < 4 {
            party |= mask;
        } else {
            enemies |= mask;
        }
        let dead = FormationMasks::has(masks.unavailable, index);
        if FormationMasks::has(masks.active, index) {
            active |= mask;
        }
        if dead {
            unavailable |= mask;
        }
        if FormationMasks::has(masks.petrified, index) {
            petrified |= mask;
        }
        if (index < 4 && !dead)
            || (index >= 4 && FormationMasks::has(masks.active | masks.scripted, index))
        {
            targetable |= mask;
        }
        if &lane.slot == actor {
            same_party ^= statuses.current.contains(&StatusEffect::Confusion);
            same_party ^= statuses.current.contains(&StatusEffect::Manipulate);
        }
    }

    let (same, opposing) = if same_party {
        (party, enemies)
    } else {
        (enemies, party)
    };
    let gil = world
        .get_resource::<GameMemory>()
        .context("AI has no persistent game memory")?
        .memory
        .gil();
    let mut globals = world
        .get_mut::<AiGlobals>(root)
        .context("AI globals are absent")?;
    for (byte, value) in [
        (0xa, membership),
        (0xc, 1u16 << usize::from(actor)),
        (0xe, opposing & active & !unavailable & !petrified),
        (0x10, same & active & !unavailable),
        (0x12, opposing & active & unavailable),
        (0x14, opposing & active & !unavailable & !petrified),
        (0x16, same & active & unavailable),
        (0x18, party),
        (0x1a, enemies),
        (0x1c, targetable & membership),
    ] {
        MemoryAccess::Word { byte }.write(&mut globals.bytes, u32::from(value))?;
    }
    MemoryAccess::Dword { byte: 0x38 }.write(&mut globals.bytes, gil)?;
    Ok(())
}
