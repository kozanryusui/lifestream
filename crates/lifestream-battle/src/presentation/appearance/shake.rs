//! Advances actor displacement independently of long-fade cleanup.
//!
//! Fade initialization creates a scope-owned shake worker. Fixed execution runs
//! shakes before fade creation, so their first mutation occurs on the next tick.
//! The actor retains the last displacement after the worker retires.

use crate::{
    catalog::BATTLE_SCALE,
    effect::screen,
    presentation::{
        action::{ActionPlayback, PlaybackFault},
        TransformSamples,
    },
    turn::clock::TimerHolds,
};
use lifestream_render::model::ModelMaterial;

use bevy::prelude::*;

/// Retains a long disappearance's independently timed base-position shake.
#[derive(Component)]
pub(crate) struct ActorShake {
    /// Scene-owned actor whose placement receives the shake.
    pub actor: Entity,
    /// Initialization-sampled base Z in Bevy battle world units.
    pub origin_z: f32,
    /// Worker-owned count of remaining 15 Hz mutations, initialized to 64.
    pub remaining: u8,
}

/// Applies shakes before fade initialization and cleanup in [`FixedUpdate`].
///
/// Battle pause and playback faults hold shakes. Zero retires on the
/// following update without restoring position. Two selected updates create
/// screen flashes after the preceding interval's flashes have retired.
pub(crate) fn advance(
    mut commands: Commands,
    scopes: Query<&ChildOf, With<ActionPlayback>>,
    faults: Query<&PlaybackFault>,
    holds: Query<&TimerHolds>,
    mut workers: Query<(Entity, &mut ActorShake, &ChildOf)>,
    mut actors: Query<&mut TransformSamples>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ModelMaterial>>,
) {
    for (entity, mut worker, parent) in &mut workers {
        let Ok(root) = scopes.get(parent.parent()) else {
            commands.entity(entity).despawn();
            continue;
        };
        // Battle pause holds every disappearance worker with the actor animation pool.
        if faults.get(root.parent()).is_ok()
            || holds.get(root.parent()).is_ok_and(|holds| holds.paused)
        {
            continue;
        }
        if worker.remaining == 0 {
            commands.entity(entity).despawn();
            continue;
        }
        let Ok(mut pose) = actors.get_mut(worker.actor) else {
            commands.entity(entity).despawn();
            continue;
        };
        if matches!(worker.remaining, 64 | 58) {
            screen::spawn(
                &mut commands,
                parent.parent(),
                Vec3::splat(250.0 / 255.0),
                false,
                &mut meshes,
                &mut materials,
            );
        }
        // Native Z alternates -64/+64; Bevy reverses Z and scales native units by0.01.
        let step = if worker.remaining % 2 == 0 {
            64.0
        } else {
            -64.0
        };
        pose.current.translation.z = worker.origin_z + step * BATTLE_SCALE;
        worker.remaining -= 1;
    }
}
