//! Moves drawn actor models, shadows and the selection pointer with the stage tracks that carry them.
//!
//! Stage spawning inserts [`StageCarriers`] on the scene root. Each update the
//! presented poses of actors, their shadows, the selection pointer and auxiliary
//! models compose with the interpolated pose of their carrier track. The
//! pointer uses the track of the actor it marks. Fixed actor placement stays at
//! its stage-local position. Fixed and presented model points include the track
//! (see [`crate::actor::ModelPoints`]), so effects, cameras and screen markers
//! anchored to actors follow the drawn models.
//!
//! | Stage style | Party | Enemies | Auxiliary models |
//! | --- | --- | --- | --- |
//! | Scrolling pairs (style 2, stage 18) | track 0 | track 1 | track 1 |
//! | Other styles | track 0 | track 0 | none (view) |
//!
//! In style 2 tracks 0 and 1 oscillate in opposite phase. In style 0 (stage 71)
//! track 0 vibrates. The other styles keep track 0 stationary.

use super::motion::StageMotion;
use crate::{
    actor::{auxiliary::placement::AuxiliaryPlacement, placement::ActorRole},
    combatant::ActorIdentity,
    menu::hud::pointer::SelectionPointer,
    presentation::TransformSamples,
    shadow::ActorShadow,
};

use bevy::prelude::*;

/// Selects the stage track entities that carry drawn actor models.
///
/// Stage spawning produces it on the scene root; [`present`] consumes it until
/// the scene root is removed. Track poses are parent-local to the stage geometry
/// root but exclude its stage-wide Y shift, which does not apply to actors.
#[derive(Component)]
pub(crate) struct StageCarriers {
    /// Track that carries party models and their shadows.
    pub party: Entity,
    /// Track that carries enemy models and their shadows.
    pub enemy: Entity,
    /// Track that carries auxiliary models; absence draws them through the view.
    pub auxiliary: Option<Entity>,
}

/// Composes presented actor, shadow, pointer and auxiliary poses with their carrier tracks in [`Update`].
///
/// Runs after base interpolation and staged placement replace the presented
/// poses, and before transform propagation. It changes only presentation
/// transforms of entities with fixed samples, so the next interpolation
/// replaces them again and the track offset never accumulates.
pub(crate) fn present(
    roots: Query<&StageCarriers>,
    tracks: Query<&Transform, With<StageMotion>>,
    roles: Query<&ActorRole>,
    mut actors: Query<
        (&ActorRole, &mut Transform),
        (
            With<ActorIdentity>,
            With<TransformSamples>,
            Without<StageMotion>,
            Without<ActorShadow>,
        ),
    >,
    mut shadows: Query<
        (&ActorShadow, &mut Transform),
        (
            With<TransformSamples>,
            Without<ActorIdentity>,
            Without<StageMotion>,
        ),
    >,
    mut auxiliary: Query<
        &mut Transform,
        (
            With<AuxiliaryPlacement>,
            With<TransformSamples>,
            Without<ActorIdentity>,
            Without<ActorShadow>,
            Without<StageMotion>,
        ),
    >,
    mut pointers: Query<
        (&SelectionPointer, &mut Transform),
        (
            With<TransformSamples>,
            Without<ActorIdentity>,
            Without<ActorShadow>,
            Without<AuxiliaryPlacement>,
            Without<StageMotion>,
        ),
    >,
) {
    let Ok(carriers) = roots.single() else {
        return;
    };
    let carrier = |role: &ActorRole| {
        tracks
            .get(match role {
                ActorRole::Party => carriers.party,
                ActorRole::Enemy => carriers.enemy,
            })
            .ok()
    };
    for (role, mut transform) in &mut actors {
        if let Some(track) = carrier(role) {
            *transform = track.mul_transform(*transform);
        }
    }
    for (shadow, mut transform) in &mut shadows {
        if let Some(track) = roles.get(shadow.actor).ok().and_then(carrier) {
            *transform = track.mul_transform(*transform);
        }
    }
    for (pointer, mut transform) in &mut pointers {
        if let Some(track) = pointer
            .actor
            .and_then(|actor| roles.get(actor).ok())
            .and_then(carrier)
        {
            *transform = track.mul_transform(*transform);
        }
    }
    if let Some(track) = carriers.auxiliary.and_then(|track| tracks.get(track).ok()) {
        for mut transform in &mut auxiliary {
            *transform = track.mul_transform(*transform);
        }
    }
}
