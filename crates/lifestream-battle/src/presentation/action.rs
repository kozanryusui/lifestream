//! Transfers resolved actions into scene-owned actor playback scopes.
//!
//! Resolution retains immutable results until fixed playback selection succeeds.
//! A scope owns those results, choreography and actor bindings through retirement.
//! Selection failures request cancellation; fixed recovery releases command holds.

use super::{
    cue::{ResultCueFlag, ResultDelivery},
    selection::{self, PlaybackPlan},
    TransformSamples,
};
use crate::{
    action::result::{
        ActionId, ActorReaction, FailurePresentation, ResolvedAction, ResolvedActions,
    },
    actor::{
        appearance::status::{ModelResizes, ResizeWorker, ScaleGrowth, StatusScale},
        placement::{ActorHome, ActorRole, FormationArrangement},
        pose::{IdlePose, ScriptIdle},
        program::{self, ActorProgram, ProgramId},
    },
    ai::{catalog::SceneActions, runtime::AiFault},
    camera::{CameraContinuation, CameraGate},
    combatant::{
        enemy::EnemyMember, state::AiActor, status::StatusState, ActorIdentity, BattleRoster,
    },
    effect::control::EffectControl,
    message,
    turn::{
        clock::TimerHolds,
        command::{ActiveCommand, CommandPhase},
        prompt,
    },
};
use lifestream_app::resource::ItemCatalog;

