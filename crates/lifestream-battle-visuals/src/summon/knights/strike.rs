//! Builds the knights' strike impacts, hit sprites and impact children.
//!
//! The timeline in the parent module starts these operations at the strike
//! ages of [`super::ROSTER`]. Every element moves in frame 0's native axes
//! (X right, Y down, Z forward) unless a builder states camera axes; native
//! `(x, y, z)` converts to Bevy `(x, -y, -z) * 0.01`. Angles use `0x1000` per
//! turn, scales and fades Q12.
//!
//! # Strikes
//!
//! | Knight | Local age | Elements |
//! | --- | --- | --- |
//! | 1, 2, 8 | 50, 50, 26 | `HIT1` impacts at every recipient, hit sprites, white flash |
//! | 4, 6 | 52, 14 | `RING1` impacts (two turned copies for knight 6), hit sprites, white flash |
//! | 5, 10, 12 | 35, 51, 56 | `HIT2` impacts (two turned copies for knight 12), hit sprites, white flash |
//! | 11 | 56 | `RING1` impact at frame point `(0, -500, 0)`, two `HIT2` impacts per recipient, hit sprites, white flash |
//! | 3 | 26..=51 | Converging `BOMB_A` sprites, four `EXP_1` shells and three `BOMB_A` sprite rings |
//! | 7 | 30..=49 | `CIRCLE_1` contraction toward the camera, then the `ICE_1` expansion |
//! | 9 | 71..=115 | Ten `METEO_A` rocks falling toward the frame origin and three `CIRCLE_1` pulses |
//! | 13 | 53..=133 | `CIRCLE_1` pair over every model, `HIT3` camera flash with the white flash, `RING1` impacts and hit sprites at 112 |
//!
//! # Impacts
//!
//! An impact [`Descriptor`] draws its mesh for `ticks` battle frames at the
//! recipient's first attachment in frame 0's axes. With `t = (age << 12) / ticks`
//! the Q12 scale is `start + (end - start) * ease(t, scale_ease)`, the turn is
//! the fixed Euler angles applied after a yaw of `yaw * ease(t, yaw_ease)`, and
//! the inverse fade `ease(t, fade_ease)` darkens the additive mesh to
//! `(0xff - (fade >> 4)) / 255`.
//!
//! # Hit sprites
//!
//! Each recipient gets three `HIT_1` sprites at Q12 scale `0x6000`. They leave
//! the recipient along the direction from the knight's model point at native
//! `0x1000 >> 4 = 256` units per frame, turned by up to `0x100` per axis, and
//! keep `0xf00 / 0x1000` of their speed after each frame.

use super::{
    phase::eased, BOMB_A, CIRCLE_1, CIRCLE_1_FRONT, EXP_1, HIT1, HIT2, HIT3, HIT_1, ICE_1,
    ICE_1_SOLID, METEO_A, RING1,
};
use crate::native::world_vec;
use lifestream_battle::authoring::{color, BATTLE_RATE, BATTLE_SCALE};
use lifestream_fixed::{Angle, Q12Vec3, Q12};

use lifestream_battle::authoring::recipe::{
    EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot, LineLaunch, LineSpeed,
    MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample, ParticleDistribution,
    ParticleIntegrator, ParticleRecipe, PointSelection, RadialSample, SpriteAngle, SpriteAssetId,
    SpriteChoice, SpriteRecipe, SpriteSample, SpriteScale, SpriteTrack, TrackPlane,
};
use lifestream_battle::authoring::rotation::euler_yxz;

use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::sync::Arc;

/// Holds a compiled impact descriptor.
pub(super) struct Descriptor {
    /// Impact mesh.
    mesh: MeshAssetId,
    /// Lifetime in battle frames.
    ticks: u32,
    /// Q12 start and end scale.
    scale: [i32; 2],
    /// Scale easing parameter.
    scale_ease: i16,
    /// Inverse-fade easing parameter.
    fade_ease: i16,
    /// Yaw travel, `0x1000` per turn.
    yaw: i32,
    /// Yaw easing parameter.
    yaw_ease: i16,
    /// Fixed Euler angles applied after the yaw.
    euler: IVec3,
}

