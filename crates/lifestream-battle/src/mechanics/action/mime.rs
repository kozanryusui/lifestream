//! Records the party's last action and replays it for Mime.
//!
//! Resolution records each eligible party action on the scene root. A selected
//! [`BattleCommand::Mime`] queues a replay of that record ahead of player work
//! and releases the actor's turn. Preparation waives the replay's MP, summon-use
//! and All-use costs; the replay owns no item reservation.
//!
//! - Ordinary party commands below `0x20` record, except Defend and work at scheduling class 3.
//!   Limits record too: list Limits, Cait Sith's Slots and Tifa's reels with their
//!   stopped results, which the original keeps until the next spin.
//! - A replay keeps the recorded recipients and target scope. Normalization
//!   replaces recipients that are no longer eligible.
//! - A Limit replays only when it is among the miming character's twelve assigned
//!   attacks, learned or not, and spends no gauge; only Tifa knows her reels.
//!   Otherwise the actor announces battle text `0x57`, "cannot mimic", with the
//!   attack's name. For the reels it names Tifa's first Limit attack, standing in
//!   for the Limit command row's attack that the original records.
//! - Without a record, the actor announces battle text `0x58`, "made a useless imitation".
//! - The second action of a double command joins the record of the first, and
//!   Mime replays both in order.

use super::result::ResultMessage;
use crate::{
    ai::runtime::AiFault,
    combatant::{party::PartyMember, state::AiActor, ActorIdentity},
    message,
    turn::{
        clock::TimerHolds,
        command::{
            ActiveCommand, BattleCommand, CommandPhase, PendingCommands, QueuedCommand, QueuedWork,
            SchedulingClass,
        },
    },
};
use lifestream_app::resource::ItemCatalog;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::{CharacterId, LimitAttackSlot, LimitLevel};
use log::error;

/// Retains the party commands that the next Mime replays.
///
/// Scene construction inserts an empty history on the root. Resolution replaces
/// the record after each eligible party action; the second action of a double
/// command joins the first instead. The record stays valid until the scene ends.
#[derive(Component, Default)]
pub(crate) struct MimicHistory {
    /// Latest eligible party commands in order, at most two, with Slash commands reset to their first pass.
    pub last: Vec<BattleCommand>,
}

/// Replaces a selected Mime with its replay in [`FixedUpdate`] after AI dispatch and before preparation.
///
/// The replay enters scheduling class 4 and runs before later player work. The
/// Mime actor's gauge stays held until the replay finishes and then empties, or
/// empties at once when nothing replays. A Mime fired by a counter or Sneak Attack
/// replays in its own class and keeps the gauge.
/// A retained [`AiFault`] holds the command.
pub(crate) fn dispatch(world: &mut World) {
    let outcome = (|| -> Result<()> {
        let mut roots = world
            .query_filtered::<(Entity, &ActiveCommand, &MimicHistory, &TimerHolds), Without<AiFault>>();
        let Ok((root, active, history, holds)) = roots.single(world) else {
            return Ok(());
        };
        if holds.paused
            || !active.current.as_ref().is_some_and(|execution| {
                matches!(execution.phase, CommandPhase::Selected)
                    && matches!(execution.queued.command, BattleCommand::Mime)
            })
        {
            return Ok(());
        }
        let recorded = history.last.clone();
        let execution = world
            .get_mut::<ActiveCommand>(root)
            .context("Mime command state is absent")?
            .current
            .take()
            .context("Mime command is absent")?;
        let actor = execution.queued.actor;
        // A triggered Mime below class 4 keeps its class and the actor's turn.
        let triggered = usize::from(&execution.queued.class) < 4;
        let mut actors = world.query::<(&ActorIdentity, &AiActor)>();
        let lane = actors
            .iter(world)
            .find(|(identity, _)| identity.id == actor)
            .map(|(_, ai)| ai.slot)
            .context("Mime actor is absent")?;
        // A Limit replays only when it is among the miming character's assigned attacks.
        let mut members = world.query::<(&ActorIdentity, &PartyMember)>();
        let character = members
            .iter(world)
            .find(|(identity, _)| identity.id == actor)
            .map(|(_, member)| member.initial.identity);
        let catalog = world.get_resource::<ItemCatalog>();
        let mut unknown = None;
        let replays: Vec<_> = recorded
            .into_iter()
            .filter(|command| {
                let (known, attack) = match command {
                    BattleCommand::Limit { attack, .. } | BattleCommand::Slots { attack, .. } => (
                        character
                            .as_ref()
                            .zip(catalog)
                            .is_some_and(|(character, catalog)| {
                                LimitLevel::ALL.iter().any(|level| {
                                    LimitAttackSlot::ALL.iter().any(|slot| {
                                        catalog
                                            .limit_attack(character, level, slot)
                                            .is_some_and(|assigned| assigned.id == *attack)
                                    })
                                })
                            }),
                        Some(*attack),
                    ),
                    // Only Tifa's Limit opens the reels; the message names her first Limit.
                    BattleCommand::Reels { .. } => (
                        matches!(character, Some(CharacterId::Tifa)),
                        catalog.and_then(|catalog| {
                            catalog
                                .limit_attack(
                                    &CharacterId::Tifa,
                                    &LimitLevel::First,
                                    &LimitAttackSlot::First,
                                )
                                .map(|assigned| assigned.id)
                        }),
                    ),
                    _ => return true,
                };
                if !known {
                    unknown = attack;
                }
                known
            })
            .collect();
        if replays.is_empty() {
            let message = match unknown {
                Some(attack) => ResultMessage {
                    entry: 0x57,
                    parameters: vec![usize::from(&lane) as u32, u32::from(attack)],
                    duration: None,
                    delay: 0,
                    sound: false,
                },
                None => ResultMessage {
                    entry: 0x58,
                    parameters: vec![usize::from(&lane) as u32],
                    duration: None,
                    delay: 0,
                    sound: false,
                },
            };
            message::announce(world, lane, &message, None)?;
        }
        let class = if triggered {
            execution.queued.class
        } else {
            SchedulingClass::try_from(4)?
        };
        let mut pending = world
            .get_mut::<PendingCommands>(root)
            .context("pending commands are absent")?;
        let lane = pending
            .lanes
            .get_mut(usize::from(&class))
            .context("Mime replay class has no lane")?;
        for (index, command) in replays.into_iter().enumerate() {
            lane.push_back(QueuedWork::Command(QueuedCommand {
                actor,
                command,
                class: class.clone(),
                reservation: None,
                mimed: true,
                controller: None,
                follow: index > 0,
                quadra: None,
            }));
        }
        Ok(())
    })();
    if let Err(failure) = outcome {
        error!("Battle Mime dispatch failed: {failure:#}");
    }
}
