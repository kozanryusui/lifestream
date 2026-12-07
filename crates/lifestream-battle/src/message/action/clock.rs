//! Publishes captured action labels while advancing finite scope-owned clocks.
//!
//! Actor instructions supply pending clocks. Fixed processing resolves names on
//! first display and publishes the newest action's label. Pause holds delay and
//! display duration. Replacement, cancellation and faults retire cosmetic work.

use super::{name, ActionLabel, ActionMessageClock, LabelPhase};
use crate::{
    actor::program::ActorProgram,
    ai::catalog::SceneActions,
    presentation::action::{ActionPlayback, PlaybackFault},
    state::BattleSceneRoot,
    turn::{
        clock::TimerHolds,
        command::{ActiveCommand, CommandPhase},
    },
};
use lifestream_app::game::GameMemory;
use lifestream_app::resource::{ItemCatalog, KernelText};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use log::error;

/// Refreshes action-label ownership after actor execution in [`FixedUpdate`].
///
/// Names and duration latch at first display. Script messages retain HUD priority.
/// Missing name data logs and retires its clock while action execution continues.
/// Newer action identities overwrite older labels when cosmetic tails overlap.
pub(crate) fn advance(
    mut commands: Commands,
    memory: Option<Res<GameMemory>>,
    catalog: Option<Res<ItemCatalog>>,
    kernel: Option<Res<KernelText>>,
    roots: Query<(Entity, Option<&TimerHolds>, Option<&PlaybackFault>), With<BattleSceneRoot>>,
    selected: Query<(&ActiveCommand, Option<&SceneActions>)>,
    scopes: Query<(&ActionPlayback, &ChildOf)>,
    actors: Query<&ActorProgram>,
    mut workers: Query<(Entity, &mut ActionMessageClock, &ChildOf)>,
) {
    for (root, _, _) in &roots {
        commands.entity(root).remove::<ActionLabel>();
    }
    let mut ordered: Vec<_> = workers
        .iter()
        .map(|(entity, _, parent)| {
            (
                scopes
                    .get(parent.parent())
                    .map_or(0, |(action, _)| action.resolved.id.sequence),
                entity,
            )
        })
        .collect();
    ordered.sort_unstable_by_key(|(sequence, entity)| (*sequence, entity.to_bits()));
    for (_, entity) in ordered {
        let Ok((_, mut worker, parent)) = workers.get_mut(entity) else {
            continue;
        };
        let Ok((playback, parent)) = scopes.get(parent.parent()) else {
            commands.entity(entity).despawn();
            continue;
        };
        let root = parent.parent();
        let Ok((_, holds, fault)) = roots.get(root) else {
            commands.entity(entity).despawn();
            continue;
        };
        if fault.is_some()
            || actors
                .get(worker.source.actor)
                .map_or(true, |actor| actor.id != worker.source)
        {
            commands.entity(entity).despawn();
            continue;
        }
        let paused = holds.is_some_and(|holds| holds.paused);
        if worker.delay != 0 {
            if !paused {
                worker.delay -= 1;
            }
            continue;
        }
        let result = (|| -> Result<()> {
            if matches!(worker.phase, LabelPhase::Pending) {
                if paused {
                    return Ok(());
                }
                let (active, scene) = selected
                    .get(root)
                    .context("action message command state is absent")?;
                let execution = active
                    .current
                    .as_ref()
                    .context("action message command is absent")?;
                ensure!(
                    matches!(&execution.phase, CommandPhase::Resolved(id) if *id == playback.resolved.id),
                    "action message command belongs to another action"
                );
                let text = name::resolve(
                    &execution.queued.command,
                    playback
                        .resolved
                        .outcome
                        .as_ref()
                        .ok()
                        .and_then(|result| result.label),
                    catalog
                        .as_deref()
                        .context("action message catalog is absent")?,
                    kernel
                        .as_deref()
                        .context("action message kernel text is absent")?,
                    scene,
                )?;
                let speed = memory
                    .as_deref()
                    .context("action message settings are absent")?
                    .memory
                    .config()
                    .settings
                    .battle_message_speed;
                // The default duration (speed >> 2) + 4 counts battle frames.
                worker.phase = LabelPhase::Showing {
                    text,
                    remaining: u16::from(speed >> 2) + 4,
                };
            }
            if let LabelPhase::Showing { text, remaining } = &mut worker.phase {
                if *remaining == 0 {
                    commands.entity(entity).despawn();
                    return Ok(());
                }
                commands
                    .entity(root)
                    .insert(ActionLabel { text: text.clone() });
                if !paused {
                    *remaining -= 1;
                }
            }
            Ok(())
        })();
        if let Err(failure) = result {
            error!("Battle action message aborted: {failure:#}");
            commands.entity(entity).despawn();
        }
    }
}