/// Declares an impact descriptor.
#[allow(clippy::too_many_arguments)]
const fn descriptor(
    mesh: MeshAssetId,
    ticks: u32,
    end: i32,
    scale_ease: i16,
    fade_ease: i16,
    yaw: i32,
    yaw_ease: i16,
    roll: i32,
) -> Descriptor {
    Descriptor {
        mesh,
        ticks,
        scale: [0, end],
        scale_ease,
        fade_ease,
        yaw,
        yaw_ease,
        euler: IVec3::new(0, 0, roll),
    }
}

/// Lists knight 1's impact.
pub(super) const KNIGHT_1: [Descriptor; 1] =
    [descriptor(HIT1, 10, 0x1000, 0x2a0, 0x3a0, 0x2000, 0x2ff, 0)];
/// Lists knight 2's impact.
pub(super) const KNIGHT_2: [Descriptor; 1] =
    [descriptor(HIT1, 20, 0x1000, 0x2a0, 0x3a0, 0x2000, 0x2ff, 0)];
/// Lists knight 4's impact.
pub(super) const KNIGHT_4: [Descriptor; 1] =
    [descriptor(RING1, 12, 0x1000, 0x2a0, 0x3a0, 0, 0, 0x400)];
/// Lists knight 5's impact.
pub(super) const KNIGHT_5: [Descriptor; 1] = [descriptor(
    HIT2, 10, 0x1000, 0x2a0, 0x3a0, 0x2000, 0x2ff, 0x200,
)];
/// Lists knight 6's impacts.
pub(super) const KNIGHT_6: [Descriptor; 2] = [
    descriptor(RING1, 10, 0x1000, 0x2ff, 0x3a0, 0, 0, 0x200),
    descriptor(RING1, 10, 0x1000, 0x2ff, 0x3a0, 0, 0, 0x600),
];
/// Lists knight 8's impact.
pub(super) const KNIGHT_8: [Descriptor; 1] =
    [descriptor(HIT1, 10, 0x1000, 0, 0x3a0, 0x2000, 0x2ff, 0)];
/// Lists knight 10's impact.
pub(super) const KNIGHT_10: [Descriptor; 1] =
    [descriptor(HIT2, 10, 0x1000, 0x2ff, 0x1a0, 0, 0x2ff, 0)];
/// Lists knight 11's impacts at every recipient.
pub(super) const KNIGHT_11: [Descriptor; 2] = [
    descriptor(HIT2, 10, 0x1000, 0x2ff, 0, 0x1000, 0x2ff, 0),
    descriptor(HIT2, 10, 0x1000, 0x2ff, 0, 0x1000, 0x2ff, 0x400),
];
/// Defines knight 11's impact at the frame point `(0, -500, 0)`.
pub(super) const KNIGHT_11_FIXED: Descriptor =
    descriptor(RING1, 10, 0x2000, 0x2ff, 0x3a0, 0x1000, 0x2ff, 0);
/// Lists knight 12's impacts.
pub(super) const KNIGHT_12: [Descriptor; 2] = [
    descriptor(HIT2, 10, 0x1000, 0x2ff, 0x3a0, 0x1000, 0x2ff, 0x200),
    descriptor(HIT2, 10, 0x1000, 0x2ff, 0x3a0, 0x1000, 0x2ff, 0x600),
];
/// Lists knight 13's impact.
pub(super) const KNIGHT_13: [Descriptor; 1] =
    [descriptor(RING1, 12, 0x2000, 0x2a0, 0x3a0, 0, 0, 0x400)];

/// Defines the recipient-local frame slot of the impacts.
const IMPACT_FRAME: usize = 1;

