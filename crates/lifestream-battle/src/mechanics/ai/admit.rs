//! Transfers accepted action and script requests into fixed command scheduling.
//!
//! The scene outbox preserves invocation order and priority. Admission removes
//! requests after queue capacity and command actor identities are available.
//! Messages retain their script source lane, including formation lane 3.
//! Party scripts, such as Sephiroth's, queue the Attack and Magic commands
//! `0x01` and `0x02`, which run as the player's commands. Unsupported action
//! commands request logged cancellation of their output.

use super::{
    output::{AiOutput, AiOutputs},
    runtime::{self, AiFault},
};
use crate::{
    combatant::{state::AiActor, ActorIdentity},
    message::{MessageWait, QueuedMessage},
    turn::{
        clock::TimerHolds,
        command::{BattleCommand, PendingCommands, QueuedCommand, QueuedWork, PENDING_CAPACITY},
    },
};
use lifestream_app::resource::KernelText;

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::battle::action::TargetScope;
use lifestream_formats::common::text::{Battle, Text};
use lifestream_formats::MagicId;
use lifestream_vm_battle::ScriptKind;

/// Admits AI commands in [`FixedUpdate`] before pending command selection.
///
/// A kind outside [`ScriptKind`]'s domain requests cancellation of that output.
pub(crate) fn admit(world: &mut World) {
    let outcome = (|| -> Result<()> {
        let mut roots = world
            .query_filtered::<Entity, (With<AiOutputs>, With<PendingCommands>, Without<AiFault>)>();
        let Ok(root) = roots.single(world) else {
            return Ok(());
        };
        if world
            .get::<TimerHolds>(root)
            .is_some_and(|holds| holds.paused)
        {
            return Ok(());
        }
        let mut actors = world.query::<(&ActorIdentity, &AiActor)>();
        let actors: Vec<_> = actors
            .iter(world)
            .map(|(identity, ai)| (ai.slot, identity.id))
            .collect();
        loop {
            let pending = world
                .get::<PendingCommands>(root)
                .context("AI command queue is absent")?;
            let count =
                pending.lanes.iter().map(|lane| lane.len()).sum::<usize>() + pending.deferred.len();
            if count >= PENDING_CAPACITY {
                return Ok(());
            }
            let outputs = world
                .get::<AiOutputs>(root)
                .context("AI outputs are absent")?;
            let Some(output) = outputs.pending.front() else {
                return Ok(());
            };
            if let AiOutput::Text { request, argument } = &output.output {
                let bytes = Text::<Battle>::decompress(&request.bytes, &request.bytes, 0)?;
                let message = QueuedMessage {
                    source: request.actor,
                    argument: *argument,
                    class: output.class.clone(),
                    text: Text::<Battle>::parse(&bytes)?.text,
                };
                let class = usize::from(&message.class);
                world
                    .get_mut::<PendingCommands>(root)
                    .context("AI message queue disappeared")?
                    .lanes
                    .get_mut(class)
                    .context("AI message scheduling lane is absent")?
                    .push_back(QueuedWork::Message(message));
                world
                    .get_mut::<AiOutputs>(root)
                    .context("AI outputs disappeared")?
                    .pending
                    .pop_front();
                continue;
            }
            let AiOutput::Action(request) = &output.output else {
                return Ok(());
            };
            if request.command == 0x21 {
                let text = world
                    .get_resource::<KernelText>()
                    .context("AI message kernel text is absent")?
                    .sections
                    .get(0x10)
                    .and_then(|entries| entries.get(usize::from(request.attack)))
                    .context("AI message selects an absent kernel battle text")?
                    .clone();
                let message = QueuedMessage {
                    source: request.actor,
                    argument: request.attack as u8,
                    class: output.class.clone(),
                    text,
                };
                world
                    .get_mut::<PendingCommands>(root)
                    .context("AI command queue disappeared")?
                    .lanes
                    .get_mut(usize::from(&message.class))
                    .context("AI message scheduling lane is absent")?
                    .push_back(QueuedWork::Message(message));
                world
                    .get_mut::<AiOutputs>(root)
                    .context("AI outputs disappeared")?
                    .pending
                    .pop_front();
                continue;
            }
            if request.command == 0x24 {
                let waiting = MessageWait {
                    source: request.actor,
                    class: output.class.clone(),
                    argument: request.attack as u8,
                    started: false,
                };
                world
                    .get_mut::<PendingCommands>(root)
                    .context("AI command queue disappeared")?
                    .lanes
                    .get_mut(usize::from(&waiting.class))
                    .context("AI message scheduling lane is absent")?
                    .push_back(QueuedWork::WaitMessages(waiting));
                world
                    .get_mut::<AiOutputs>(root)
                    .context("AI outputs disappeared")?
                    .pending
                    .pop_front();
                continue;
            }
            ensure!(
                matches!(
                    request.command,
                    0x01 | 0x02 | 0x13 | 0x14 | 0x20 | 0x22 | 0x25
                ),
                "AI command {:#04x} has no runtime owner",
                request.command
            );
            let Some(actor) = actors
                .iter()
                .find_map(|(lane, id)| (*lane == request.actor).then_some(*id))
            else {
                world
                    .get_mut::<AiOutputs>(root)
                    .context("AI outputs disappeared")?
                    .pending
                    .pop_front();
                continue;
            };
            let targets = request
                .targets
                .actors()
                .filter_map(|lane| {
                    actors
                        .iter()
                        .find_map(|(candidate, id)| (*candidate == lane).then_some(*id))
                })
                .collect();
            let command = match request.command {
                0x01 => BattleCommand::Attack { targets },
                // A spell outside the caster's learned list costs its kernel MP.
                0x02 => BattleCommand::Magic {
                    ability: u8::try_from(request.attack)
                        .ok()
                        .and_then(MagicId::new)
                        .context("AI Magic command selects an invalid spell")?,
                    // A mask of several recipients casts the spell on the group.
                    scope: if targets.len() > 1 {
                        TargetScope::Group
                    } else {
                        TargetScope::Individual
                    },
                    targets,
                },
                0x13 => BattleCommand::Defend,
                0x25 => {
                    if usize::from(&request.actor) < 4 {
                        world
                            .get_mut::<AiOutputs>(root)
                            .context("AI outputs disappeared")?
                            .pending
                            .pop_front();
                        continue;
                    }
                    BattleCommand::DeathResponse
                }
                // A transformed party member's script uses a kernel attack as a Limit.
                0x14 => BattleCommand::Transformed {
                    attack: request.attack,
                    targets,
                },
                0x22 => BattleCommand::ActorScripts {
                    kind: ScriptKind::try_from(request.attack)?,
                    targets,
                },
                _ => BattleCommand::SceneAttack {
                    attack: request.attack,
                    targets,
                },
            };
            let queued = QueuedCommand {
                actor,
                command,
                class: output.class.clone(),
                reservation: None,
                mimed: false,
                controller: None,
                follow: false,
                quadra: None,
            };
            world
                .get_mut::<PendingCommands>(root)
                .context("AI command queue disappeared")?
                .lanes
                .get_mut(usize::from(&queued.class))
                .context("AI scheduling lane is absent")?
                .push_back(QueuedWork::Command(queued));
            world
                .get_mut::<AiOutputs>(root)
                .context("AI outputs disappeared")?
                .pending
                .pop_front();
        }
    })();
    if let Err(error) = outcome {
        runtime::fault(world, error, runtime::FaultSource::Output);
    }
}
