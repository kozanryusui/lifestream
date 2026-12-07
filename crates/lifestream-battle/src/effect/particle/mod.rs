//! Advances finite sprite particle motion and publishes interpolated world anchors.
//!
//! Effect execution creates motion on sequence controllers. Fixed updates advance
//! acceleration and velocity multipliers or authored paths with the sequence's
//! 15 Hz clock. Publication copies
//! position samples to its parts; billboard presentation interpolates each render.
//! Optional plane response clamps world Y and reflects downward velocity after
//! integration, or retires a particle that moves below the plane.
//! Apex phases fade sprite RGB after velocity turns and retire their sequence.
//! Sequence exhaustion and scope cancellation remove the particle hierarchy.

mod apex;
pub(crate) mod field;

/// Supplies particle-local apex fade state.
pub(crate) use apex::ParticleApex;

use self::field::{FieldFollower, ParticleField};
use crate::catalog::BATTLE_RATE;
use crate::effect::{
    recipe::{ParticleIntegrator, ParticleResponse},
    sprite::{Billboard, SpriteModulation, SpriteSequence},
};

use bevy::prelude::*;
use log::error;

/// Duration of the battle's 15 Hz logic update in seconds.
const TICK_SECONDS: f32 = 1.0 / BATTLE_RATE;

/// Retains motion inputs on a particle sequence until retirement.
///
/// Effect execution inserts this at birth. [`advance`] mutates velocity and frame
/// after sequence advancement; sprite playback owns the finite lifetime.
#[derive(Component)]
pub(crate) struct ParticleMotion {
    /// Executor-sampled world-space velocity in Bevy units per second.
    pub velocity: Vec3,
    /// Definition-owned constant acceleration in Bevy units per second squared.
    pub acceleration: Vec3,
    /// Definition-owned XYZ velocity multipliers per battle frame, applied after integration.
    pub velocity_scale: Vec3,
    /// Definition-owned world-Y plane response, authoritative throughout the sequence.
    pub response: ParticleResponse,
    /// Definition-owned ordering of force, displacement and velocity scaling.
    pub integrator: ParticleIntegrator,
    /// Last integrated zero-based sequence frame, beginning at zero.
    pub frame: usize,
}

/// Retains fixed position samples for uncapped billboard presentation.
///
/// Execution inserts this on controllers at birth. [`publish`] copies samples to
/// their parts. Fixed motion owns the values until sequence or scope retirement.
#[derive(Component, Clone)]
pub(crate) struct ParticlePosition {
    /// Scene-owned root whose pause state selects the held presentation sample.
    pub root: Entity,
    /// Motion-owned preceding anchor in Bevy battle world units.
    pub previous: Vec3,
    /// Motion-owned current anchor in Bevy battle world units.
    pub current: Vec3,
}