/// Returns a sample that darkens the additive mesh by an inverse Q12 fade.
fn darkened(transform: Transform, fade: i32) -> MeshSample {
    MeshSample {
        transform,
        display_mix: color::keep(color::inverse_level(fade)),
        ..MeshSample::IDENTITY
    }
}

/// Captures the recipient's impact frame at its first attachment, turned like frame 0.
///
/// The heading points along world Z toward a point 1000 world units ahead of
/// frame 0 along its local Z, so the recipient frame takes frame 0's rotation.
pub(super) fn impact_frame() -> EffectOperation {
    EffectOperation::CaptureFrame(FrameRecipe {
        slot: FrameSlot(IMPACT_FRAME),
        origin: EffectAnchor::recipient(PointSelection::Attachment(0)),
        axes: Vec3::ONE,
        heading: FrameHeading::Axis {
            toward: EffectAnchor::frame(0, Vec3::Z * 1000.0),
            axis: Vec3::Z,
        },
        offset: Vec3::ZERO,
        reach: None,
        floor: false,
    })
}

/// Builds an impact at a frame anchor.
pub(super) fn impact(descriptor: &Descriptor, anchor: EffectAnchor) -> MeshRecipe {
    let fixed = euler_yxz(descriptor.euler);
    let samples = (0..descriptor.ticks)
        .map(|age| {
            let t = Q12::ratio(age as i32, descriptor.ticks as i32).0;
            let [start, end] = descriptor.scale;
            let scale = start + Q12(end - start).mul(eased(t, descriptor.scale_ease));
            let yaw = Q12(descriptor.yaw).mul(eased(t, descriptor.yaw_ease));
            darkened(
                Transform {
                    translation: Vec3::ZERO,
                    // The fixed angles turn the yawed mesh: R = E(fixed) * Ry(yaw).
                    rotation: fixed * euler_yxz(IVec3::new(0, yaw, 0)),
                    scale: Vec3::splat(Q12(scale).to_f32()),
                },
                eased(t, descriptor.fade_ease),
            )
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: descriptor.mesh,
        anchor,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds an impact at the recipient's impact frame, which [`impact_frame`] captures first.
pub(super) fn recipient_impact(descriptor: &Descriptor) -> MeshRecipe {
    impact(descriptor, EffectAnchor::frame(IMPACT_FRAME, Vec3::ZERO))
}

/// Declares a camera-facing sprite of a sprite bank at a Q12 scale.
fn sprite(asset: SpriteAssetId, palette: u8, anchor: EffectAnchor, scale: i32) -> SpriteRecipe {
    SpriteRecipe {
        assets: SpriteChoice::Fixed(asset),
        palettes: SpriteChoice::Fixed(palette),
        anchor,
        scale: SpriteScale::uniform(Q12(scale).to_f32()),
        ..SpriteRecipe::DEFAULT
    }
}

/// Builds the three hit sprites at the recipient, launched away from knight `index`'s model point.
///
/// Native 256 units per frame convert to `256 * 0.01 * 30` Bevy units per second.
pub(super) fn hit_sprites(index: usize, point: usize) -> ParticleRecipe {
    ParticleRecipe {
        sprite: sprite(
            HIT_1,
            HIT_1_PALETTE,
            EffectAnchor::recipient(PointSelection::Attachment(0)),
            0x6000,
        ),
        count: 3,
        distribution: ParticleDistribution::Line(LineLaunch {
            from: EffectAnchor::model(index, PointSelection::Index(point)),
            speed: LineSpeed::Fixed(256.0 * BATTLE_SCALE * BATTLE_RATE),
            spread: Vec3::splat(0x100 as f32 * Angle::RADIANS_PER_UNIT),
        }),
        velocity_scale: Vec3::splat(Q12(0xf00).to_f32()),
        integrator: ParticleIntegrator::PositionFirst,
        ..ParticleRecipe::DEFAULT
    }
}

/// Defines the palette row of `HIT_1`: packed palette `0x7887 >> 6 = 482`, minus the texture's row origin 482.
pub(super) const HIT_1_PALETTE: u8 = 0;

/// Defines the palette row of `BOMB_A`: packed palette `0x7847 >> 6 = 481`, minus the texture's row origin 481.
pub(super) const BOMB_A_PALETTE: u8 = 0;

/// Defines knight 3's model point that the converging sprites leave.
const KNIGHT_3_POINT: usize = 30;

/// Lists the frame points of knight 3's four shells.
const SHELLS: [Vec3; 4] = [
    Vec3::new(0.0, 0.0, 0.0),
    Vec3::new(1000.0, 2000.0, 0.0),
    Vec3::new(0.0, 2000.0, -500.0),
    Vec3::new(0.0, -1000.0, 1000.0),
];

/// Returns the operations of knight 3's impact child at its age `age`.
///
/// | Child age | Births |
/// | --- | --- |
/// | 0..=4 | Five `BOMB_A` sprites each at model point 30, moving `-p / 16` per frame toward the frame origin, turned by up to `0x20` per axis |
/// | 15, 18, 21, 24 | An `EXP_1` shell at the next point of [`SHELLS`] with random Euler angles |
/// | 15, 20, 25 | A ring of sixteen `BOMB_A` sprites |
pub(super) fn converge(age: u32, random: &mut SmallRng) -> Vec<EffectOperation> {
    let mut births = Vec::new();
    if age < 5 {
        births.push(EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: sprite(
                BOMB_A,
                BOMB_A_PALETTE,
                EffectAnchor::model(2, PointSelection::Index(KNIGHT_3_POINT)),
                0x1000,
            ),
            count: 5,
            // Native -p >> 4 per frame is 1 / 16 of the distance per frame, 30 / 16 per second.
            distribution: ParticleDistribution::Line(LineLaunch {
                from: super::FRAME,
                speed: LineSpeed::Distance(-30.0 / 16.0),
                spread: Vec3::splat(0x20 as f32 * Angle::RADIANS_PER_UNIT),
            }),
            integrator: ParticleIntegrator::PositionFirst,
            ..ParticleRecipe::DEFAULT
        }));
    }
    if (15..=24).contains(&age) && (age - 15).is_multiple_of(3) {
        let point = SHELLS[((age - 15) / 3) as usize];
        let angles = IVec3::new(
            random.random_range(0..0x1000),
            random.random_range(0..0x1000),
            random.random_range(0..0x1000),
        );
        births.push(EffectOperation::Mesh(shell(point, angles)));
    }
    if matches!(age, 15 | 20 | 25) {
        let roll = random.random_range(0..0x200) - 0x100;
        births.extend(ring(roll).into_iter().map(EffectOperation::ParticleBurst));
    }
    births
}

/// Builds an `EXP_1` shell at a native frame point.
///
/// Over 20 frames the Q12 scale is `ease(age / 20, 0x3ff) * 2`, the rotation
/// is `E(angles) * Ry(age * 32)`, and from age 10 the inverse fade rises by
/// `0x1000 / 10` per frame.
fn shell(point: Vec3, angles: IVec3) -> MeshRecipe {
    let turn = euler_yxz(angles);
    let samples = (0..20u32)
        .map(|age| {
            let scale = eased(Q12::ratio(age as i32, 20).0, 0x3ff) * 2;
            let fade = Q12::ratio(age.saturating_sub(10) as i32, 10).0;
            darkened(
                Transform {
                    translation: Vec3::ZERO,
                    rotation: turn * euler_yxz(IVec3::new(0, (age as i32) << 5, 0)),
                    scale: Vec3::splat(Q12(scale).to_f32()),
                },
                fade,
            )
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: EXP_1,
        anchor: EffectAnchor::frame(0, world_vec(point)),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Defines the view depth at which a ring sprite stops drawing: native `0x8000` is 327.68 Bevy units.
const RING_FAR: f32 = 0x8000 as f32 * BATTLE_SCALE;

/// Builds a ring of sixteen `BOMB_A` sprites around the frame origin, one burst per spoke.
///
/// The spokes lie at angles `n * 0x100` on the X/Z plane of the Euler angles
/// `(0x200, 0x400, roll)`. Their radius eases toward native 5000 by
/// `ease(age / 15, 0x3ff)` over 16 frames, and each sprite's view-depth offset
/// from the origin draws four times as deep. The Q12 scale is `0x2000`.
fn ring(roll: i32) -> Vec<ParticleRecipe> {
    let plane = euler_yxz(IVec3::new(0x200, 0x400, roll));
    let samples = (0..16)
        .map(|_| SpriteSample {
            offset: Vec2::ZERO,
            scale: Vec2::ONE,
            roll: 0.0,
            radial: RadialSample::Stretch {
                factor: 4.0,
                far: RING_FAR,
            },
        })
        .collect::<Arc<[SpriteSample]>>();
    let track = Arc::new(SpriteTrack {
        samples,
        orientation: SpriteAngle::Fixed { angle: 0.0 },
        plane: TrackPlane::Camera,
    });
    (0..16)
        .map(|spoke: i32| {
            let angle = Angle(spoke * 0x100).radians();
            let path = (0..16u32)
                .map(|age| {
                    let radius = Q12(eased(Q12::ratio(age as i32, 15).0, 0x3ff)).mul(5000) as f32;
                    plane * world_vec(Vec3::new(angle.sin() * radius, 0.0, angle.cos() * radius))
                })
                .collect::<Arc<[Vec3]>>();
            ParticleRecipe {
                sprite: SpriteRecipe {
                    track: Some(track.clone()),
                    ..sprite(BOMB_A, BOMB_A_PALETTE, super::FRAME, 0x2000)
                },
                integrator: ParticleIntegrator::AnchorPath(path),
                ..ParticleRecipe::DEFAULT
            }
        })
        .collect()
}

/// Returns the operations of knight 7's impact child at its age `age`.
///
/// The contraction starts at age 0 and draws `CIRCLE_1` facing the camera at
/// the frame origin, moved native 1000 units toward the camera, for 20 frames:
/// its Q12 scale falls from `0x3000` by `ease(age / 10, 0x1ff) * 0x2f00` over
/// ten frames, then from `0x100` to zero. The expansion starts at age 10 at the
/// frame origin in frame axes with Q12 scale `ease(e / 20, 0x2f0) * 0x1400` on
/// its age `e`: the alpha-blended `ICE_1` draws its ages 0..10, the additive
/// `ICE_1` its ages 10..20 while it darkens by `0x1000 / 10` per frame.
pub(super) fn freeze(age: u32) -> Option<MeshRecipe> {
    let expansion = |ages: std::ops::Range<u32>| {
        ages.map(|age| {
            let scale = Q12(eased(Q12::ratio(age as i32, 20).0, 0x2f0)).mul(0x1400);
            darkened(
                Transform::from_scale(Vec3::splat(Q12(scale).to_f32())),
                Q12::ratio(age.saturating_sub(10) as i32, 10).0,
            )
        })
        .collect::<Vec<_>>()
    };
    let (mesh, motion, samples) = match age {
        0 => {
            let samples = (0..20u32)
                .map(|age| {
                    let scale = if age < 10 {
                        0x3000 - Q12(eased(Q12::ratio(age as i32, 10).0, 0x1ff)).mul(0x2f00)
                    } else {
                        0x100 - Q12(eased(Q12::ratio((age - 10) as i32, 10).0, 0)).mul(0x100)
                    };
                    MeshSample {
                        transform: Transform::from_scale(Vec3::splat(Q12(scale).to_f32())),
                        // Native view-ray offset -1000 converts to -10 Bevy units.
                        radial: -10.0,
                        ..MeshSample::IDENTITY
                    }
                })
                .collect::<Vec<_>>();
            (CIRCLE_1, Some(MeshMotion::Camera), samples)
        }
        10 => (ICE_1_SOLID, None, expansion(0..10)),
        20 => (ICE_1, None, expansion(10..20)),
        _ => return None,
    };
    Some(MeshRecipe {
        mesh,
        anchor: super::FRAME,
        motion,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Defines the frame point that knight 9's rocks start around.
const METEOR_ORIGIN: IVec3 = IVec3::new(0, -3000, 2000);

/// Returns the mesh that knight 9's impact child starts at its age `age`.
///
/// Ages 0..10 start a `METEO_A` rock each at [`METEOR_ORIGIN`] moved by native
/// `-4000..=3999` along X and Z. Over 30 frames a rock moves by
/// `ease(age / 30, 0x1e0)` of `-METEOR_ORIGIN * f`, `f` in `0x1400..=0x17ff`
/// Q12, toward the frame origin; its Q12 scale `0x2000..=0x2fff` shrinks by
/// `1 - ease(age / 30, -0x1e0)`. Its three angle bytes start random, turn by
/// `-2..=1` per frame with byte wraparound and become Euler angles `byte * 16`.
/// Ages 31, 33 and 35 start a `CIRCLE_1` pulse each.
pub(super) fn meteor(age: u32, random: &mut SmallRng) -> Option<MeshRecipe> {
    if matches!(age, 31 | 33 | 35) {
        return Some(pulse(random));
    }
    if age >= 10 {
        return None;
    }
    let start = METEOR_ORIGIN
        + IVec3::new(
            random.random_range(0..8000) - 4000,
            0,
            random.random_range(0..8000) - 4000,
        );
    let factor = random.random_range(0..0x400) + 0x1400;
    let travel = Q12(factor).mul_ivec3(-METEOR_ORIGIN);
    let mut angles: [u8; 3] = [random.random(), random.random(), random.random()];
    let rates: [i8; 3] = [
        random.random_range(-2..2),
        random.random_range(-2..2),
        random.random_range(-2..2),
    ];
    let scale = random.random_range(0..0x1000) + 0x2000;
    let samples = (0..30u32)
        .map(|age| {
            let t = Q12::ratio(age as i32, 30).0;
            let moved: IVec3 = start + Q12(eased(t, 0x1e0)).mul_ivec3(travel);
            let size = Q12(0x1000 - eased(t, -0x1e0)).mul(scale);
            let euler = IVec3::from_array(angles.map(|angle| i32::from(angle) << 4));
            // The byte angles turn after each draw and wrap modulo 256.
            for (angle, rate) in angles.iter_mut().zip(rates) {
                *angle = angle.wrapping_add_signed(rate);
            }
            MeshSample {
                transform: Transform {
                    translation: world_vec(moved.as_vec3()),
                    rotation: euler_yxz(euler),
                    scale: Vec3::splat(Q12(size).to_f32()),
                },
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    Some(MeshRecipe {
        mesh: METEO_A,
        anchor: super::FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds a `CIRCLE_1` pulse facing the camera near the frame origin.
///
/// It sits at native `(-3000..=2999, 0, -3000..=2999)`, moved native 500 units
/// toward the camera, with Q12 peak scale `0x800..=0xfff`: the scale rises by
/// `ease(age / 5, 0x1ff)` over five frames and falls by `ease(age / 5, -0x1ff)`
/// over five more.
fn pulse(random: &mut SmallRng) -> MeshRecipe {
    let x = random.random_range(0..6000) - 3000;
    let z = random.random_range(0..6000) - 3000;
    let peak = random.random_range(0..0x800) + 0x800;
    let samples = (0..10u32)
        .map(|age| {
            let scale = if age < 5 {
                Q12(eased(Q12::ratio(age as i32, 5).0, 0x1ff)).mul(peak)
            } else {
                Q12(eased(Q12::ratio((age - 5) as i32, 5).0, -0x1ff))
                    .complement()
                    .mul(peak)
            };
            MeshSample {
                transform: Transform::from_scale(Vec3::splat(Q12(scale).to_f32())),
                // Native view-ray offset -500 converts to -5 Bevy units.
                radial: -5.0,
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: CIRCLE_1,
        anchor: EffectAnchor::frame(0, world_vec(Vec3::new(x as f32, 0.0, z as f32))),
        motion: Some(MeshMotion::Camera),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Lists the frame points of knight 13's `CIRCLE_1` pair.
const PAIR: [Vec3; 2] = [
    Vec3::new(-150.0, -4300.0, -5000.0),
    Vec3::new(150.0, -4300.0, -5000.0),
];

/// Returns knight 13's `CIRCLE_1` pair, which draws over every model for 25 frames.
///
/// Each disc keeps the camera's axes at its frame point. Over ages 0..5 the
/// Q12 scale on every axis is `ease(age / 5, 0x1f0) * 0x400`; from age 5, with
/// `t = (age - 5) / 20`, X grows by `ease(t, -0x1f0) * 0x7c00` from `0x400`, Y
/// falls by `ease(t, 0x4ff) * 0x400` from `0x400` and Z keeps the age-4 value.
pub(super) fn pair() -> Vec<MeshRecipe> {
    let opening = |age: u32| Q12(0x400).mul(eased(Q12::ratio(age as i32, 5).0, 0x1f0));
    let samples = (0..25u32)
        .map(|age| {
            let scale = if age < 5 {
                IVec3::splat(opening(age))
            } else {
                let t = Q12::ratio((age - 5) as i32, 20).0;
                IVec3::new(
                    Q12(eased(t, -0x1f0)).mul(0x7c00) + 0x400,
                    0x400 - Q12(eased(t, 0x4ff)).mul(0x400),
                    opening(4),
                )
            };
            MeshSample {
                transform: Transform::from_scale(Q12Vec3(scale).to_vec3()),
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    let samples: Arc<[MeshSample]> = samples.into();
    PAIR.iter()
        .map(|point| MeshRecipe {
            mesh: CIRCLE_1_FRONT,
            anchor: EffectAnchor::frame(0, world_vec(*point)),
            motion: Some(MeshMotion::Camera),
            animation: MeshAnimation::Samples(samples.clone()),
            ..MeshRecipe::DEFAULT
        })
        .collect()
}

/// Returns knight 13's `HIT3` camera flash, drawn for 23 frames.
///
/// It sits at native view `(0, -120, 512)`, Bevy camera-local
/// `(0, 1.2, -5.12)`, in the camera's axes. The Q12 scale is `age * 0x80` over
/// ages 0..4 and `0x200` over 4..8; from age 8 X grows by
/// `ease((age - 8) / 15, 0x3ff) * 0x1600` from `0x200`.
pub(super) fn flash() -> MeshRecipe {
    let samples = (0..23i32)
        .map(|age| {
            let scale = match age {
                0..4 => IVec3::splat(age * 0x80),
                4..8 => IVec3::splat(0x200),
                _ => IVec3::new(
                    Q12(eased(Q12::ratio(age - 8, 15).0, 0x3ff)).mul(0x1600) + 0x200,
                    0x200,
                    0x200,
                ),
            };
            MeshSample {
                transform: Transform {
                    translation: world_vec(Vec3::new(0.0, -120.0, 512.0)),
                    rotation: Quat::IDENTITY,
                    scale: Q12Vec3(scale).to_vec3(),
                },
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: HIT3,
        motion: Some(MeshMotion::Eye),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}
