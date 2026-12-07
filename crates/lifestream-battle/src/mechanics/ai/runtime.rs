//! Owns battle AI invocation state and executes actor setup.
//!
//! The scene owns VM scratch and party aliases. Invocations refresh live host
//! masks and retain accepted outputs in order. Failed scripts preserve earlier
//! writes and outputs, log their identity and stop that script for this scene.
//! Dispatch failures request fixed recovery so command holds can be released.

use super::{
    catalog::AiPrograms,
    formation::{self, PendingFormationScripts},
    globals,
    host::CombatHost,
    status::{ScriptScratch, MODEL_SIZE_ORDINARY},
};
use crate::{
    action::result::ResolvedActions,
    actor::{
        appearance::status::{ModelResize, ModelResizes},
        pose::{self, HurtAction},
        program::ChildStreams,
    },
    chain,
    combatant::{
        enemy::EnemyMember,
        party::PartyMember,
        state::{ActorFlags, AiActor},
        ActorId, ActorIdentity,
    },
    turn::command::{ActiveCommand, SchedulingClass},
};

use anyhow::{ensure, Context as ContextExt, Error, Result};
use bevy::prelude::*;
use lifestream_vm_battle::{actor::ActorSlot, party::PartyGroup, BattleVm, Invocation};
use log::error;
use std::num::NonZeroU32;

/// Retains VM scratch and setup progress for the accepted battle.
#[derive(Component, Default)]
pub(crate) struct AiRuntime {
    /// VM-owned actor scratch and party aliases retained across invocations.
    vm: BattleVm,
    /// Setup latch set before setup scripts run, preventing repeated side effects.
    initialized: bool,
    /// Scene-owned script identities disabled after their first execution failure.
    aborted: Vec<ScriptKey>,
}

/// Identifies a script whose failed invocation must not be retried in this scene.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ScriptKey {
    /// Selects an actor script kind in the actor's current program group.
    Actor {
        /// Invocation-owned actor lane within the VM's actor domain.
        lane: ActorSlot,
        /// Program-catalog group resolved from the actor or party alias before invocation.
        group: usize,
        /// Invocation-owned script kind in `0..16`.
        kind: usize,
    },
    /// Selects a formation script from its live group and kind.
    Formation {
        /// Invocation-owned formation group in `0..4`.
        group: usize,
        /// Invocation-owned script kind in `0..8`.
        kind: usize,
    },
}

/// Selects the pending work that fixed AI recovery cancels.
pub(crate) enum FaultSource {
    /// Cancels a failed dispatch's selected command and pending formation kinds.
    Dispatch,
    /// Discards the rejected output at the head of the admission queue.
    Output,
    /// Discards a message whose expansion or command hook failed.
    Message,
    /// Discards a message barrier whose command hook failed.
    MessageBarrier,
}

/// Requests logged cancellation of failed AI dispatch or output admission.
///
/// Producers insert this on the scene root. Fixed recovery consumes it, releases
/// orphaned readiness holds and permits later dispatch during the same scene.
#[derive(Component)]
pub(crate) struct AiFault {
    /// Producer-selected diagnostic logged before fixed recovery consumes it.
    pub description: String,
    /// Producer-selected work boundary consumed by fixed recovery.
    pub(super) source: FaultSource,
}

