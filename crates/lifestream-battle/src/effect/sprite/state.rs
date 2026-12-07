//! Advances finite sprite animations on the battle fixed clock.
//!
//! Effect owners initialize frame zero with a mesh handle. Each subsequent
//! unpaused update selects the next frame; exhaustion retires the entity.
//! Scene holds and playback faults retain the current frame.

use crate::{presentation::action::PlaybackFault, turn::clock::TimerHolds};

use bevy::prelude::*;

/// Owns a finite frame sequence until exhaustion or parent teardown.
#[derive(Component)]
pub(crate) struct SpriteAnimation {
    /// Scene-owned root supplying pause and fault state throughout playback.
    pub root: Entity,
    /// Catalog-owned frame handles in 15 Hz display order; the sequence must be nonempty.
    pub frames: Vec<Handle<Mesh>>,
    /// Zero-based frame displayed until the next unpaused fixed update.
    pub frame: usize,
}

/// Retains interpolated sprite scale and its fixed-frame increment.
///
/// Effect owners initialize the samples; [`advance`] updates them with the frame
/// clock, and [`super::present`] consumes their interpolation until sprite retirement.
#[derive(Component)]
pub(crate) struct SpriteGrowth {
    /// Owner-supplied finite dimensionless scale at the preceding 15 Hz frame.
    pub previous: Vec2,
    /// Owner-supplied finite dimensionless scale authoritative at the current frame.
    pub current: Vec2,
    /// Owner-supplied finite dimensionless scale increment per active frame.
    pub step: Vec2,
}

/// Selects existing sprites' next frame in [`FixedUpdate`] before new sprites spawn.
///
/// The birth update displays frame zero. A paused or faulted scene holds both
/// selection and retirement. Missing scene ownership retires the sprite.
pub(crate) fn advance(
    mut commands: Commands,
    roots: Query<(Option<&TimerHolds>, Option<&PlaybackFault>)>,
    mut sprites: Query<(
        Entity,
        &mut SpriteAnimation,
        &mut Mesh3d,
        Option<&mut SpriteGrowth>,
    )>,
) {
    for (entity, mut animation, mut mesh, mut growth) in &mut sprites {
        if let Some(growth) = growth.as_mut() {
            growth.previous = growth.current;
        }
        let Ok((holds, fault)) = roots.get(animation.root) else {
            commands.entity(entity).despawn();
            continue;
        };
        if fault.is_some() || holds.is_some_and(|holds| holds.paused) {
            continue;
        }
        let Some(next) = animation.frame.checked_add(1) else {
            commands.entity(entity).despawn();
            continue;
        };
        let Some(frame) = animation.frames.get(next) else {
            commands.entity(entity).despawn();
            continue;
        };
        mesh.0 = frame.clone();
        animation.frame = next;
        if let Some(growth) = growth.as_mut() {
            let step = growth.step;
            growth.current += step;
        }
    }
}
