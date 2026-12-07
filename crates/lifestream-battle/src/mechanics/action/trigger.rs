//! Fires counters, Final Attack and Sneak Attack and queues their commands.
//!
//! Each party member holds [`SupportTriggers`] built from its materia. Entries fire
//! independently, so several entries can queue several commands for a single event.
//!
//! | Occasion | Event | Chance | Class | Recipient |
//! | --- | --- | --- | --- | --- |
//! | Counter | An enemy action damages the member or changes its statuses | Entry percent | 1 | The attacker, or the member for ally-side actions |
//! | Final Attack | An enemy action kills the member | Every time while uses remain | 0 | The member for ally-side actions, otherwise the opposing side |
//! | Sneak Attack | Battle start | Entry percent | 1 | The opposing side |
//!
//! Counters and Sneak Attack need a member free of Sleep, Confusion, Stop, Frog,
//! Petrify, Berserk, Paralysis and Imprisoned. Counters also need the member to be
//! free of Manipulate. Class 0 lets Final Attack act while its member is dead.
//!
//! An empty recipient list lets preparation choose: a spell that can target a
//! group strikes the whole side while All or Quadra Magic uses remain, and any
//! other action strikes a random actor of the side. Triggered Throw selects a
//! random throwable inventory stack; a stack below item `0x80` has no Throw effect
//! and queues nothing. Triggered Coin spends ten gil per point of the highest
//! enemy HP, capped at 10000, times the number of enemies.

use super::result::ResultMessage;
use crate::{
    combatant::{
        state::{ActorFlags, AiActor, LiveVitals, Vitals},
        status::{StatusSet, StatusState},
        support::SupportTriggers,
        ActorId, ActorIdentity,
    },
    inventory::BattleInventory,
    message,
    random::BattleRandom,
    turn::command::{BattleCommand, PendingCommands, QueuedCommand, QueuedWork, SchedulingClass},
};
use lifestream_app::resource::ItemCatalog;
use lifestream_state::character_state::{SupportTrigger, TriggerAction, TriggerOccasion};

use bevy::prelude::*;
use lifestream_formats::battle::action::{TargetDefinition, TargetScope, TargetSide};
use lifestream_formats::{Command, MagicId, StatusEffect, SummonId};
use lifestream_vm_battle::actor::ActorSlot;
use log::error;
use rand::{rngs::SmallRng, RngExt};

/// Commands that a Master Command trigger selects from at random.
const MASTER_COMMANDS: [Command; 7] = [
    Command::Steal,
    Command::Sense,
    Command::Throw,
    Command::Morph,
    Command::Deathblow,
    Command::Manipulate,
    Command::Mime,
];

/// Supplies the live battle state a fired trigger reads to build its command.
pub(super) struct TriggerContext<'a> {
    /// Kernel definitions that select each action's default side.
    pub catalog: Option<&'a ItemCatalog>,
    /// Battle stock that a triggered Throw reserves from.
    pub inventory: &'a mut BattleInventory,
    /// Scene gameplay stream for chance rolls and random selections.
    pub random: &'a mut SmallRng,
    /// Gil a triggered Coin spends, computed from the living enemies.
    pub coin: u32,
}

/// Returns `floor(random_byte * count / 256)`, a value below `count`.
fn below(random: &mut SmallRng, count: usize) -> usize {
    usize::from(random.random::<u8>()) * count / 256
}

/// Reports whether the trigger's member can act on a counter or Sneak Attack.
pub(super) fn ready(statuses: &StatusSet, flags: &ActorFlags) -> bool {
    !statuses.intersects(&StatusSet::TRIGGER_BLOCKING) && !flags.ai_controlled
}

/// Returns the gil a triggered Coin spends against the living enemies.
pub(super) fn coin_amount<'a>(enemies: impl Iterator<Item = &'a Vitals>) -> u32 {
    let (highest, count) = enemies.fold((0, 0), |(highest, count), vitals| {
        (vitals.hp.max(highest), count + 1)
    });
    // Formula power is the highest HP capped at 10000, times the enemy count; Coin costs ten gil per point.
    highest.min(10000) * count * 10
}

