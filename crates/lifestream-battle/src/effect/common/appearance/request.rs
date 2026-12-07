//! Starts common actor appearances after fixed model-point publication.
//!
//! Actor execution queues a style under its action scope. The request captures
//! the selected attachment and creates a visual invocation using scene assets.
//! Captured placement stays authoritative through playback. Terminal invocations
//! retire after their finite tails; failed startup logs and releases the request.

use super::{AppearanceCatalog, AppearanceKind};
use crate::{
    actor::{
        program::{ActorProgram, ProgramId},
        ActorAttachments, ModelPoints,
    },
    effect::{
        runtime::{
            binding::EffectInputs,
            completion::EffectDrained,
            invocation::{self, EffectFault, EffectPlacement},
        },
        sprite::Billboard,
    },
    presentation::action::{ActionPlayback, PlaybackFault},
    turn::clock::TimerHolds,
};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::battle::ActorPresentation;
use log::error;

/// Retains an actor appearance request until fixed attachment capture.
///
/// Actor execution produces this beneath its action scope. [`advance`] consumes
/// it after model points publish, or removes it when its source is replaced.
#[derive(Component)]
pub(crate) struct AppearanceRequest {
    /// Scheduling actor invocation identity, authoritative until birth.
    pub source: ProgramId,
    /// Actor-selected semantic style retained until birth.
    pub kind: AppearanceKind,
}

/// Marks a cosmetic appearance invocation until its visuals and sounds drain.
///
/// [`advance`] inserts this at birth. [`retire`] removes the owner after terminal
/// drainage or failure; hierarchy ownership also cancels it with its scope.
#[derive(Component)]
pub(crate) struct AppearancePlayback;

/// Queues common appearance instructions beneath the executing action scope.
pub(crate) fn schedule(
    commands: &mut Commands,
    scope: Entity,
    source: &ProgramId,
    operation: &ActorPresentation,
) -> bool {
    let kind = match operation {
        ActorPresentation::ExpandingAura => AppearanceKind::Expanding,
        ActorPresentation::RisingAura => AppearanceKind::Rising,
        ActorPresentation::ContractingAura => AppearanceKind::Contracting,
        ActorPresentation::OrbitingAura => AppearanceKind::Orbiting,
        _ => return false,
    };
    commands.spawn((
        AppearanceRequest {
            source: *source,
            kind,
        },
        ChildOf(scope),
    ));
    true
}

/// Captures attachments after fixed point publication and before effect execution.
///
/// Pause holds pending requests. Replaced actor invocations cancel them. Missing
/// bindings log and remove the request, then fault an owning action for recovery.
/// Cosmetic roots do not hold action continuation; their children own the tail.
pub(crate) fn advance(
    mut commands: Commands,
    roots: Query<(
        &AppearanceCatalog,
        Option<&TimerHolds>,
        Option<&PlaybackFault>,
    )>,
    parents: Query<&ChildOf>,
    actions: Query<&ActionPlayback>,
    actors: Query<(&ActorProgram, &ActorAttachments, &ModelPoints)>,
    requests: Query<(Entity, &AppearanceRequest, &ChildOf)>,
) {
    for (entity, request, parent) in &requests {
        let scope = parent.parent();
        let root = if roots.contains(scope) {
            scope
        } else if let Ok(parent) = parents.get(scope) {
            parent.parent()
        } else {
            error!("Battle appearance aborted: request scope is absent");
            commands.entity(entity).despawn();
            continue;
        };
        let result = (|| -> Result<()> {
            let (catalog, holds, fault) = roots
                .get(root)
                .context("appearance scene assets are absent")?;
            if fault.is_some() {
                commands.entity(entity).despawn();
                return Ok(());
            }
            if holds.is_some_and(|holds| holds.paused) {
                return Ok(());
            }
            let (program, attachments, points) = actors
                .get(request.source.actor)
                .context("appearance actor is absent")?;
            if program.id != request.source {
                commands.entity(entity).despawn();
                return Ok(());
            }
            let point = attachments
                .selectors
                .first()
                .and_then(|point| *point)
                .context("appearance attachment selector is absent")?;
            let anchor = points
                .fixed
                .as_ref()
                .and_then(|points| points.get(point))
                .context("appearance attachment point is absent")?
                .translation();
            ensure!(anchor.is_finite(), "appearance attachment is non-finite");
            let entry = catalog
                .entries
                .iter()
                .find_map(|(kind, effect)| (kind == &request.kind).then_some(effect))
                .context("appearance definition is absent")?;
            let owner = invocation::spawn(
                &mut commands,
                root,
                scope,
                entry,
                "start",
                EffectInputs::Visual {
                    placement: EffectPlacement {
                        captured: Billboard {
                            anchor,
                            offset: Vec3::ZERO,
                            radial: 0.0,
                            roll: 0.0,
                            scale: Vec2::ONE,
                        },
                        actors: vec![request.source.actor],
                        seed: entity.to_bits() ^ request.source.generation.rotate_left(32),
                    },
                },
            )?;
            commands.entity(owner).insert(AppearancePlayback);
            commands.entity(entity).despawn();
            Ok(())
        })();
        if let Err(failure) = result {
            let description = format!("battle appearance aborted: {failure:#}");
            error!("{description}");
            commands.entity(entity).despawn();
            if let Ok(action) = actions.get(scope) {
                commands.entity(root).insert(PlaybackFault {
                    action: action.resolved.id,
                    description,
                });
            }
        }
    }
}

/// Retires cosmetic owners after fixed effect completion publishes terminal state.
pub(crate) fn retire(
    mut commands: Commands,
    owners: Query<
        Entity,
        (
            With<AppearancePlayback>,
            Or<(With<EffectDrained>, With<EffectFault>)>,
        ),
    >,
) {
    for entity in &owners {
        commands.entity(entity).despawn();
    }
}
