//! Builds Bahamut ZERO's radial burst at the beam origin and the sparks at the charging mouth.
//!
//! | Main ages | Element | Placement |
//! | --- | --- | --- |
//! | 395..=429 | Eight `BRESS_1` streaks per tick | Frame 0 at the beam origin, each turned by a random native roll and pushed outward. |
//! | 395..=439 | `BRESS_2` ring | Camera-facing at the beam origin. |
//! | 440..=504 | 16 `BRESS_3` sparks | Model point 6 at the native point-local offset `(0, 150, -750)`, Bevy `(0, -1.5, 7.5)`. |
//!
//! Each element draws on its birth tick with age zero.

use super::{ease_q12, BEAM_ORIGIN, FRAME, SUMMON};
use crate::native::world;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::recipe::{
    EffectAnchor, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample, PointSelection,
    PointTracking,
};
use lifestream_battle::authoring::rotation::euler_yxz;

use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};

/// Identifies the radial streak.
pub(super) const BRESS_1: MeshAssetId = MeshAssetId(15);
/// Identifies the radial ring.
pub(super) const BRESS_2: MeshAssetId = MeshAssetId(16);
/// Identifies the spark at the mouth.
pub(super) const BRESS_3: MeshAssetId = MeshAssetId(17);

/// Defines the first main age of the radial burst.
pub(super) const BURST_AGE: u32 = 395;

/// Defines the number of ticks that start radial streaks.
const BURST_TICKS: u32 = 35;

/// Defines the first main age of the sparks.
pub(super) const SPARK_AGE: u32 = 440;

/// Defines the number of ticks that can start sparks.
const SPARK_TICKS: u32 = 65;

/// Returns the radial streaks born at a main age, eight per tick over 395..=429.
///
/// Each streak takes a native roll `r` in `0..0x1000` and a distance `m` in
/// `1400..2000`, so its outward step is `(m * sin(r), -m * cos(r), 0)`. Over
/// its ten ages, with `t = age * 0x1000 / 10`, it sits at the beam origin plus
/// the step times `(0x12ff - t) / 0x1000`, keeps native X/Z scale `0x400` and
/// shrinks native Y scale from `0x5000` by `(0x1000 - t) * 0x5000 >> 12`.
/// The roll turns the streak's native -Y axis along the step.
pub(super) fn streaks(age: u32, random: &mut SmallRng) -> Vec<MeshRecipe> {
    if !(BURST_AGE..BURST_AGE + BURST_TICKS).contains(&age) {
        return Vec::new();
    }
    (0..8)
        .map(|_| {
            let roll = random.random_range(0..0x1000);
            let distance = random.random_range(0..600) + 1400;
            let angle = Angle(roll).radians();
            let sin = Q12::from_f32_trunc(angle.sin()).0;
            let cos = Q12::from_f32_trunc(angle.cos()).0;
            let step = IVec2::new(Q12(sin).mul(distance), Q12(cos).mul(-distance));
            let samples = (0..10)
                .map(|age: i32| {
                    let t = Q12::ratio(age, 10).0;
                    let weight = 0x12ff - t;
                    // Native (x, y, z) converts to Bevy (x, -y, -z) at 0.01; the
                    // beam origin already holds the converted (0, -10000, -10000).
                    let offset = IVec2::new(Q12(weight).mul(step.x), Q12(weight).mul(step.y));
                    MeshSample {
                        transform: Transform {
                            translation: BEAM_ORIGIN + world(offset.extend(0)),
                            rotation: euler_yxz(IVec3::new(0, 0, roll)),
                            scale: Vec3::new(
                                0.25,
                                Q12(Q12(t).complement().mul(0x5000)).to_f32(),
                                0.25,
                            ),
                        },
                        ..MeshSample::IDENTITY
                    }
                })
                .collect::<Vec<_>>();
            MeshRecipe {
                mesh: BRESS_1,
                anchor: FRAME,
                animation: MeshAnimation::Samples(samples.into()),
                ..MeshRecipe::DEFAULT
            }
        })
        .collect()
}

/// Builds the camera-facing radial ring at the beam origin over 45 ticks.
///
/// Q12 scale grows linearly to `0xa00`, `age * 0xa00 / 45`. The native fade
/// is zero for ten ticks and rises by `(age - 10) / 35`, so the ring fades out.
pub(super) fn ring() -> MeshRecipe {
    let samples = (0..45)
        .map(|age: i32| MeshSample {
            transform: Transform::from_scale(Vec3::splat(
                Q12(Q12(ease_q12(Q12::ratio(age, 45).0, 0)).mul(0xa00)).to_f32(),
            )),
            opacity: 1.0 - Q12::ratio((age - 10).max(0), 35).to_f32(),
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: BRESS_2,
        anchor: EffectAnchor::frame(0, BEAM_ORIGIN),
        animation: MeshAnimation::Samples(samples.into()),
        motion: Some(MeshMotion::Camera),
        ..MeshRecipe::DEFAULT
    }
}

/// Returns the sparks born at a main age and advances the Q8 birth accumulator.
///
/// Over emitter ages `e` in `0..65` the accumulator gains
/// `4 + ((e * 0x1000 / 65) * 124 >> 12)` and starts a spark per whole 256,
/// keeping the remainder: 16 sparks. The accumulator starts at zero for each cast.
pub(super) fn sparks(age: u32, accumulator: &mut i32) -> Vec<MeshRecipe> {
    let Some(emitter) = age
        .checked_sub(SPARK_AGE)
        .filter(|emitter| *emitter < SPARK_TICKS)
    else {
        return Vec::new();
    };
    *accumulator += 4 + Q12::ratio(emitter as i32, 65).mul(124);
    let mut births = Vec::new();
    while *accumulator > 0xff {
        *accumulator -= 0x100;
        births.push(spark());
    }
    births
}

/// Builds a spark at model point 6 over ten ticks.
///
/// The spark sits at the point-local native offset `(0, 150, -750)`, which
/// converts to the joint frame's Bevy `(0, -1.5, 7.5)` at 0.01. Its Q12 scale
/// is `0x1000 - ease(age / 10, -0x2ff)`. The native fade falls from `0x1000`
/// by fifths over ages 0..=4, so the spark fades in, and stays zero for five ticks.
fn spark() -> MeshRecipe {
    let samples = (0..10)
        .map(|age: i32| {
            let scale = 0x1000 - ease_q12(Q12::ratio(age, 10).0, -0x2ff);
            MeshSample {
                transform: Transform {
                    translation: Vec3::new(0.0, -1.5, 7.5),
                    rotation: Quat::IDENTITY,
                    scale: Vec3::splat(Q12(scale).to_f32()),
                },
                opacity: if age < 5 {
                    Q12::ratio(age, 5).to_f32()
                } else {
                    1.0
                },
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: BRESS_3,
        anchor: EffectAnchor::model(SUMMON.0, PointSelection::Index(6)),
        animation: MeshAnimation::Samples(samples.into()),
        motion: Some(MeshMotion::Point(PointTracking::Live)),
        ..MeshRecipe::DEFAULT
    }
}