/// Rolls the member's entries for an occasion and returns the commands they queue.
///
/// `attacker` names the enemy whose action fired a counter. Final Attack spends a
/// use for each entry that fires.
pub(super) fn fire(
    occasion: &TriggerOccasion,
    actor: &ActorId,
    attacker: Option<&ActorId>,
    entries: &mut [SupportTrigger],
    context: &mut TriggerContext<'_>,
) -> Vec<QueuedCommand> {
    let mut queued = Vec::new();
    for entry in entries.iter_mut() {
        if entry.occasion != *occasion || entry.value == 0 {
            continue;
        }
        let chance = if *occasion == TriggerOccasion::FinalAttack {
            entry.value -= 1;
            100
        } else {
            usize::from(entry.value)
        };
        if below(context.random, 100) >= chance {
            continue;
        }
        if let Some(command) = command(&entry.action, occasion, actor, attacker, context) {
            queued.push(command);
        }
    }
    queued
}

/// Builds the command for a fired entry, resolving random actions first.
fn command(
    action: &TriggerAction,
    occasion: &TriggerOccasion,
    actor: &ActorId,
    attacker: Option<&ActorId>,
    context: &mut TriggerContext<'_>,
) -> Option<QueuedCommand> {
    let action = match action {
        TriggerAction::RandomCommand => {
            TriggerAction::Command(*MASTER_COMMANDS.get(below(context.random, 7))?)
        }
        TriggerAction::RandomMagic => TriggerAction::Magic(MagicId::new(
            u8::try_from(below(context.random, 0x36)).ok()?,
        )?),
        TriggerAction::RandomSummon => TriggerAction::Summon(SummonId::new(
            u8::try_from(below(context.random, 16)).ok()?,
        )?),
        other => other.clone(),
    };
    let targets = match &action {
        TriggerAction::Command(command) => context
            .catalog
            .and_then(|catalog| catalog.command_mechanics(command.raw()))
            .and_then(|mechanics| mechanics.targets.clone()),
        TriggerAction::Magic(id) => context
            .catalog
            .and_then(|catalog| catalog.kernel_action(u16::from(id.raw())))
            .map(|definition| definition.targets.clone()),
        TriggerAction::Summon(id) => context
            .catalog
            .and_then(|catalog| catalog.kernel_action(0x38 + u16::from(id.raw())))
            .map(|definition| definition.targets.clone()),
        _ => None,
    };
    // Attack and commands without their own targeting use the weapon's, which defaults to opponents.
    let opponents = targets.is_none_or(|targets| {
        matches!(targets, TargetDefinition::Selection(selection) if selection.side == TargetSide::Opponents)
    });
    let targets = match (occasion, opponents, attacker) {
        (TriggerOccasion::Counter, true, Some(attacker)) => vec![*attacker],
        (TriggerOccasion::SneakAttack, ..) | (TriggerOccasion::FinalAttack, true, _) => Vec::new(),
        _ => vec![*actor],
    };
    let mut reservation = None;
    let command = match action {
        TriggerAction::Attack => BattleCommand::Attack { targets },
        TriggerAction::Magic(ability) => BattleCommand::Magic {
            ability,
            scope: TargetScope::Individual,
            targets,
        },
        TriggerAction::Summon(summon) => BattleCommand::Summon { summon, targets },
        TriggerAction::Command(Command::Steal) => BattleCommand::Steal { targets },
        TriggerAction::Command(Command::Sense) => BattleCommand::Sense { targets },
        TriggerAction::Command(Command::Morph) => BattleCommand::Morph { targets },
        TriggerAction::Command(Command::Deathblow) => BattleCommand::Deathblow { targets },
        TriggerAction::Command(Command::Manipulate) => BattleCommand::Manipulate { targets },
        TriggerAction::Command(Command::Mug) => BattleCommand::Mug { targets },
        TriggerAction::Command(Command::Mime) => BattleCommand::Mime,
        TriggerAction::Command(Command::Coin) => BattleCommand::Coin {
            amount: context.coin,
            targets,
        },
        TriggerAction::Command(Command::Throw) => {
            let catalog = context.catalog?;
            let stacks: Vec<_> = context
                .inventory
                .slots
                .iter()
                .filter(|slot| slot.available > 0)
                .filter_map(|slot| slot.item.as_ref())
                .filter(|item| catalog.item(item).is_some_and(|item| item.throwable))
                .cloned()
                .collect();
            let item = stacks.get(below(context.random, stacks.len()))?.clone();
            // Only weapons, from identity 0x80, have a Throw effect.
            if item.raw() < 0x80 {
                return None;
            }
            reservation = Some(context.inventory.reserve(&item).ok()?);
            BattleCommand::Throw { item, targets }
        }
        _ => return None,
    };
    Some(QueuedCommand {
        actor: *actor,
        command,
        class: SchedulingClass::try_from(match occasion {
            TriggerOccasion::FinalAttack => 0,
            _ => 1,
        })
        .ok()?,
        reservation,
        mimed: false,
        controller: None,
        follow: false,
        quadra: None,
    })
}