/// Executes an actor script while preserving VM ownership on every return path.
///
/// An actor whose hurt selector the script changes has the old reaction stream
/// replaced in its pending results ([`ResolvedActions::rebind_reactions`]). An
/// actor whose model size the script changes gets a [`ModelResize`] that plays
/// after the actions already resolved.
pub(super) fn invoke(
    world: &mut World,
    root: Entity,
    lane: &ActorSlot,
    kind: usize,
    class: SchedulingClass,
) -> Result<u32> {
    ensure!(kind < 16, "AI script kind exceeds the pending mask");
    world
        .get_mut::<PendingFormationScripts>(root)
        .context("AI formation dispatch state is absent")?
        .mask |= 1u16 << kind;
    let programs = world
        .get::<AiPrograms>(root)
        .context("AI programs are absent")?
        .clone();
    let mut actors = world.query::<(Entity, &AiActor)>();
    let entity = actors
        .iter(world)
        .find_map(|(entity, actor)| (&actor.slot == lane).then_some(entity))
        .context("AI invocation actor is absent")?;
    let party = world.get::<PartyMember>(entity).map(|member| {
        (
            member.initial.character_id.to_raw(),
            member.initial.kernel_scripts,
        )
    });
    let enemy = world.get::<EnemyMember>(entity).map(|member| member.group);
    let (program, group, party_group) = if let Some((party, kernel_scripts)) = party {
        // A member without kernel scripts runs none, as a group without scripts.
        if !kernel_scripts {
            return Ok(0);
        }
        let group = world
            .get::<AiRuntime>(root)
            .context("AI runtime is absent")?
            .vm
            .resolve_party_group(&PartyGroup::try_from(usize::from(party))?)?;
        (programs.party, usize::from(&group), Some(group))
    } else {
        (
            programs.enemy,
            usize::from(enemy.context("AI actor has no script group")?),
            None,
        )
    };
    let Some(script) = program.script(group, kind) else {
        return Ok(0);
    };
    globals::refresh(world, root, lane)?;
    let mut hurts = world.query::<(&ActorIdentity, &HurtAction)>();
    let before: Vec<(ActorId, u8)> = hurts
        .iter(world)
        .map(|(identity, hurt)| (identity.id, hurt.selector))
        .collect();
    let mut sizes = world.query_filtered::<(Entity, Option<&ScriptScratch>), With<ActorIdentity>>();
    let sizes_before: Vec<(Entity, u8)> = sizes
        .iter(world)
        .map(|(entity, scratch)| {
            (
                entity,
                scratch.map_or(MODEL_SIZE_ORDINARY, |scratch| scratch.model_size),
            )
        })
        .collect();
    let count = execute(
        world,
        root,
        &Invocation {
            script,
            actor: *lane,
            party_group,
        },
        class,
        ScriptKey::Actor {
            lane: *lane,
            group,
            kind,
        },
    )
    .with_context(|| format!("AI lane {} kind {kind}", usize::from(lane)))?;
    // A changed hurt selector also applies to the actor's results that have not
    // started playback.
    let after: Vec<(ActorId, u8)> = hurts
        .iter(world)
        .map(|(identity, hurt)| (identity.id, hurt.selector))
        .collect();
    // Scenes before their first resolution have no results to rebind.
    if let Some(mut resolved) = world.get_mut::<ResolvedActions>(root) {
        for (actor, new) in after {
            if let Some((_, old)) = before.iter().find(|(id, _)| *id == actor) {
                if *old != new {
                    resolved.rebind_reactions(&actor, *old, new);
                }
            }
        }
    }
    let last = world
        .get::<ResolvedActions>(root)
        .and_then(|resolved| resolved.pending.back())
        .map(|action| action.id);
    let resizes: Vec<ModelResize> = sizes
        .iter(world)
        .filter_map(|(entity, scratch)| {
            let size = scratch.map_or(MODEL_SIZE_ORDINARY, |scratch| scratch.model_size);
            sizes_before
                .iter()
                .any(|(before, old)| *before == entity && *old != size)
                .then_some(ModelResize {
                    actor: entity,
                    size,
                    after: last,
                })
        })
        .collect();
    if !resizes.is_empty() {
        world
            .get_entity_mut(root)
            .context("AI scene disappeared after execution")?
            .entry::<ModelResizes>()
            .or_insert_with(ModelResizes::default)
            .into_mut()
            .entries
            .extend(resizes);
    }
    Ok(count)
}

/// Executes an invocation and restores scene VM ownership before returning.
///
/// Script failure logs its identity and disables that script for this scene.
/// Earlier writes and outputs remain accepted; aborted or disabled execution
/// returns zero. Infrastructure failures request recovery through the caller.
pub(super) fn execute(
    world: &mut World,
    root: Entity,
    invocation: &Invocation<'_>,
    class: SchedulingClass,
    key: ScriptKey,
) -> Result<u32> {
    let limit = NonZeroU32::new(100_000).context("AI instruction budget is zero")?;
    let mut runtime = world
        .get_entity_mut(root)
        .context("AI scene disappeared")?
        .take::<AiRuntime>()
        .context("AI runtime is absent")?;
    let outcome = if runtime.aborted.contains(&key) {
        Ok(0)
    } else {
        match runtime
            .vm
            .run(invocation, &mut CombatHost { world, root, class }, limit)
        {
            Ok(count) => Ok(count),
            Err(failure) => {
                error!("Battle AI script {key:?} aborted: {failure:#}");
                runtime.aborted.push(key);
                Ok(0)
            }
        }
    };
    world
        .get_entity_mut(root)
        .context("AI scene disappeared after execution")?
        .insert(runtime);
    outcome
}

