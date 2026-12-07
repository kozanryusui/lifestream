//! Links an actor's placement to a model point of another actor.
//!
//! An actor stream links its action's subject to one of the acting actor's model
//! points, as an enemy carries a party member it eats. [`follow`] moves each linked
//! actor onto its owner's point on every fixed update until the stream releases
//! the link, which returns the actor to its home position and base facing.

use super::PlacementData;
use super::PlacementDataItem;
use crate::{
    actor::points::ModelPoints,
    presentation::{
        action::{PlaybackBindings, PlaybackSubject},
        TransformSamples,
    },
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::battle::ActorMovement;
use std::f32::consts::PI;

/// Places an actor on a model point of its owner.
///
/// The owner's stream inserts it and removes it on release.
#[derive(Component)]
pub(crate) struct TransformLink {
    /// Acting actor whose model point carries the linked actor.
    pub owner: Entity,
    /// Owner model point index, including the implicit motion root at zero.
    pub point: usize,
    /// Linked actor rotation relative to the owner point, in Bevy battle axes.
    pub local: Quat,
}

/// Applies a link request and reports whether the request belongs here.
///
/// The subject is the action's individual recipient, or the first recipient of a group.
pub(in crate::actor) fn apply(
    commands: &mut Commands,
    operation: &ActorMovement,
    actor: Entity,
    bindings: &PlaybackBindings,
    placements: &mut Query<PlacementData>,
) -> Result<bool> {
    let subject = match bindings.subject {
        PlaybackSubject::Actor(target) => target,
        PlaybackSubject::Group => *bindings
            .targets
            .first()
            .context("link group has no targets")?,
    };
    match operation {
        ActorMovement::LinkTarget { point } => {
            // The target link also sets the actor's local Z rotation to native `0x800`,
            // a half turn. A half turn about native Z is a half turn about Bevy Z.
            commands.entity(subject).insert(TransformLink {
                owner: actor,
                point: usize::from(*point),
                local: Quat::from_rotation_z(PI),
            });
        }
        ActorMovement::LinkSelected { point } => {
            commands.entity(subject).insert(TransformLink {
                owner: actor,
                point: usize::from(*point),
                local: Quat::IDENTITY,
            });
        }
        ActorMovement::ReleaseLink => {
            commands.entity(subject).remove::<TransformLink>();
            let PlacementDataItem {
                home,
                samples: mut pose,
                ..
            } = placements
                .get_mut(subject)
                .context("linked actor placement is absent")?;
            pose.current.translation = home.position;
            pose.current.rotation = home.facing;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Moves linked actors onto their owners' fixed model points in [`FixedUpdate`].
///
/// Runs after fixed model-point publication; a missing owner point leaves the
/// linked actor in place for the update. The owner's carrier track is removed
/// from the point, since the linked actor's carrier applies when it is drawn. Fixed publication must run again afterward
/// so cameras and effects read the linked pose during this update.
pub(crate) fn follow(
    links: Query<(Entity, &TransformLink)>,
    points: Query<&ModelPoints>,
    mut samples: Query<&mut TransformSamples>,
) {
    for (actor, link) in &links {
        let Some(point) = points
            .get(link.owner)
            .ok()
            .and_then(|points| {
                // The linked actor's own carrier track moves it again when drawn.
                let point = points.fixed.as_ref()?.get(link.point)?;
                Some(points.carrier_fixed.affine().inverse() * point.affine())
            })
            .map(GlobalTransform::from)
        else {
            continue;
        };
        if let Ok(mut pose) = samples.get_mut(actor) {
            let (_, rotation, translation) = point.to_scale_rotation_translation();
            pose.current.translation = translation;
            pose.current.rotation = rotation * link.local;
        }
    }
}
