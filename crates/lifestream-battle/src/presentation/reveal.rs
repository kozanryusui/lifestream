//! Delivers due result cues to recipient actors and presentation requests.
//!
//! Fixed delivery consumes scope-owned reveals before actor execution. It starts
//! recipient streams, turns recipients toward the acting actor, refreshes
//! displayed statuses and creates independent number,
//! sound, impact, critical flash, defense mesh and resource work. Scope teardown cancels the resulting children.

use super::{
    action::{ActionPlayback, PlaybackActor, PlaybackBindings, PlaybackFault, PlaybackSubject},
    appearance::{DisappearanceRequest, DisappearanceSelection},
    completion::{SourceReaction, SourceReleased},
    cue::{PendingReveal, ResultDelivery, RevealMode},
    resources::{DisplayedActor, ResourceCommit},
    selection::EffectFamily,
    TransformSamples,
};
use crate::mechanics::settle;
use crate::{
    action::result::{ActorReaction, DefenseShield, HitOutcome, HitResult, ResultId},
    actor::{
        appearance::ActorDisplay,
        placement::{cover::CoverSubject, ApproachFacing, KeepsFacing},
        pose::IdlePose,
        program::{self, ActorProgram, ProgramId, ProgramState, ReleaseLevel},
    },
    combatant::{state::AiActor, status::StatusState, ActorIdentity, ActorSource, BattleRoster},
    effect::screen::DelayedScreenFlash,
    message, status,
    turn::clock::TimerHolds,
};

