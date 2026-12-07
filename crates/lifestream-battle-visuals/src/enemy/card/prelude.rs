//! Builds the three `CARD1` meshes that open every card effect.
//!
//! [`super::Card`] calls these builders on its fixed owner ages. Each builder
//! computes the whole native path of its card at birth and returns a mesh
//! clip with a sample per draw age. The cards never read the battle state
//! after birth.
//!
//! | Card | Birth age | Draw ages | Placement |
//! | --- | --- | --- | --- |
//! | Pivot | 2 | 0..=18 | Swings about the acting enemy's raised point, then rises. |
//! | Camera | 24 | 0..=48 | Camera-local, in front of the eye; sways, turns, then falls. |
//! | Flyer | 72 | 0..=20 | Flies from the camera eye toward the first recipient and fades. |
//!
//! # Coordinate space
//!
//! The builders work in native battle units with Y pointing down and angles
//! in `0x1000` units per turn. Native positions
//! convert to Bevy world units as `(x, -y, -z) * 0.01`. Native rotation
//! matrices convert through [`from_native_matrix`]. The camera card uses native
//! view axes (X right, Y down, Z forward), which convert to Bevy camera-local
//! axes by the same `(x, -y, -z)` flip.

use super::native;
use crate::native::{word, world, world_vec};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::rotation::{euler_xyz, from_native_matrix};
use lifestream_battle::authoring::{
    recipe::{EffectOperation, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample},
    CameraPose,
};

use bevy::prelude::*;
use std::f32::consts::TAU;

/// Identifies the `CARD1` mesh in every card script.
pub(super) const CARD: MeshAssetId = MeshAssetId(0);

/// Defines the pivot card's draw count: it retires after drawing age 18.
const PIVOT_DRAWS: i32 = 19;

/// Defines the camera card's draw count: it retires after drawing age 48.
const CAMERA_DRAWS: i32 = 49;

/// Defines the flyer's draw count: it retires after drawing age 20.
const FLYER_DRAWS: i32 = 21;

/// Defines the flyer age that plays the hitmark and its sound.
pub(super) const FLYER_HIT_AGE: u32 = 10;