/// Executes setup in [`Last`] after AI registration and before fixed battle ticks.
pub(crate) fn initialize(world: &mut World) {
    let outcome = (|| -> Result<()> {
        let mut roots = world.query_filtered::<Entity, (With<AiRuntime>, Without<AiFault>)>();
        let Ok(root) = roots.single(world) else {
            return Ok(());
        };
        let initialized = world
            .get::<AiRuntime>(root)
            .context("AI runtime is absent")?
            .initialized;
        if !initialized {
            world
                .get_mut::<AiRuntime>(root)
                .context("AI runtime disappeared")?
                .initialized = true;
            let mut actors = world.query::<&AiActor>();
            let mut lanes: Vec<_> = actors.iter(world).map(|actor| actor.slot).collect();
            lanes.sort_by_key(|lane| usize::from(lane));
            for lane in lanes {
                invoke(world, root, &lane, 0, SchedulingClass::try_from(0)?)?;
            }
            latch_child_streams(world);
            pose::show_script_idle(world);
            formation::flush(world, root)?;
            chain::restore(world, root)?;
            chain::setup(world, root)?;
        }
        Ok(())
    })();
    if let Err(error) = outcome {
        fault(world, error, FaultSource::Dispatch);
    }
}

/// Runs the setup scripts (kind 0) of the enemies that a formation transition installs.
///
/// The transition calls this after it replaces the enemy actors and the enemy
/// and formation programs. Enemy lane scratch starts at zero, and enemy and
/// formation scripts that failed before can run again. Party scratch, party
/// aliases and the globals keep their values. Formation scripts do not run:
/// the pending formation kinds keep the values they had before the call.
pub(crate) fn setup_enemies(world: &mut World, root: Entity) -> Result<()> {
    let mut runtime = world
        .get_mut::<AiRuntime>(root)
        .context("AI runtime is absent")?;
    for index in 4..10 {
        runtime.vm.reset_scratch(&ActorSlot::try_from(index)?);
    }
    runtime.aborted.retain(|key| match key {
        ScriptKey::Actor { lane, .. } => usize::from(lane) < 4,
        ScriptKey::Formation { .. } => false,
    });
    let pending = world
        .get::<PendingFormationScripts>(root)
        .context("AI formation dispatch state is absent")?
        .mask;
    let mut actors = world.query_filtered::<&AiActor, With<EnemyMember>>();
    let mut lanes: Vec<_> = actors.iter(world).map(|actor| actor.slot).collect();
    lanes.sort_by_key(|lane| usize::from(lane));
    for lane in lanes {
        invoke(world, root, &lane, 0, SchedulingClass::try_from(0)?)?;
    }
    latch_child_streams(world);
    pose::show_script_idle(world);
    world
        .get_mut::<PendingFormationScripts>(root)
        .context("AI formation dispatch state disappeared")?
        .mask = pending;
    Ok(())
}

/// Latches [`ChildStreams`] on every enemy from [`ActorFlags::hosts_child_streams`] after its setup script.
///
/// Setup scripts can change the flag; later writes leave the latch unchanged.
fn latch_child_streams(world: &mut World) {
    let mut enemies = world.query_filtered::<(Entity, &ActorFlags), With<EnemyMember>>();
    let latches: Vec<_> = enemies
        .iter(world)
        .map(|(entity, flags)| (entity, flags.hosts_child_streams))
        .collect();
    for (entity, accepts) in latches {
        if accepts {
            world.entity_mut(entity).insert(ChildStreams);
        } else {
            world.entity_mut(entity).remove::<ChildStreams>();
        }
    }
}

/// Records a script or output-consumer failure while retaining accepted writes and outputs.
pub(crate) fn fault(world: &mut World, error: Error, source: FaultSource) {
    let description = format!("{error:#}");
    let mut roots = world.query_filtered::<Entity, With<ActiveCommand>>();
    if let Ok(root) = roots.single(world) {
        if let Ok(mut root) = world.get_entity_mut(root) {
            root.insert(AiFault {
                description,
                source,
            });
        }
    }
}