use anyhow::{anyhow, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::StatusEffect;
use log::{debug, error};

/// Requests a numeric result display until the number renderer consumes it.
#[derive(Component)]
pub(crate) struct NumberRequest {
    /// Resolution-owned occurrence identity used by display diagnostics.
    pub result: ResultId,
    /// Scene-owned recipient supplying the sampled display anchor.
    pub target: Entity,
    /// Resolution-owned numeric outcome, including miss and suppressed-number variants.
    pub outcome: HitOutcome,
}

/// Requests a hit sound until the sound adapter consumes it on the same battle frame.
#[derive(Component)]
pub(crate) struct ResultSound {
    /// Scene-owned recipient supplying the stereo placement.
    pub target: Entity,
    /// Resolution-selected sound identifier in the sound atlas.
    pub sound: u16,
}

/// Requests a common recipient impact until the effect adapter consumes it.
#[derive(Component)]
pub(crate) struct ResultImpact {
    /// Scene-owned recipient supplying the effect attachment point.
    pub target: Entity,
    /// Resolution-selected common visual identifier.
    pub impact: u8,
}

/// Requests a defense mesh for a revealed hit until the shield adapter consumes it.
#[derive(Component)]
pub(crate) struct ResultDefense {
    /// Scene-owned recipient whose attachment and facing place the shield.
    pub target: Entity,
    /// Resolution-selected Barrier, Magic Barrier or Reflect mesh.
    pub shield: DefenseShield,
}

/// Stops recipients from turning toward the acting actor when their results arrive.
///
/// Actor streams insert it on the playback scope and remove it again. Result
/// delivery reads it. Each action starts without it because each action has its
/// own scope.
#[derive(Component)]
pub(crate) struct CueLatch;

/// Retains recipient stream ownership until that invocation releases or is replaced.
#[cfg_attr(not(feature = "dev-tools"), allow(dead_code))]
#[derive(Component)]
pub(crate) struct ReactionLease {
    /// Resolution-owned occurrence that selected the recipient response.
    pub result: ResultId,
    /// Recipient-owned invocation identity checked by completion.
    pub program: ProgramId,
}

/// Checks a reveal's occurrence and recipient before any presentation mutation.
fn prepare(
    world: &World,
    scope: Entity,
    reveal: &PendingReveal,
) -> Result<(Entity, HitResult, bool, usize)> {
    let playback = world
        .get::<ActionPlayback>(scope)
        .context("result scope has no action")?;
    let result = playback
        .resolved
        .outcome
        .as_ref()
        .map_err(|failure| anyhow!("{failure}"))?;
    let group = result
        .groups
        .get(reveal.result.group)
        .context("result group is absent")?;
    let hit = group
        .hits
        .get(reveal.result.hit)
        .context("result occurrence is absent")?;
    ensure!(
        hit.id == reveal.result,
        "result occurrence identity differs from the cue"
    );
    debug!(
        target: "battle_timeline",
        "action {} hit {}.{} revealed on target {}: HP {}",
        hit.id.action.sequence,
        hit.id.group,
        hit.id.hit,
        hit.target.value,
        hit.after.vitals.hp
    );
    let root = world
        .get::<ChildOf>(scope)
        .context("result scope parent is absent")?
        .parent();
    let roster = world
        .get::<BattleRoster>(root)
        .context("result roster is absent")?;
    let target = *roster
        .actors
        .get(&hit.target)
        .context("result recipient is absent")?;
    ensure!(
        world.get::<DisplayedActor>(target).is_some(),
        "recipient displayed snapshot is absent"
    );
    let identity = world
        .get::<ActorIdentity>(target)
        .context("recipient identity is absent")?;
    let self_death = matches!(identity.source, ActorSource::Enemy { .. })
        && hit.after.statuses.contains(&StatusEffect::Death);
    let row_change = matches!(
        hit.presentation.reaction,
        ActorReaction::Stream {
            selector: 0x31 | 0x32
        }
    );
    let react = hit.target != playback.resolved.actor
        || self_death
        || row_change
        || matches!(hit.presentation.reaction, ActorReaction::Idle);
    let order = world
        .get::<ResultDelivery>(scope)
        .context("result delivery state is absent")?
        .delivered
        .len();
    Ok((target, hit.clone(), react, order))
}

/// Starts recipient work and publishes display requests after preparation succeeds.
///
/// A recipient other than the acting actor that starts a reaction stream turns to
/// its [`ApproachFacing`] heading, unless any of these holds:
/// - the action has more than one result;
/// - the action is Enemy Skill effect `0x15`;
/// - the scope has a [`CueLatch`];
/// - the recipient has [`KeepsFacing`];
/// - the result leaves the recipient in Stop or Petrify.
fn deliver(
    world: &mut World,
    scope: Entity,
    target: Entity,
    hit: &HitResult,
    mode: &RevealMode,
    react: bool,
    order: usize,
) -> Result<()> {
    // Snapshots, retirements and releases commit state without the recipient's presentation.
    let presented = !matches!(
        mode,
        RevealMode::Snapshot | RevealMode::Retire | RevealMode::Release
    );
    if react && presented {
        // A transfer recipient disappears only when it is an enemy whose death
        // is final; a party member that reflected an absorbing action receives
        // a transfer as well and stays, and an enemy whose script keeps it
        // (Jenova SYNTHESIS's tentacles) lies down instead.
        let enemy_death = hit.final_death
            && world
                .get::<ActorIdentity>(target)
                .is_some_and(|identity| matches!(identity.source, ActorSource::Enemy { .. }));
        if matches!(hit.presentation.reaction, ActorReaction::Transfer) && enemy_death {
            world.spawn((
                DisappearanceRequest {
                    actor: target,
                    selection: DisappearanceSelection::Model,
                },
                ChildOf(scope),
            ));
        }
        let selector = match &hit.presentation.reaction {
            ActorReaction::Cover { .. } => Some(9),
            ActorReaction::Stream { selector } => Some(*selector),
            ActorReaction::Idle => Some(
                world
                    .get::<IdlePose>(target)
                    .map_or(0, |idle| idle.selector),
            ),
            _ => None,
        };
        if let Some(selector) = selector {
            let protected = if let ActorReaction::Cover { protected } = &hit.presentation.reaction {
                let root = world
                    .get::<ChildOf>(scope)
                    .context("Cover scope root is absent")?
                    .parent();
                let protected = *world
                    .get::<BattleRoster>(root)
                    .and_then(|roster| roster.actors.get(protected))
                    .context("protected actor is absent")?;
                Some(protected)
            } else {
                None
            };
            let invocation = program::start(world, target, selector)?;
            let playback = world
                .get::<ActionPlayback>(scope)
                .context("result scope has no action")?;
            // An individual result turns its recipient toward the acting actor.
            let turns = hit.target != playback.resolved.actor
                && !(matches!(playback.plan.family, EffectFamily::EnemySkill)
                    && playback.plan.effect == Some(0x15))
                && world
                    .get::<PlaybackBindings>(scope)
                    .is_some_and(|bindings| matches!(bindings.subject, PlaybackSubject::Actor(_)))
                && world.get::<CueLatch>(scope).is_none()
                && world.get::<KeepsFacing>(target).is_none()
                && !hit.after.statuses.contains(&StatusEffect::Stop)
                && !hit.after.statuses.contains(&StatusEffect::Petrify);
            if turns {
                let heading = world
                    .get::<ApproachFacing>(target)
                    .context("recipient approach facing is absent")?
                    .rotation;
                world
                    .get_mut::<TransformSamples>(target)
                    .context("recipient pose is absent")?
                    .current
                    .rotation = heading;
            }
            if let Some(protected) = protected {
                world.entity_mut(target).insert(CoverSubject {
                    owner: invocation,
                    protected,
                });
            }
            let idle = matches!(hit.presentation.reaction, ActorReaction::Idle);
            if idle {
                // Idle loops have no completion boundary; restarting idle releases its reaction immediately.
                let mut program = world
                    .get_mut::<ActorProgram>(target)
                    .context("revived idle invocation is absent")?;
                if program.release == ReleaseLevel::Bound {
                    program.release = ReleaseLevel::Released;
                }
            }
            if world
                .get::<ActionPlayback>(scope)
                .is_some_and(|playback| playback.source.actor == target)
            {
                world.entity_mut(scope).insert((
                    SourceReleased,
                    SourceReaction {
                        program: invocation,
                    },
                ));
            }
            world.entity_mut(target).insert(PlaybackActor { scope });
            if !idle {
                world.spawn((
                    ReactionLease {
                        result: hit.id.clone(),
                        program: invocation,
                    },
                    ChildOf(scope),
                ));
            }
        }
    }
    let current_statuses = settle::hit_statuses(
        world
            .get::<StatusState>(target)
            .context("recipient combat statuses are absent")?,
    );
    if let Some(mut displayed) = world.get_mut::<DisplayedActor>(target) {
        displayed.final_death = hit.final_death;
        displayed.refreshes = displayed.refreshes.wrapping_add(1);
        displayed.detail = current_statuses;
        status::apply_hit_status(
            &mut displayed.snapshot.statuses,
            &hit.before.statuses,
            &hit.after.statuses,
            &current_statuses,
        );
    }
    if *mode != RevealMode::Reaction {
        world.spawn((
            ResourceCommit {
                result: hit.id.clone(),
                actor: target,
                vitals: hit.after.vitals,
                remaining: 3,
                order,
            },
            ChildOf(scope),
        ));
        if !matches!(hit.outcome, HitOutcome::NoNumber)
            && !matches!(mode, RevealMode::Retire | RevealMode::Release)
        {
            world.spawn((
                NumberRequest {
                    result: hit.id.clone(),
                    target,
                    outcome: hit.outcome.clone(),
                },
                ChildOf(scope),
            ));
        }
    }
    if let Some(sound) = hit.presentation.sound.filter(|_| presented) {
        world.spawn((ResultSound { target, sound }, ChildOf(scope)));
    }
    // A critical hit flashes the screen with gray 0xfa for a battle frame, also when its
    // number is suppressed. The flash follows the previous frame's flash removal.
    if presented && matches!(hit.outcome, HitOutcome::Amount { critical: true, .. }) {
        world.spawn((DelayedScreenFlash { remaining: 0 }, ChildOf(scope)));
    }
    if let Some(impact) = hit.presentation.impact.filter(|_| presented) {
        world.spawn((ResultImpact { target, impact }, ChildOf(scope)));
    }
    if !hit.messages.is_empty() && presented {
        let source = world
            .get::<ActionPlayback>(scope)
            .and_then(|playback| world.get::<AiActor>(playback.source.actor))
            .context("result message source lane is absent")?
            .slot;
        // A text starts once the visual before it ends: a result delivered after the
        // acting stream released shows at once, others wait for the action's playback.
        let after = (!world.entity(scope).contains::<SourceReleased>()).then_some(scope);
        for message in &hit.messages {
            message::announce(world, source, message, after)?;
        }
    }
    if let Some(shield) = hit.presentation.shield.filter(|_| presented) {
        world.spawn((ResultDefense { target, shield }, ChildOf(scope)));
    }
    let removed = world.get::<ActionPlayback>(scope).is_some_and(|playback| {
        playback
            .resolved
            .outcome
            .as_ref()
            .is_ok_and(|result| result.removed.contains(&hit.target))
    });
    if *mode == RevealMode::Retire || (*mode == RevealMode::Release && removed) {
        world
            .get_mut::<ActorDisplay>(target)
            .context("retired recipient display controls are absent")?
            .eligible = false;
    }
    Ok(())
}

/// Delivers pending cues before recipient instruction execution in [`FixedUpdate`].
///
/// Each cue checks its source invocation again before delivery. Replacement drops
/// stale work; paused scenes retain it. A recipient start failure retains the cue
/// and records a root fault, preserving the action for inspection or cancellation.
pub(crate) fn advance(world: &mut World) {
    let mut scopes = world.query::<(Entity, &ActionPlayback, &ResultDelivery, &ChildOf)>();
    let scopes: Vec<_> = scopes
        .iter(world)
        .map(|(scope, _, _, parent)| (scope, parent.parent()))
        .collect();
    for (scope, root) in scopes {
        if world.get::<PlaybackFault>(root).is_some()
            || world
                .get::<TimerHolds>(root)
                .is_some_and(|holds| holds.paused)
        {
            continue;
        }
        while let Some(reveal) = world
            .get::<ResultDelivery>(scope)
            .and_then(|delivery| delivery.pending.front())
            .cloned()
        {
            let valid = world
                .get::<ActorProgram>(reveal.owner.actor)
                .is_some_and(|program| program.id == reveal.owner)
                && world
                    .get::<ProgramState>(reveal.owner.actor)
                    .is_some_and(|state| !matches!(state, ProgramState::Fault { .. }));
            // Reactions may repeat; each target event plays its reaction and sound again.
            let duplicate = world
                .get::<ResultDelivery>(scope)
                .is_some_and(|delivery| delivery.delivered.contains(&reveal.result));
            if !valid || duplicate {
                if let Some(mut delivery) = world.get_mut::<ResultDelivery>(scope) {
                    delivery.pending.pop_front();
                }
                continue;
            }
            let outcome = prepare(world, scope, &reveal).and_then(|(target, hit, react, order)| {
                deliver(world, scope, target, &hit, &reveal.mode, react, order)
            });
            if let Err(failure) = outcome {
                let description = format!("result delivery failed: {failure:#}");
                error!("{description}");
                world.entity_mut(root).insert(PlaybackFault {
                    action: reveal.result.action,
                    description,
                });
                break;
            }
            if let Some(mut delivery) = world.get_mut::<ResultDelivery>(scope) {
                delivery.pending.pop_front();
                match reveal.mode {
                    RevealMode::Reaction => delivery.reactions.push(reveal.result),
                    RevealMode::Result
                    | RevealMode::Snapshot
                    | RevealMode::Retire
                    | RevealMode::Release => delivery.delivered.push(reveal.result),
                }
            }
        }
    }
}