/// Builds the pivot card for the saved native source point and yaw.
///
/// `source` is the acting enemy's point with native Y raised by `0xe0`;
/// `base_y` is the enemy's native placement height at birth.
pub(super) fn pivot(source: IVec3, yaw: i32, base_y: i32) -> EffectOperation {
    // The pivot distance is a signed 16-bit absolute height difference.
    let distance = (base_y - source.y).abs() as i16 as f32;
    let mut base_y = source.y;
    let mut velocity: i32 = -300;
    let samples: Vec<MeshSample> = (0..PIVOT_DRAWS)
        .map(|age| {
            // The tilt ramps by 0x80 per age to a quarter turn 0x400 on age 8.
            let tilt = (age * 128).min(1024);
            let turn = Mat3::from_rotation_y(Angle(yaw).radians())
                * Mat3::from_rotation_x(Angle(-tilt).radians());
            let pivot = turn * Vec3::new(0.0, distance, 0.0);
            let point = Vec3::new(source.x as f32, base_y as f32, source.z as f32) + pivot;
            // The card turns a half turn 0x800 about its own Z inside the tilted frame.
            let rotation = turn * Mat3::from_rotation_z(TAU / 2.0);
            if age > 7 {
                base_y = word(base_y + velocity);
                velocity = word(velocity + velocity / 6);
            }
            MeshSample {
                transform: Transform {
                    translation: world_vec(point),
                    rotation: from_native_matrix(&rotation),
                    // Native Q12 scale 0x2000 is 2.0.
                    scale: Vec3::splat(2.0),
                },
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    super::world_clip(CARD, samples)
}

/// Builds the camera card in front of the eye.
pub(super) fn camera() -> EffectOperation {
    let mut height: i32 = -266;
    let mut velocity: i32 = 33;
    let mut yaw: i32 = 0;
    let samples: Vec<MeshSample> = (0..CAMERA_DRAWS)
        .map(|age| {
            // Native view rotation Ry(yaw) * Rx(0x400) at view (0, height - 40, 896).
            let rotation =
                Mat3::from_rotation_y(Angle(yaw).radians()) * Mat3::from_rotation_x(TAU / 4.0);
            let view = Vec3::new(0.0, (height - 40) as f32, 896.0);
            let sample = MeshSample {
                transform: Transform {
                    translation: world_vec(view),
                    rotation: from_native_matrix(&rotation),
                    // The camera card applies no Q12 scale.
                    scale: Vec3::ONE,
                },
                ..MeshSample::IDENTITY
            };
            match age {
                0..8 => {
                    height = word(height + velocity);
                    velocity -= velocity >> 5;
                    if velocity < 2 {
                        velocity = 1;
                    }
                }
                8..40 => {
                    // The sway replaces the height: sin((age - 8) * 0x80) * 24 >> 12.
                    height = Trig::F32Trunc.sin(Angle((age - 8) * 128)).mul(24);
                    if (22..34).contains(&age) {
                        yaw -= 170;
                    }
                }
                _ => {
                    height = word(height + velocity);
                    velocity = word(velocity + (velocity >> 2));
                }
            }
            sample
        })
        .collect();
    EffectOperation::Mesh(MeshRecipe {
        mesh: CARD,
        motion: Some(MeshMotion::Eye),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Supplies the flyer's clip and the native point that its hitmark age draws.
pub(super) struct Flyer {
    /// World-space samples of draw ages `0..=20`.
    pub samples: Vec<MeshSample>,
    /// Native point of the flyer on age [`FLYER_HIT_AGE`], which sets the hitmark side.
    pub hit_point: IVec3,
}

/// Builds the flyer from the camera eye toward the native `target` point.
///
/// The flyer starts at the eye's native X/Z and the target's native Y. Its
/// speed is a twelfth of the horizontal distance and grows by a sixteenth
/// after each draw, so it can pass the target. Returns `None` when the eye
/// sits above the target, which leaves the heading undefined.
pub(super) fn flyer(target: IVec3, camera: &CameraPose) -> Option<Flyer> {
    let eye = native(camera.eye);
    let mut point = IVec3::new(eye.x, target.y, eye.z);
    let offset = Vec2::new((target.x - eye.x) as f32, (target.z - eye.z) as f32);
    let length = offset.length().floor();
    let direction = offset.try_normalize()?;
    // The speed and the Q12 direction truncate toward zero.
    let speed = length as i32 / 12;
    let unit = IVec2::new(
        Q12::from_f32_trunc(direction.x).0,
        Q12::from_f32_trunc(direction.y).0,
    );
    let mut velocity = IVec2::new(Q12(unit.x).mul(speed), Q12(unit.y).mul(speed));
    // The yaw turns native -Z onto the direction: its size is the angle from -Z,
    // negated when the rotation axis -dx points down the native Y axis.
    let angle = Angle::units_from_radians((-direction.y).clamp(-1.0, 1.0).acos()) as i32;
    let yaw = if direction.x > 0.0 { -angle } else { angle };
    let rotation = euler_xyz(IVec3::new(0, yaw, 2048));
    let mut hit_point = point;
    let samples: Vec<MeshSample> = (0..FLYER_DRAWS)
        .map(|age| {
            // Control 0x80 holds through age 11, then falls by 0x10 per age.
            let control = if age < 12 { 128 } else { 128 - 16 * (age - 12) };
            let sample = MeshSample {
                transform: Transform {
                    translation: world(point),
                    rotation,
                    // Native Q12 scale 0x2666 is 9830 / 4096.
                    scale: Vec3::splat(Q12(9830).to_f32()),
                },
                display_mix: color::keep(color::modulation(control)),
                ..MeshSample::IDENTITY
            };
            if age == FLYER_HIT_AGE as i32 {
                hit_point = point;
            }
            point.x = word(point.x + velocity.x);
            point.z = word(point.z + velocity.y);
            velocity.x = word(velocity.x + (velocity.x >> 4));
            velocity.y = word(velocity.y + (velocity.y >> 4));
            sample
        })
        .collect();
    Some(Flyer { samples, hit_point })
}

/// Reports whether a native point lies right of the screen center, as a sound pan above 64 does.
pub(super) fn right_of_center(point: IVec3, camera: &CameraPose) -> bool {
    camera
        .transform()
        .map(|transform| (world(point) - camera.eye).dot(*transform.right()) > 0.0)
        .unwrap_or(false)
}