/// Advances particle motion after sequence clocks and before effect births in [`FixedUpdate`].
///
/// A retained frame holds motion, including pause and pending scene cancellation.
/// Unexpected frame jumps or nonfinite motion log and cancel the affected particle.
pub(crate) fn advance(
    mut commands: Commands,
    mut particles: Query<(
        Entity,
        &SpriteSequence,
        &mut ParticleMotion,
        &mut ParticlePosition,
        Option<&FieldFollower>,
        Option<&mut ParticleApex>,
        Option<&mut SpriteModulation>,
    )>,
    fields: Query<&ParticleField>,
) {
    for (entity, sequence, mut motion, mut position, follower, apex, modulation) in &mut particles {
        if sequence.frame == motion.frame {
            continue;
        }
        if motion.frame.checked_add(1) != Some(sequence.frame) {
            error!("Battle particle aborted: motion and sprite clocks differ");
            commands.entity(entity).despawn();
            continue;
        }
        let force = match follower {
            Some(follower) => match fields.get(follower.entity) {
                Ok(field) => field.sample.acceleration(position.current),
                Err(failure) => Err(failure.into()),
            },
            None => Ok(Vec3::ZERO),
        };
        let force = match force {
            Ok(force) => force + motion.acceleration,
            Err(failure) => {
                error!("Battle particle aborted: {failure:#}");
                commands.entity(entity).despawn();
                continue;
            }
        };
        let (mut current, mut velocity) = match &motion.integrator {
            ParticleIntegrator::Path(path) => {
                let (Some(next), Some(previous)) =
                    (path.get(sequence.frame), path.get(motion.frame))
                else {
                    error!("Battle particle aborted: motion path has ended");
                    commands.entity(entity).despawn();
                    continue;
                };
                (position.current + (next - previous), motion.velocity)
            }
            integrator => integrate(
                integrator,
                position.current,
                motion.velocity,
                force,
                motion.velocity_scale,
            ),
        };
        if !current.is_finite() || !velocity.is_finite() {
            error!("Battle particle aborted: integrated motion is non-finite");
            commands.entity(entity).despawn();
            continue;
        }
        if let Some(mut apex) = apex {
            let Some(mut modulation) = modulation else {
                error!("Battle particle aborted: apex color samples are absent");
                commands.entity(entity).despawn();
                continue;
            };
            if apex.advance(velocity.y, &mut modulation) {
                commands.entity(entity).despawn();
                continue;
            }
        }
        if let ParticleResponse::Retire { height } = &motion.response {
            if current.y < *height {
                commands.entity(entity).despawn();
                continue;
            }
        }
        if let ParticleResponse::Plane {
            height,
            restitution,
        } = &motion.response
        {
            if current.y < *height {
                current.y = *height;
                if velocity.y < 0.0 {
                    velocity.y = -velocity.y * restitution;
                }
            }
        }
        position.previous = position.current;
        position.current = current;
        motion.velocity = velocity;
        motion.frame = sequence.frame;
    }
}

/// Returns the position and velocity after a battle frame of motion.
///
/// Positions use Bevy world units, velocities units per second and `force`
/// units per second squared; a battle frame spans 1/30 second of motion.
/// [`ParticleIntegrator::Path`] follows sequence frames instead, so this
/// returns its inputs unchanged; birth converts [`ParticleIntegrator::AnchorPath`]
/// into a world path.
pub(crate) fn integrate(
    integrator: &ParticleIntegrator,
    position: Vec3,
    velocity: Vec3,
    force: Vec3,
    velocity_scale: Vec3,
) -> (Vec3, Vec3) {
    match integrator {
        ParticleIntegrator::Analytic => (
            position + velocity * TICK_SECONDS + force * (0.5 * TICK_SECONDS * TICK_SECONDS),
            velocity * velocity_scale + force * TICK_SECONDS,
        ),
        ParticleIntegrator::ForceFirst => {
            let velocity = velocity + force * TICK_SECONDS;
            (
                position + velocity * TICK_SECONDS,
                velocity * velocity_scale,
            )
        }
        ParticleIntegrator::PositionFirst => (
            position + velocity * TICK_SECONDS,
            (velocity + force * TICK_SECONDS) * velocity_scale,
        ),
        ParticleIntegrator::Path(_) | ParticleIntegrator::AnchorPath(_) => (position, velocity),
    }
}

/// Publishes controller samples after motion and effect births in [`FixedUpdate`].
///
/// New parts receive equal birth samples before their first render. Existing parts
/// receive the controller's preceding/current samples. Missing parts log and cancel
/// the sequence so its owner can drain.
pub(crate) fn publish(
    mut commands: Commands,
    controllers: Query<(Entity, &SpriteSequence, &ParticlePosition), With<ParticleMotion>>,
    mut parts: Query<Option<&mut ParticlePosition>, (With<Billboard>, Without<SpriteSequence>)>,
) {
    for (entity, sequence, position) in &controllers {
        for part in &sequence.parts {
            match parts.get_mut(*part) {
                Ok(Some(mut sample)) => *sample = position.clone(),
                Ok(None) => {
                    commands.entity(*part).insert(position.clone());
                }
                Err(_) => {
                    error!("Battle particle aborted: render part is absent");
                    commands.entity(entity).despawn();
                    break;
                }
            }
        }
    }
}
