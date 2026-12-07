//! Queues the Lucky 7s attacks of party members at exactly 7777 HP.
//!
//! A party member whose combat HP is 7777 attacks a random opponent with an
//! extra Attack. Resolution checks the members after every action, and the
//! battle start checks them once after Sneak Attack. The attack then repeats
//! after each action while the HP stays at 7777.
//!
//! | Step | Rule |
//! | --- | --- |
//! | Queue | Party lanes 0 through 2 in order; HP 7777, no Lucky attack queued, and fewer than 64 queued in the battle |
//! | Start | The member's next action clears the queued mark; if the HP snapshot is still 7777, the status overlay shows "All Lucky 7s!" |
//!
//! Other 7777 rules live with the mechanics they change: the damage override in
//! hit application, the cleared elements and added statuses in physical
//! preparation, the HP writeback in outcome persistence and the name colours in
//! the party panel.

use super::result::ResultMessage;
use crate::{
    ai::globals::{AiGlobals, SetupFlags},
    combatant::{
        state::{AiActor, LiveVitals},
        ActorId, ActorIdentity,
    },
    message,
    presentation::resources::DisplayedActor,
    turn::command::{
        ActiveCommand, BattleCommand, CommandPhase, PendingCommands, QueuedCommand, QueuedWork,
        SchedulingClass,
    },
};

use bevy::prelude::*;
use log::error;

/// HP points that start Lucky 7s, `0x1e61`.
pub(crate) const LUCKY_HP: u32 = 7777;

/// Lucky attacks a battle can queue, `0x40`.
const LIMIT: u16 = 0x40;

/// Battle text of "All Lucky 7s!".
const ANNOUNCEMENT: usize = 0x51;

/// Battle frames that the announcement shows, `0x2f`.
const ANNOUNCEMENT_FRAMES: u16 = 0x2f;

/// Counts the Lucky attacks of the battle on the scene root.
///
/// Action spawning inserts it at zero. Each check of a member at 7777 HP
/// without a queued Lucky attack counts, also once the limit is reached.
#[derive(Component, Default)]
pub(crate) struct LuckySevens {
    /// Checks counted so far; a check queues an attack while the count before it is below 64.
    pub counted: u16,
}

/// Marks a party member whose Lucky attack waits in the command lanes.
///
/// [`queue`] inserts it; [`begin`] removes it when the member's next action starts.
#[derive(Component)]
pub(crate) struct LuckyQueued;

/// Returns the Lucky attacks for members at 7777 HP, in lane order.
///
/// `members` lists each party member's lane, identity, entity, combat HP and
/// queued mark. Every member at 7777 HP without a queued attack counts against
/// the battle limit.
pub(crate) fn queue<'a>(
    members: impl Iterator<Item = (usize, &'a ActorId, Entity, u32, bool)>,
    lucky: &mut LuckySevens,
) -> Vec<(Entity, QueuedCommand)> {
    let mut members: Vec<_> = members.filter(|(lane, ..)| *lane < 3).collect();
    members.sort_by_key(|(lane, ..)| *lane);
    let mut queued = Vec::new();
    for (_, id, entity, hp, marked) in members {
        if hp != LUCKY_HP || marked {
            continue;
        }
        let allowed = lucky.counted < LIMIT;
        lucky.counted = lucky.counted.wrapping_add(1);
        if !allowed {
            continue;
        }
        let Ok(class) = SchedulingClass::try_from(1) else {
            continue;
        };
        queued.push((
            entity,
            QueuedCommand {
                actor: *id,
                // No requested recipient selects a random opponent.
                command: BattleCommand::Attack {
                    targets: Vec::new(),
                },
                class,
                reservation: None,
                mimed: false,
                controller: None,
                follow: false,
                quadra: None,
            },
        ));
    }
    queued
}

/// Queues Lucky attacks in [`Last`] once at battle start, after Sneak Attack.
///
/// The final duel queues none.
pub(crate) fn opening(world: &mut World) {
    let mut roots = world.query_filtered::<(Entity, &AiGlobals), With<LuckySevens>>();
    let Ok((root, globals)) = roots.single(world) else {
        return;
    };
    let duel = SetupFlags::read(globals).is_ok_and(|setup| setup.final_duel);
    if duel {
        return;
    }
    let mut actors = world.query::<(
        Entity,
        &ActorIdentity,
        &AiActor,
        &LiveVitals,
        Has<LuckyQueued>,
    )>();
    let members: Vec<_> = actors
        .iter(world)
        .map(|(entity, identity, ai, vitals, marked)| {
            (
                usize::from(&ai.slot),
                identity.id,
                entity,
                vitals.0.hp,
                marked,
            )
        })
        .collect();
    let Some(mut lucky) = world.get_mut::<LuckySevens>(root) else {
        return;
    };
    let queued = queue(
        members
            .iter()
            .map(|(lane, id, entity, hp, marked)| (*lane, id, *entity, *hp, *marked)),
        &mut lucky,
    );
    for (entity, command) in queued {
        world.entity_mut(entity).insert(LuckyQueued);
        if let Some(mut pending) = world.get_mut::<PendingCommands>(root) {
            pending.lanes[1].push_back(QueuedWork::Command(command));
        }
    }
}

/// Starts a member's action in [`FixedUpdate`] after command selection.
///
/// A member with a queued Lucky attack loses the mark when any of its actions
/// is selected. If its HP snapshot is still 7777, battle text `0x51` shows in
/// the status overlay for 47 battle frames.
pub(crate) fn begin(world: &mut World) {
    let mut roots = world.query::<&ActiveCommand>();
    let Some(actor) = roots.iter(world).find_map(|active| {
        active
            .current
            .as_ref()
            .filter(|execution| matches!(execution.phase, CommandPhase::Selected))
            .map(|execution| execution.queued.actor)
    }) else {
        return;
    };
    let mut members =
        world.query_filtered::<(Entity, &ActorIdentity, &DisplayedActor), With<LuckyQueued>>();
    let Some((entity, shown)) = members
        .iter(world)
        .find(|(_, identity, _)| identity.id == actor)
        .map(|(entity, _, displayed)| (entity, displayed.snapshot.vitals.hp == LUCKY_HP))
    else {
        return;
    };
    world.entity_mut(entity).remove::<LuckyQueued>();
    if shown {
        let message = ResultMessage {
            entry: ANNOUNCEMENT,
            parameters: Vec::new(),
            duration: None,
            delay: 0,
            sound: false,
        };
        if let Err(failure) = message::overlay(world, &message, ANNOUNCEMENT_FRAMES) {
            error!("Lucky 7s announcement failed: {failure:#}");
        }
    }
}
