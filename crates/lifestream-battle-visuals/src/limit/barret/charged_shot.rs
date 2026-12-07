//! Draws the weapon charge and the inward sparks of Barret's charged shots.
//!
//! Big Shot and Mindblow charge the same way: two spinning copies of a charge
//! mesh grow in front of the weapon while sparks converge on a point beside it.
//! Both use the acting actor's weapon root, which the caller captures again on
//! every charge tick, so the charge follows the weapon motion.
//!
//! # Coordinate space
//!
//! The weapon frame uses Bevy axes. Native weapon-local `(x, y, z)` converts to
//! `(x, -y, -z)` at the battle scale, and a native turn around Z converts to a
//! Bevy turn around Z in the opposite direction.

use crate::native::world;
use lifestream_fixed::{Angle, Q12Vec3, Q12};

use lifestream_battle::authoring::BATTLE_RATE;
use lifestream_battle::authoring::{
    behavior::{Branch, EffectContext},
    recipe::{
        ContinuityKey, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot,
        MeshAnimation, MeshAssetId, MeshRecipe, MeshSample, ParticleDistribution, ParticleRecipe,
        PointSelection, SpriteRecipe, VectorSpread,
    },
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::sync::Arc;

/// Defines the number of charge draws, ages 0 through 21.
pub(super) const CHARGE_TICKS: u32 = 22;

/// Defines the number of ages that birth inward sparks, ages 0 through 13.
pub(super) const INWARD_TICKS: u32 = 14;

/// Identifies the weapon frame captured on each charge tick.
const WEAPON_FRAME: usize = 0;

/// Defines the charge center: native weapon-local `(0, 0, -180)` converts to Bevy `(0, 0, 1.8)`.
const CHARGE_CENTER: Vec3 = Vec3::new(0.0, 0.0, 180.0 * BATTLE_SCALE);

/// Defines the spark target: native weapon-local `(-180, -180, -180)` converts to Bevy `(-1.8, 1.8, 1.8)`.
const INWARD_TARGET: Vec3 = Vec3::new(
    -180.0 * BATTLE_SCALE,
    180.0 * BATTLE_SCALE,
    180.0 * BATTLE_SCALE,
);

/// Captures the weapon frame and draws both charge meshes for a single tick.
///
/// Mesh 0 is the first copy and mesh 1 the second copy. `scale` is the
/// dimensionless scale of the first copy at charge age `age`.
pub(super) fn charge(branch: &mut Branch, age: u32, scale: f32) -> Result<()> {
    branch.start(EffectOperation::CaptureFrame(FrameRecipe {
        slot: FrameSlot(WEAPON_FRAME),
        origin: EffectAnchor::source(PointSelection::Weapon),
        axes: Vec3::ONE,
        heading: FrameHeading::Point,
        offset: Vec3::ZERO,
        reach: None,
        floor: false,
    }))?;
    // The two copies turn around native Z by 0x280 and -0x1c0 per tick before drawing.
    let turns = (age + 1) as f32 * Angle::RADIANS_PER_UNIT;
    for (mesh, angle, factor) in [
        (0, -0x280 as f32 * turns, 1.0),
        // Native Q12 scale 0x1200 multiplies the second copy by 0x1200 / 0x1000.
        (1, 0x1c0 as f32 * turns, Q12(0x1200).to_f32()),
    ] {
        branch.start(EffectOperation::Mesh(MeshRecipe {
            mesh: MeshAssetId(mesh),
            anchor: EffectAnchor::frame(WEAPON_FRAME, CHARGE_CENTER),
            animation: MeshAnimation::Samples(Arc::from([MeshSample {
                transform: Transform {
                    rotation: Quat::from_rotation_z(angle),
                    scale: Vec3::splat(scale * factor),
                    ..Transform::IDENTITY
                },
                ..MeshSample::IDENTITY
            }])),
            // Each copy continues its draw of the previous tick as the weapon moves.
            continuity: Some(ContinuityKey(mesh as u16)),
            ..MeshRecipe::DEFAULT
        }))?;
    }
    Ok(())
}

/// Births a spark that converges on the spark target over eight ticks.
///
/// The spark starts 1000 to 1999 native units from the target along native
/// weapon-local -Z, turned by up to an eighth of a turn in pitch and yaw. The
/// weapon frame must have been captured on this tick. `sprite` supplies the
/// sprite assets, display and radial placement; its anchor is replaced.
pub(super) fn inward(
    context: &mut EffectContext,
    recipient: usize,
    sprite: SpriteRecipe,
) -> Result<()> {
    let depth = context.random.random_range(1000..2000) as f32;
    let pitch = context.random.random_range(-512..512) as f32 * Angle::RADIANS_PER_UNIT;
    let yaw = context.random.random_range(-512..512) as f32 * Angle::RADIANS_PER_UNIT;
    // Native rotation Ry(yaw) * Rx(pitch) applied to (0, 0, -depth) converts to
    // Bevy Ry(-yaw) * Rx(pitch) applied to (0, 0, depth).
    let offset = Quat::from_rotation_y(-yaw)
        * Quat::from_rotation_x(pitch)
        * Vec3::new(0.0, 0.0, depth * BATTLE_SCALE);
    context
        .branch(Some(recipient), 0)
        .start(EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                anchor: EffectAnchor {
                    source: EffectAnchor::frame(WEAPON_FRAME, INWARD_TARGET).source,
                    ..sprite.anchor
                },
                ..sprite
            },
            distribution: ParticleDistribution::Independent {
                position: VectorSpread::Fixed { value: offset },
                // The spark covers its offset in eight ticks; one tick lasts 1/30 s.
                velocity: VectorSpread::Fixed {
                    value: -offset / 8.0 * BATTLE_RATE,
                },
            },
            // The original truncates the world velocity to whole native units per frame.
            velocity_step: Some(BATTLE_SCALE),
            ..ParticleRecipe::DEFAULT
        }))
}

/// Returns a particle path from a world velocity in native units per frame.
///
/// `velocity` uses Bevy axes; it converts to native `(x, -y, -z)` and truncates
/// to whole native units. Each frame the particle moves by the velocity; then
/// the velocity becomes `velocity * damping >> 12` per native component and
/// gains `gravity` native units along native Y (down). Native positions
/// convert back to Bevy offsets `(x, -y, -z) * 0.01`. The path holds `frames`
/// positions, starting at zero.
pub(super) fn native_path(
    velocity: Vec3,
    frames: usize,
    damping: i32,
    gravity: i32,
) -> Arc<[Vec3]> {
    let mut velocity = IVec3::new(velocity.x as i32, -velocity.y as i32, -velocity.z as i32);
    let mut position = IVec3::ZERO;
    (0..frames)
        .map(|_| {
            let point = world(position);
            position += velocity;
            velocity = Q12Vec3(velocity).scale(damping);
            velocity.y += gravity;
            point
        })
        .collect()
}
