//! Starts actor-selected common impacts after a fixed delay.
//!
//! Actor execution creates scope-owned delay workers. Delay expiry samples the
//! actor's current fixed attachment and starts an unmirrored timeline. Visual
//! pause holds the timeline while the delay continues counting down.

use super::{request, timeline};
use crate::{
    actor::{
        placement::ActorExtent,
        program::{ActorProgram, ProgramId},
        ActorAttachments, ModelPoints,
    },
    effect::{common::impacts::ImpactCatalog, sprite::Billboard},
    presentation::action::{ActionPlayback, PlaybackFault},
};

use anyhow::{ensure, Result};
use bevy::prelude::*;
use lifestream_formats::battle::ActorPresentation;
use log::error;

/// Retains an actor-selected delay until its attachment can start an impact.
#[derive(Component)]
pub(crate) struct DelayedImpact {
    /// Actor-owned invocation checked until the delayed impact starts.
    pub owner: ProgramId,
    /// Invocation-selected visual table from 0x00 through 0x47.
    pub visual: u8,
    /// Worker-owned delay in battle frames; an update observing zero starts the timeline.
    pub remaining: u8,
}

/// Schedules [`ActorPresentation::TimedVisual`] under the executing action scope.
///
/// The actor's current attachment is sampled when the delay expires. Other
/// presentation operations return false for their own scheduling adapter.
pub(crate) fn schedule(
    commands: &mut Commands,
    scope: Entity,
    owner: &ProgramId,
    operation: &ActorPresentation,
) -> Result<bool> {
    let ActorPresentation::TimedVisual { delay, visual } = operation else {
        return Ok(false);
    };
    ensure!(
        *visual <= 0x47,
        "common actor impact selector exceeds the catalog"
    );
    commands.spawn((
        DelayedImpact {
            owner: *owner,
            visual: *visual,
            remaining: *delay,
        },
        ChildOf(scope),
    ));
    Ok(true)
}

/// Expires actor delays after fixed pose publication and before impact timeline execution.
///
/// The birth update decrements a nonzero delay. Visual pause permits delay expiry;
/// the resulting timeline observes the scene hold. Replaced actor invocations drop
/// pending workers. Preparation failure retains the worker and faults its action.
pub(crate) fn advance(
    mut commands: Commands,
    scopes: Query<(&ActionPlayback, &ChildOf)>,
    roots: Query<(&ImpactCatalog, Option<&PlaybackFault>)>,
    actors: Query<(&ActorProgram, &ActorAttachments, &ModelPoints, &ActorExtent)>,
    mut workers: Query<(Entity, &mut DelayedImpact, &ChildOf)>,
) {
    for (entity, mut worker, parent) in &mut workers {
        let Ok((action, root)) = scopes.get(parent.parent()) else {
            commands.entity(entity).despawn();
            continue;
        };
        let Ok((program, attachments, points, extent)) = actors.get(worker.owner.actor) else {
            commands.entity(entity).despawn();
            continue;
        };
        if program.id != worker.owner {
            commands.entity(entity).despawn();
            continue;
        }
        let Ok((catalog, fault)) = roots.get(root.parent()) else {
            continue;
        };
        if fault.is_some() {
            continue;
        }
        if worker.remaining != 0 {
            worker.remaining -= 1;
            continue;
        }
        let prepared = request::sample(attachments, points, extent).and_then(|(anchor, radial)| {
            timeline::start(
                &mut commands,
                root.parent(),
                parent.parent(),
                worker.visual,
                catalog,
                Billboard {
                    anchor,
                    radial,
                    offset: Vec3::ZERO,
                    roll: 0.0,
                    scale: Vec2::ONE,
                },
            )
        });
        match prepared {
            Ok(_) => {
                commands.entity(entity).despawn();
            }
            Err(failure) => {
                let description = format!("delayed actor impact failed: {failure:#}");
                error!("{description}");
                commands.entity(root.parent()).insert(PlaybackFault {
                    action: action.resolved.id,
                    description,
                });
            }
        }
    }
}