use anyhow::{anyhow, ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::{BattleLayout, StatusEffect};
use log::error;
use std::f32::consts::PI;

/// Owns an action's immutable results and selected source invocation.
#[derive(Component)]
pub(crate) struct ActionPlayback {
    /// Resolution-produced results retained until playback retirement.
    pub resolved: ResolvedAction,
    /// Selection-produced choreography authoritative throughout this scope.
    pub plan: PlaybackPlan,
    /// Source invocation whose release contributes to playback completion.
    ///
    /// Each closing stream of [`PlaybackPlan::closing`] replaces it when it starts.
    pub source: ProgramId,
}

/// Selects individual or group placement for the active visual group.
#[derive(Debug)]
pub(crate) enum PlaybackSubject {
    /// Uses the target's placement, preserving the protected actor's anchor during Cover.
    Actor(
        /// Scene-owned placement entity retained throughout this group.
        Entity,
    ),
    /// Uses the group's distinct target placements.
    Group,
}

/// Retains actor-relative subjects for the active visual group.
#[derive(Component)]
pub(crate) struct PlaybackBindings {
    /// Acting placement entity retained throughout the action scope.
    pub acting: Entity,
    /// Result-count-selected placement mode, authoritative for the current group.
    pub subject: PlaybackSubject,
    /// Distinct target placements in first-occurrence order; intercepted hits use protected actors.
    pub targets: Vec<Entity>,
}

/// Binds a participating actor to the scope supplying its action-relative subjects.
#[derive(Component)]
pub(crate) struct PlaybackActor {
    /// Scene-owned scope supplying bindings while this actor invocation executes.
    pub scope: Entity,
}

/// Identifies the action scope retaining command ownership.
#[derive(Component)]
pub(crate) struct ActivePlayback {
    /// Scene child whose completion releases the resolved command.
    pub scope: Entity,
}

/// Requests cancellation of an action whose required presentation failed.
///
/// Presentation producers insert this on the scene root. Fixed recovery logs
/// and consumes it before command completion, releasing ownership and allowing
/// cancellation to remove the action hierarchy before the next preparation pass.
#[derive(Component)]
pub(crate) struct PlaybackFault {
    /// Producer-selected action identity whose presentation must be cancelled.
    pub action: ActionId,
    /// Producer-selected failure description logged by fixed recovery.
    pub description: String,
}

/// Completes a [`FailurePresentation::Silent`] action without a playback scope.
///
/// Shows the self result's messages at once, then releases the command and the
/// actor's turn as a played action does at retirement. No stream, camera or
/// label plays.
fn finish_silent(world: &mut World, root: Entity, id: &ActionId) -> Result<()> {
    let resolved = world
        .get_mut::<ResolvedActions>(root)
        .and_then(|mut actions| actions.pending.pop_front())
        .context("silent action left the outbox")?;
    let result = resolved
        .outcome
        .as_ref()
        .map_err(|failure| anyhow!("{failure}"))?;
    // The silent action must own the active command it releases.
    world
        .get::<ActiveCommand>(root)
        .and_then(|active| active.current.as_ref())
        .filter(
            |execution| matches!(&execution.phase, CommandPhase::Resolved(owned) if owned == id),
        )
        .context("silent action does not own the active command")?;
    let acting = *world
        .get::<BattleRoster>(root)
        .and_then(|roster| roster.actors.get(&resolved.actor))
        .context("silent action actor is absent")?;
    let source = world
        .get::<AiActor>(acting)
        .context("silent action actor lane is absent")?
        .slot;
    for message in result.leading.iter().chain(
        result
            .groups
            .iter()
            .flat_map(|group| &group.hits)
            .flat_map(|hit| &hit.messages),
    ) {
        message::announce(world, source, message, None)?;
    }
    if let Some(mut active) = world.get_mut::<ActiveCommand>(root) {
        active.current = None;
    }
    if let Some(mut holds) = world.get_mut::<TimerHolds>(root) {
        holds.effect = false;
    }
    Ok(())
}

/// Checks command ownership and resolves choreography before replacing actor state.
fn prepare(
    world: &World,
    root: Entity,
    action: &ResolvedAction,
) -> Result<(PlaybackPlan, PlaybackBindings)> {
    let execution = world
        .get::<ActiveCommand>(root)
        .and_then(|active| active.current.as_ref())
        .context("resolved command is absent")?;
    ensure!(
        matches!(&execution.phase, CommandPhase::Resolved(id) if *id == action.id)
            && execution.queued.actor == action.actor,
        "resolved action does not own the active command"
    );
    let result = action
        .outcome
        .as_ref()
        .map_err(|failure| anyhow!("{failure}"))?;
    let roster = world
        .get::<BattleRoster>(root)
        .context("playback roster is absent")?;
    let acting = *roster
        .actors
        .get(&action.actor)
        .context("playback actor is absent")?;
    let identity = world
        .get::<ActorIdentity>(acting)
        .context("playback actor identity is absent")?;
    let target_sources: Vec<_> = roster
        .actors
        .iter()
        .filter_map(|(id, entity)| {
            world
                .get::<ActorIdentity>(*entity)
                .map(|identity| (*id, identity.source.clone()))
        })
        .collect();
    let plan = selection::select(
        &execution.queued.command,
        execution.queued.quadra_repeat(),
        &identity.source,
        world
            .get::<StatusState>(acting)
            .is_some_and(|statuses| statuses.settled.contains(&StatusEffect::Frog)),
        world.get::<EnemyMember>(acting),
        world.get::<SceneActions>(root),
        world.get_resource::<ItemCatalog>(),
        result,
        &target_sources,
    )?;
    let group = result.groups.first().context("playback group is absent")?;
    let mut targets = Vec::new();
    for hit in &group.hits {
        let target = match &hit.presentation.reaction {
            ActorReaction::Cover { protected } => protected,
            _ => &hit.target,
        };
        let entity = *roster
            .actors
            .get(target)
            .context("playback target is absent")?;
        if !targets.contains(&entity) {
            targets.push(entity);
        }
    }
    let subject = if group.hits.len() == 1 {
        PlaybackSubject::Actor(
            *targets
                .first()
                .context("playback selection has no target")?,
        )
    } else {
        PlaybackSubject::Group
    };
    Ok((
        plan,
        PlaybackBindings {
            acting,
            subject,
            targets,
        },
    ))
}

/// Starts resolved action playback in [`FixedUpdate`] after AI reactions and before actor execution.
///
/// Preparation checks finish before stream replacement or outbox transfer.
/// An acting enemy's [`ScriptIdle`] becomes its shown [`IdlePose`] first.
/// Paused scenes preserve ownership; pending faults wait for fixed cancellation.
pub(crate) fn advance(world: &mut World) {
    let mut scenes = world.query_filtered::<Entity, (
        With<ResolvedActions>,
        Without<ActivePlayback>,
        Without<PlaybackFault>,
        Without<AiFault>,
    )>();
    let Ok(root) = scenes.single(world) else {
        return;
    };
    if world
        .get::<TimerHolds>(root)
        .is_some_and(|holds| holds.paused)
    {
        return;
    }
    // A script size change holds later actions until its growth finishes.
    let mut resizing = world.query_filtered::<(), With<ResizeWorker>>();
    if resizing.iter(world).next().is_some() || start_resize(world, root) {
        return;
    }
    let Some(action) = world
        .get::<ResolvedActions>(root)
        .and_then(|actions| actions.pending.front())
    else {
        return;
    };
    let id = action.id;
    let actor = action.actor.value;
    let silent = action
        .outcome
        .as_ref()
        .is_ok_and(|result| result.failure == Some(FailurePresentation::Silent));
    if silent {
        if let Err(error) = finish_silent(world, root, &id) {
            error!("Battle silent failure of actor {actor} failed: {error:#}");
            world.entity_mut(root).insert(PlaybackFault {
                action: id,
                description: format!("{error:#}"),
            });
        }
        return;
    }
    let outcome = prepare(world, root, action).and_then(|(plan, bindings)| {
        let arrangement = world
            .get::<FormationArrangement>(root)
            .context("playback arrangement is absent")?;
        let role = world
            .get::<ActorRole>(bindings.acting)
            .context("playback actor side is absent")?;
        let half_turn = matches!(
            (&arrangement.layout, role),
            (BattleLayout::BackAttack, ActorRole::Party)
                | (BattleLayout::Preemptive, ActorRole::Enemy)
        );
        ensure!(
            world.get::<ActorHome>(bindings.acting).is_some()
                && world.get::<TransformSamples>(bindings.acting).is_some(),
            "playback placement is absent"
        );
        // An acting enemy shows its script idle request from its own action on,
        // so the action's return to idle uses it.
        if let Some(script) = world.get::<ScriptIdle>(bindings.acting).cloned() {
            if let Some(mut pose) = world.get_mut::<IdlePose>(bindings.acting) {
                pose.selector = script.selector;
            }
        }
        let source = program::start(world, bindings.acting, plan.stream)?;
        if let Some(mut program) = world.get_mut::<ActorProgram>(bindings.acting) {
            program.cursor.continuation = plan.continuation;
        }
        if half_turn {
            if let Some(mut home) = world.get_mut::<ActorHome>(bindings.acting) {
                home.facing = Quat::from_rotation_y(-PI);
            }
            if let Some(mut pose) = world.get_mut::<TransformSamples>(bindings.acting) {
                pose.current.rotation = Quat::from_rotation_y(-PI);
            }
        }
        Ok((plan, bindings, source))
    });
    match outcome {
        Ok((plan, bindings, source)) => {
            let Some(resolved) = world
                .get_mut::<ResolvedActions>(root)
                .and_then(|mut actions| actions.pending.pop_front())
            else {
                world.entity_mut(root).insert(PlaybackFault {
                    action: id,
                    description: "resolved outbox disappeared during playback transfer".to_owned(),
                });
                return;
            };
            let acting = bindings.acting;
            let effect = EffectControl::new(&plan);
            let camera = CameraContinuation::new(plan.camera);
            let scope = world
                .spawn((
                    ActionPlayback {
                        resolved,
                        plan,
                        source,
                    },
                    bindings,
                    ResultCueFlag::default(),
                    ResultDelivery::default(),
                    effect,
                    camera,
                    CameraGate::default(),
                    Transform::default(),
                    Visibility::default(),
                    ChildOf(root),
                ))
                .id();
            world.entity_mut(acting).insert(PlaybackActor { scope });
            world.entity_mut(root).insert(ActivePlayback { scope });
            prompt::begin(world, root);
            // Leading texts show while the action plays, so they queue now
            // without waiting for its playback.
            let leading = world
                .get::<ActionPlayback>(scope)
                .and_then(|playback| playback.resolved.outcome.as_ref().ok())
                .map(|result| result.leading.clone())
                .unwrap_or_default();
            if !leading.is_empty() {
                let announced = world
                    .get::<AiActor>(acting)
                    .map(|actor| actor.slot)
                    .context("playback actor lane is absent")
                    .and_then(|lane| {
                        leading
                            .iter()
                            .try_for_each(|message| message::announce(world, lane, message, None))
                    });
                if let Err(error) = announced {
                    error!("Battle leading text of actor {actor} failed: {error:#}");
                    world.entity_mut(root).insert(PlaybackFault {
                        action: id,
                        description: format!("{error:#}"),
                    });
                }
            }
        }
        Err(error) => {
            let description = format!("{error:#}");
            let command = world
                .get::<ActiveCommand>(root)
                .and_then(|active| active.current.as_ref())
                .map(|execution| format!("{:?}", execution.queued.command));
            error!(
                "Battle playback selection failed for actor {}, command {}: {description}",
                actor,
                command.as_deref().unwrap_or("absent")
            );
            world.entity_mut(root).insert(PlaybackFault {
                action: id,
                description,
            });
        }
    }
}

/// Starts the first queued model size change once the actions before it have played.
///
/// The growth adds `|size / 16 - scale| / 16` to the model scale on 16 updates,
/// whether the size grows or shrinks; stock scripts only grow. Returns whether a
/// worker started.
fn start_resize(world: &mut World, root: Entity) -> bool {
    let pending = world.get::<ResolvedActions>(root);
    let due = world
        .get::<ModelResizes>(root)
        .and_then(|resizes| resizes.entries.front())
        .is_some_and(|entry| {
            entry.after.as_ref().is_none_or(|after| {
                pending
                    .is_none_or(|actions| actions.pending.iter().all(|action| action.id != *after))
            })
        });
    if !due {
        return false;
    }
    let Some(entry) = world
        .get_mut::<ModelResizes>(root)
        .and_then(|mut resizes| resizes.entries.pop_front())
    else {
        return false;
    };
    let Some(scale) = world.get::<StatusScale>(entry.actor) else {
        return false;
    };
    // The size byte is signed; size << 8 is the Q12 target scale, so size / 16.
    let target = f32::from(entry.size as i8) / 16.0;
    let step = (target - (scale.current + scale.growth)).abs() / 16.0;
    world.spawn((
        ScaleGrowth {
            actors: vec![entry.actor],
            step,
            remaining: 16,
        },
        ResizeWorker,
        ChildOf(root),
    ));
    true
}
