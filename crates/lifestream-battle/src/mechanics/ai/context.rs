//! Publishes selected and resolved action context for actor scripts.
//!
//! Selection supplies command bytes before the command hook. Resolution supplies
//! loaded flags, elements and actual attack identity before reactions. Actor
//! invocation refreshes masks while retaining these action fields.

use super::{catalog::SceneActions, globals::AiGlobals};
use crate::turn::command::{slot_attack, ActiveCommand, BattleCommand};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::battle::action::ActionDefinition;
use lifestream_vm_battle::memory::MemoryAccess;

/// Projects selected command bytes and the resolved attack identity.
///
/// Scene attacks expose their original table slot as the command argument.
/// Missing scene identities use slot 0x20, the absent-lookup sentinel.
fn command_values(world: &World, root: Entity) -> Option<(u8, u8, u16)> {
    let command = &world
        .get::<ActiveCommand>(root)?
        .current
        .as_ref()?
        .queued
        .command;
    match command {
        BattleCommand::AiTurn | BattleCommand::RestoreModel => None,
        BattleCommand::DeathResponse => Some((0x25, 0, 0)),
        BattleCommand::PoisonTick => Some((0x23, 0, 0)),
        BattleCommand::DeathSentence => Some((2, 0x36, 0x36)),
        // The effect action carries command 2 with attack 0.
        BattleCommand::SelfEffect { .. } => Some((2, 0, 0)),
        BattleCommand::Attack { .. } => Some((1, 0, 0)),
        BattleCommand::Steal { .. } => Some((5, 0, 0)),
        BattleCommand::Sense { .. } => Some((6, 0, 0)),
        BattleCommand::Morph { .. } => Some((9, 0, 0)),
        BattleCommand::Deathblow { .. } => Some((0x0a, 0, 0)),
        BattleCommand::Slash { slash, .. } => Some((slash.command(), 0, 0)),
        BattleCommand::Mug { .. } => Some((0x11, 0, 0)),
        BattleCommand::Magic { ability, .. } => Some((2, ability.raw(), u16::from(ability.raw()))),
        BattleCommand::Summon { summon, .. } => {
            Some((3, summon.raw(), 0x38 + u16::from(summon.raw())))
        }
        BattleCommand::Item { item, .. } => Some((4, item.raw() as u8, item.raw())),
        BattleCommand::EnemySkill { skill, .. } => Some((0x0d, *skill, 0x48 + u16::from(*skill))),
        BattleCommand::Limit { attack, .. } => Some((0x14, (attack & 0x7f) as u8, *attack)),
        BattleCommand::FollowUp { attack, .. } | BattleCommand::Transformed { attack, .. } => {
            Some((0x14, (attack & 0xff) as u8, *attack))
        }
        BattleCommand::Reels { strikes, pass } => {
            Some(strikes.get(*pass).map_or((0x14, 0, 0), |strike| {
                (0x14, (strike.attack & 0xff) as u8, strike.attack)
            }))
        }
        BattleCommand::Slots {
            symbols, summon, ..
        } => {
            let attack = slot_attack(symbols, *summon);
            Some((0x14, (attack & 0xff) as u8, attack))
        }
        BattleCommand::Defend => Some((0x13, 0, 0)),
        BattleCommand::Change => Some((0x12, 0, 0)),
        BattleCommand::Mime => Some((0x0c, 0, 0)),
        BattleCommand::Manipulate { .. } => Some((0x0b, 0, 0)),
        BattleCommand::Throw { item, .. } => Some((8, (item.raw() & 0xff) as u8, item.raw())),
        BattleCommand::Coin { amount, .. } => Some((7, 0, (amount / 10).min(0xffff) as u16)),
        BattleCommand::ActorScripts { kind, .. } => Some((0x22, u8::from(kind), 0)),
        BattleCommand::SceneAttack { attack, .. } => {
            let slot = world
                .get::<SceneActions>(root)
                .and_then(|actions| actions.attacks.iter().find(|entry| entry.id == *attack))
                .map_or(0x20, |entry| entry.slot);
            Some((0x20, slot, *attack))
        }
    }
}

/// Publishes selected command bytes before the command hook runs.
pub(super) fn selected(world: &mut World, root: Entity) -> Result<()> {
    let Some((command, argument, _)) = command_values(world, root) else {
        return Ok(());
    };
    let mut globals = world
        .get_mut::<AiGlobals>(root)
        .context("AI globals are absent")?;
    MemoryAccess::Byte { byte: 0 }.write(&mut globals.bytes, u32::from(command))?;
    MemoryAccess::Byte { byte: 1 }.write(&mut globals.bytes, u32::from(argument))?;
    Ok(())
}

/// Publishes loaded action attributes before per-actor reaction dispatch.
pub(super) fn resolved(
    world: &mut World,
    root: Entity,
    definition: &ActionDefinition,
) -> Result<()> {
    let Some((command, argument, attack)) = command_values(world, root) else {
        return Ok(());
    };
    let elements = definition
        .damage
        .elements
        .iter()
        .filter(|element| element.raw() < 16)
        .fold(0u16, |mask, element| mask | (1u16 << element.raw()));
    let mut globals = world
        .get_mut::<AiGlobals>(root)
        .context("AI globals are absent")?;
    MemoryAccess::Byte { byte: 0 }.write(&mut globals.bytes, u32::from(command))?;
    MemoryAccess::Byte { byte: 1 }.write(&mut globals.bytes, u32::from(argument))?;
    MemoryAccess::Word { byte: 0x24 }.write(&mut globals.bytes, u32::from(elements))?;
    MemoryAccess::Word { byte: 0x2a }.write(&mut globals.bytes, u32::from(attack))?;
    MemoryAccess::Word { byte: 0x2e }
        .write(&mut globals.bytes, u32::from(definition.action_flags))?;
    Ok(())
}
