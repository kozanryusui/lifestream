//! Executes actor control instructions.
//!
//! | Instruction | Behavior |
//! | --- | --- |
//! | Start child | Starts a stream on the enemy at this lane plus the delta when its setup flags accept child streams, with this actor's facing and playback scope; the child runs its first instructions in the same update |
//! | Replace party model | Swaps the model at the end of the update and plays its arrival sound |
//! | Release camera gate | Releases the playback scope's camera gate |
//! | Start effect after delay | Schedules the effect start |
//! | Other operations | Apply to the playback scope's effect control; effect waits also wait for the scope's strike visuals and the action source's release, and keep the pose when they end their stream |

use super::{start, ActorOrder, ChildStart, ProgramParams};
use crate::actor::placement::PlacementDataReadOnlyItem;
use crate::{
    actor::{
        placement::ActorHome,
        program::{
            state::{ActorProgram, ActorReleased, ReleaseLevel},
            step::{self, ProgramYield},
        },
        replace::ModelSwap,
    },
    combatant::ActorSource,
    effect::control,
    presentation::{
        action::PlaybackActor,
        appearance,
        completion::ChildLease,
        sound::{SoundAnchor, SoundRequest, VoiceMode, VoiceSlot},
        TransformSamples,
    },
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::battle::{ActorControl, ActorPresentation, ActorScripts, StreamSlot};
use lifestream_types::SoundChannel;
use log::error;

/// Executes a control instruction of the actor.
///
/// Returns the yield that ends the fetch loop, or `None` when fetching continues.
pub(super) fn control(
    params: &mut ProgramParams,
    scripts: &ActorScripts,
    program: &mut ActorProgram,
    order: &mut ActorOrder,
    actor: Entity,
    lane: usize,
    operation: &ActorControl,
) -> Result<Option<ProgramYield>> {
    let ProgramParams {
        ref mut commands,
        ref mut releases,
        ref participants,
        ref placements,
        ref mut camera_gates,
        ref mut effects,
        ref scopes,
        ref child_streams,
        ref strike_visuals,
        ref displays,
        ..
    } = *params;
    let participant = participants
        .get(actor)
        .context("actor control has no playback scope")?;
    let ready = match operation {
        // A child stream starts on the enemy at this slot plus the delta,
        // with this actor's base facing and playback scope.
        ActorControl::StartChild {
            actor_delta,
            stream,
        } => {
            // Child-state flag 0x04 blocks nested starts and prevents reciprocal hurt streams.
            if program.child {
                step::resume_control(scripts, &mut program.cursor, operation, true)?;
                return Ok(None);
            }
            // Idle enemies have no running program, so the lookup covers every
            // enemy whose setup flags accept child streams. An enemy that died
            // or vanished has lost display eligibility and starts no streams,
            // as Magnade's shields after Vanish.
            let target = i32::try_from(lane)
                .ok()
                .map(|lane| lane + i32::from(*actor_delta))
                .filter(|lane| (4..=9).contains(lane))
                .and_then(|lane| {
                    child_streams
                        .iter()
                        .find(|(_, identity)| match &identity.source {
                            ActorSource::Enemy { slot, .. } => i32::from(*slot) + 4 == lane,
                            _ => false,
                        })
                })
                .map(|(entity, _)| entity)
                .filter(|entity| displays.get(*entity).is_ok_and(|display| display.eligible));
            if let Some(target) = target {
                let stream = *stream;
                let scope = participant.scope;
                let facing = placements
                    .get(actor)
                    .map(|PlacementDataReadOnlyItem { home, .. }| home.facing)
                    .ok();
                commands.queue(move |world: &mut World| {
                    let program = match start(world, target, stream) {
                        Ok(program) => program,
                        Err(failure) => {
                            error!("Battle child stream failed: {failure:#}");
                            return;
                        }
                    };
                    world
                        .entity_mut(target)
                        .insert((PlaybackActor { scope }, ChildStart));
                    if let Some(mut child) = world.get_mut::<ActorProgram>(target) {
                        child.child = true;
                    }
                    world.spawn((ChildLease { program }, ChildOf(scope)));
                    if let Some(facing) = facing {
                        if let Some(mut home) = world.get_mut::<ActorHome>(target) {
                            home.facing = facing;
                        }
                        if let Some(mut pose) = world.get_mut::<TransformSamples>(target) {
                            pose.current.rotation = facing;
                        }
                    }
                });
            }
            true
        }
        // The replacement ends this update; the new model's stream runs next.
        // The new form fades in like an appear request and plays its arrival sound.
        ActorControl::ReplacePartyModel { selector } => {
            commands.entity(actor).insert(ModelSwap {
                stream: Some(*selector),
                frog: false,
                reveal: true,
            });
            appearance::schedule(
                commands,
                participant.scope,
                actor,
                &ActorPresentation::Appear,
                None,
            )?;
            commands.spawn((
                SoundRequest {
                    anchor: SoundAnchor::Actor { actor },
                    sound: 0x2d9,
                    mode: VoiceMode::Once,
                    slot: VoiceSlot::Channel(SoundChannel::Channel1),
                },
                ChildOf(participant.scope),
            ));
            return Ok(Some(ProgramYield::Wait));
        }
        ActorControl::ReleaseCameraGate => {
            camera_gates
                .get_mut(participant.scope)
                .context("actor camera gate is absent")?
                .held = false;
            true
        }
        ActorControl::StartEffectAfterDelay { delay } => {
            let mut control = effects
                .get_mut(participant.scope)
                .context("actor effect control is absent")?;
            control::delayed::schedule(
                commands,
                participant.scope,
                &program.id,
                *delay,
                &mut control,
            )?;
            true
        }
        _ => {
            let mut control = effects
                .get_mut(participant.scope)
                .context("actor effect control is absent")?;
            let ready = control.apply(operation)?;
            let (_, playback, _, _) = scopes
                .get(participant.scope)
                .context("actor playback scope is absent")?;
            let waits = matches!(operation, ActorControl::WaitEffects);
            // An effect wait also holds until the scope's strike visuals drain,
            // because those visuals count as primary effect work.
            ready
                && (!waits
                    || !strike_visuals
                        .iter()
                        .any(|parent| parent.parent() == participant.scope))
                && (!waits
                    || actor == playback.source.actor
                    || order.released.contains(&playback.source))
        }
    };
    let resumed = step::resume_control(scripts, &mut program.cursor, operation, ready)?;
    // An effect wait that ends its stream keeps the pose. The following bytes
    // begin another stream (Tifa's strike streams), which only stream replacement
    // may run.
    let position = program.cursor.entry + usize::from(program.cursor.pc);
    let resumed = if matches!(resumed, ProgramYield::Ready)
        && program.cursor.internal.is_none()
        && (position >= scripts.bytes.len()
            || scripts
                .streams
                .iter()
                .any(|slot| matches!(slot, StreamSlot::Entry { offset } if *offset == position)))
    {
        ProgramYield::End
    } else {
        resumed
    };
    if matches!(resumed, ProgramYield::Ready | ProgramYield::End)
        && program.release == ReleaseLevel::Bound
    {
        program.release = ReleaseLevel::Released;
        order.released.push(program.id);
        releases.write(ActorReleased {
            program: program.id,
        });
    }
    if matches!(resumed, ProgramYield::Continue) {
        return Ok(None);
    }
    Ok(Some(resumed))
}