/// Queues Sneak Attack commands in [`Last`] after AI setup scripts run at battle start.
///
/// Each party member is checked once. A member whose entries fire announces
/// battle text `0x7a` with its name.
pub(crate) fn sneak(world: &mut World) {
    let announced = world
        .try_resource_scope(|world, catalog: Mut<ItemCatalog>| queue_sneak(world, Some(&catalog)))
        .unwrap_or_else(|| queue_sneak(world, None));
    for lane in announced {
        let message = ResultMessage {
            entry: 0x7a,
            parameters: vec![usize::from(&lane) as u16],
            duration: None,
            delay: 0,
            sound: false,
        };
        if let Err(failure) = message::announce(world, lane, &message, None) {
            error!("Battle Sneak Attack announcement failed: {failure:#}");
        }
    }
}

/// Fires each unchecked member's Sneak Attack entries and returns the lanes that queued work.
fn queue_sneak(world: &mut World, catalog: Option<&ItemCatalog>) -> Vec<ActorSlot> {
    let mut actors = world.query::<(
        &ActorIdentity,
        &AiActor,
        &StatusState,
        &ActorFlags,
        &mut SupportTriggers,
    )>();
    let mut members = Vec::new();
    for (identity, ai, statuses, flags, mut triggers) in actors.iter_mut(world) {
        if !triggers.opening {
            continue;
        }
        triggers.opening = false;
        if ready(&statuses.current, flags) {
            members.push((identity.id, ai.slot, triggers.entries.clone()));
        }
    }
    if members.is_empty() {
        return Vec::new();
    }
    members.sort_by_key(|(_, lane, _)| usize::from(lane));
    let mut enemies = world.query::<(&AiActor, &LiveVitals, &StatusState, &ActorFlags)>();
    let coin = coin_amount(
        enemies
            .iter(world)
            .filter(|(ai, _, statuses, flags)| {
                usize::from(&ai.slot) >= 4
                    && flags.targetable
                    && !statuses.current.contains(&StatusEffect::Death)
            })
            .map(|(_, vitals, ..)| &vitals.0),
    );
    let mut roots = world.query::<(
        &mut PendingCommands,
        &mut BattleRandom,
        &mut BattleInventory,
    )>();
    let Ok((mut pending, mut random, mut inventory)) = roots.single_mut(world) else {
        return Vec::new();
    };
    let mut context = TriggerContext {
        catalog,
        inventory: &mut inventory,
        random: &mut random.rng,
        coin,
    };
    let mut announced = Vec::new();
    for (id, lane, mut entries) in members {
        let queued = fire(
            &TriggerOccasion::SneakAttack,
            &id,
            None,
            &mut entries,
            &mut context,
        );
        if queued.is_empty() {
            continue;
        }
        for command in queued {
            pending.lanes[1].push_back(QueuedWork::Command(command));
        }
        announced.push(lane);
    }
    announced
}
