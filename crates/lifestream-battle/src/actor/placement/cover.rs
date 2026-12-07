//! Places Cover participants and restores interrupted reactions.
//!
//! Result delivery binds the protected actor to the covering invocation. Fixed
//! actor execution applies the model's placement requests. Cleanup restores both
//! homes after completion, replacement or cancellation and removes the binding.

use super::{ActorExtent, ActorHome, PlacementData};
use super::{PlacementDataItem, PlacementDataReadOnlyItem};
use crate::{
    actor::program::{ActorProgram, ProgramId, ProgramState, ReleaseLevel},
    catalog::BATTLE_SCALE,
    presentation::{action::PlaybackActor, TransformSamples},
};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::battle::ActorMovement;

/// Binds a protected actor to its covering reaction until placement cleanup.
#[derive(Component)]
pub(crate) struct CoverSubject {
    /// Covering actor's invocation identity, authoritative until completion or replacement.
    pub owner: ProgramId,
    /// Roster entity whose home anchors the reaction and whose pose moves aside; it must differ from the owner actor.
    pub protected: Entity,
}

/// Applies Cover placement during fixed instruction execution before motion selection.
///
/// The covering actor takes the protected actor's home and base facing. The
/// protected actor moves along the attacker's displayed forward axis by the
/// native distance scaled by its model, plus the covering model's extent.
/// Native height has no effect on this placement; protected world Y becomes zero.
pub(in crate::actor) fn apply(
    operation: &ActorMovement,
    subject: &CoverSubject,
    source: Entity,
    placements: &mut Query<PlacementData>,
    extents: &Query<&ActorExtent>,
) -> Result<bool> {
    match operation {
        ActorMovement::PlaceFromActor { distance, .. } => {
            let PlacementDataReadOnlyItem {
                samples: source_pose,
                ..
            } = placements
                .get(source)
                .context("Cover attacker placement is absent")?;
            let forward = source_pose.current.rotation * Vec3::Z;
            let PlacementDataReadOnlyItem {
                home,
                samples: pose,
                ..
            } = placements
                .get(subject.protected)
                .context("protected actor placement is absent")?;
            let origin = home.position;
            let facing = home.facing;
            let protected_scale = pose.current.scale.x;
            let PlacementDataReadOnlyItem { samples: pose, .. } = placements
                .get(subject.owner.actor)
                .context("covering actor placement is absent")?;
            let extent = extents
                .get(subject.owner.actor)
                .context("covering actor extent is absent")?;
            let offset = f32::from(*distance) * BATTLE_SCALE * protected_scale
                + extent.distance * pose.current.scale.x;
            let mut destination = origin + forward * offset;
            destination.y = 0.0;
            ensure!(destination.is_finite(), "Cover placement is non-finite");
            let PlacementDataItem {
                samples: mut pose, ..
            } = placements
                .get_mut(subject.owner.actor)
                .context("covering actor placement is absent")?;
            pose.current.translation = origin;
            pose.current.rotation = facing;
            let PlacementDataItem {
                samples: mut pose, ..
            } = placements
                .get_mut(subject.protected)
                .context("protected actor placement is absent")?;
            pose.current.translation = destination;
        }
        ActorMovement::RestoreHome => {
            let PlacementDataItem {
                home,
                samples: mut pose,
                ..
            } = placements
                .get_mut(subject.protected)
                .context("protected actor home is absent")?;
            pose.current.translation = home.position;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Restores Cover participants after fixed actor execution and fault cancellation.
///
/// Completed, held, replaced and unbound invocations release placement ownership.
/// This also handles a reaction interrupted before its model's restoration request.
pub(crate) fn cleanup(
    mut commands: Commands,
    subjects: Query<(Entity, &CoverSubject)>,
    programs: Query<(&ActorProgram, &ProgramState)>,
    participants: Query<&PlaybackActor>,
    mut poses: Query<(&ActorHome, &mut TransformSamples)>,
) {
    for (actor, subject) in &subjects {
        let active = programs.get(actor).is_ok_and(|(program, state)| {
            program.id == subject.owner
                && program.release != ReleaseLevel::Completed
                && matches!(state, ProgramState::Running)
                && participants.contains(actor)
        });
        if active {
            continue;
        }
        for participant in [actor, subject.protected] {
            if let Ok((home, mut pose)) = poses.get_mut(participant) {
                pose.current.translation = home.position;
            }
        }
        commands.entity(actor).remove::<CoverSubject>();
    }
}
