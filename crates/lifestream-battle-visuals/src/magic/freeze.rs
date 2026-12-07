//! Defines Freeze, whose snow gathers into an ice crystal at each recipient.
//!
//! [`Freeze`] tints the arena blue and runs a branch for every recipient from
//! age 0. Snow sprites rise around the recipient and converge on it; the
//! `ICE_1` crystal appears above the ground with a screen-plane `LIGHT_1` flash.
//! `SMOKE_1` sprites, the `ICEBASE` ground mesh, a `BREEZE_1` gust and three
//! flat `RING_2` rings follow. Every mesh descriptor has multiplier 400.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Modulates the arena by raw RGB `(0, 0, 128)` to stage fade `0x400` over four frames. |
//! | 4 | Plays sounds `0x1c4` and `0x1c5` at the recipient. |
//! | 4..=23 | Starts three snow sprites per age. |
//! | 34 | Starts the crystal for 60 frames native 1400 above the ground and the flash for eight frames. |
//! | 39..=78 | Starts six smoke sprites per age. |
//! | 44 | Starts the ground mesh for 50 frames. |
//! | 54 | Starts the gust for 15 frames. |
//! | 79, 82, 85 | Starts a ring for 13 frames; age 79 reveals the result. |
//! | 94 | Returns the arena color over four frames. |
//! | 98 | Returns after the last ring. |
//!
//! # Differences
//!
//! - Every branch setup overwrites a shared recipient and point, so with
//!   several recipients the game draws the snow, crystal, flash, ground mesh and
//!   gust of every branch at the last scheduled recipient and reveals every
//!   result there. Lifestream uses each recipient's own position and result
//!   (shared-state side effect between branches).
//! - The flash sits on the plane at view depth `512 * 32` native units. The
//!   projection distance 512 is assumed.

use crate::native::world_vec;
use lifestream_battle::authoring::{color, BATTLE_RATE};
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, Timeline},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe,
        FrameSlot, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample,
        ParticleDistribution, ParticleIntegrator, ParticleRecipe, PointSelection, RadialBurst,
        SoundRecipe, SoundVoice, SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback,
        SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use anyhow::Result;
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::borrow::Cow;

/// Declares the Freeze meshes, sprite banks and dispatch entry.
///
/// The crystal and ground mesh draw opaque; the other meshes draw additively.
/// Packed palettes `0x7888 >> 6 = 482` and `0x78c8 >> 6 = 483` select snow
/// row 2 and smoke row 3 above texture origin 480.
pub(crate) static FREEZE: EffectScript = EffectScript {
    name: "freeze",
    assets: &[
        opaque(CRYSTAL.0, "ff7/data/battle/magic/freeze/ice_1.rsd"),
        additive(FADING_CRYSTAL.0, "ff7/data/battle/magic/freeze/ice_1.rsd"),
        opaque(BASE.0, "ff7/data/battle/icebase.rsd"),
        additive(FADING_BASE.0, "ff7/data/battle/icebase.rsd"),
        additive(GUST.0, "ff7/data/battle/breeze_1.rsd"),
        additive(RING.0, "ff7/data/battle/magic/freeze/ring_2.rsd"),
        additive(LIGHT.0, "ff7/data/battle/magic/freeze/light_1.rsd"),
        EffectAsset::Sprite(SpriteSource {
            palette: 2,
            ..SpriteSource::new(
                SNOW.0,
                "ff7/data/battle/magic/freeze/snow_1.s",
                SpriteTextures::Single("ff7/data/battle/freeze02.tex"),
                SpriteFrames::Indices(&[0]),
                EffectBlend::Additive,
            )
        }),
        EffectAsset::Sprite(SpriteSource {
            palette: 3,
            ..SpriteSource::new(
                SMOKE.0,
                "ff7/data/battle/magic/freeze/smoke_1.s",
                SpriteTextures::Single("ff7/data/battle/freeze02.tex"),
                SpriteFrames::Indices(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]),
                EffectBlend::Additive,
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&FREEZE_START),
};

/// Declares an additive mesh with descriptor multiplier 400.
const fn additive(asset: usize, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 400.0,
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares an unblended mesh with descriptor multiplier 400.
const fn opaque(asset: usize, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 400.0,
        depth: ModelDepth::Automatic,
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Opaque))
    })
}

/// Supplies the state cloned at each Freeze invocation.
static FREEZE_START: Freeze = Freeze {
    pending: Timeline::new(),
};

/// Plays the snow, crystal and rings at each recipient and reveals each result at age 79.
#[derive(Clone)]
struct Freeze {
    /// Mesh births by invocation age and recipient branch.
    pending: Timeline,
}

/// Defines the opaque crystal mesh.
const CRYSTAL: MeshAssetId = MeshAssetId(0);

/// Defines the additive crystal mesh that fades in and out.
const FADING_CRYSTAL: MeshAssetId = MeshAssetId(1);

/// Defines the opaque ground mesh.
const BASE: MeshAssetId = MeshAssetId(2);

/// Defines the additive ground mesh that fades out.
const FADING_BASE: MeshAssetId = MeshAssetId(3);

/// Defines the gust mesh.
const GUST: MeshAssetId = MeshAssetId(4);

/// Defines the ring mesh.
const RING: MeshAssetId = MeshAssetId(5);

/// Defines the screen-plane flash mesh.
const LIGHT: MeshAssetId = MeshAssetId(6);

/// Defines the snow sprite bank.
const SNOW: SpriteAssetId = SpriteAssetId(0);

/// Defines the smoke sprite bank.
const SMOKE: SpriteAssetId = SpriteAssetId(1);

/// Identifies the flash frame native 1400 above the recipient's ground point.
const FLASH_FRAME: usize = 0;

/// Defines the flash view depth: native `512 * 32` units are 163.84 world units.
const FLASH_DEPTH: f32 = 512.0 * 32.0 * BATTLE_SCALE;

/// Defines the crystal height: native Y -1400 converts to 14 world units upward.
const CRYSTAL_HEIGHT: f32 = 1400.0 * BATTLE_SCALE;

/// Defines the combined snow age that starts the convergence.
const SNOW_CONVERGE: usize = 25;

/// Defines the combined snow age that ends the sprite.
const SNOW_END: usize = 30;

/// Defines the age that reveals every result.
const REVEAL_AGE: u32 = 79;

/// Defines the age that returns the arena color.
const RESTORE_AGE: u32 = 94;

/// Defines the age on which the root flow returns.
const RETURN_AGE: u32 = 98;

/// Returns the snow colors: raw RGB `age * 128 / 5` on ages 0..=4, then `0x80`.
const fn snow_colors() -> [Vec4; SNOW_END] {
    let mut colors = [Vec4::ONE; SNOW_END];
    let mut age = 0;
    while age < 5 {
        let intensity = color::modulation(age as i32 * 128 / 5);
        colors[age] = Vec4::new(intensity, intensity, intensity, 1.0);
        age += 1;
    }
    colors
}

/// Lists the snow colors in sprite age order.
static SNOW_COLORS: [Vec4; SNOW_END] = snow_colors();

/// Builds a snow sprite born at emitter age `phase` around the recipient's first attachment.
///
/// The sprite starts at native `(radius, 0, 0)` rotated by roll
/// `0x100 - random % 0xa00` and yaw `random & 0xfff`, with radius `2000..=4999`
/// and Q12 scale `0x500..=0x11ff`. While `age + phase < 25` it moves native
/// `sin(age * 0x1000 / 40) * 70 >> 12` downward before each draw; on combined
/// ages 25..=29 it moves `(center - position) / 5` before each draw.
fn snow(random: &mut SmallRng, phase: usize) -> EffectOperation {
    let radius = random.random_range(2000..5000) as f32;
    let yaw = random.random_range(0..0x1000);
    let roll = 0x100 - random.random_range(0..0xa00);
    let scale = random.random_range(0x500..0x1200);
    let mut position = euler_yxz(IVec3::new(0, yaw, roll)) * world_vec(Vec3::new(radius, 0.0, 0.0));
    let mut step = Vec3::ZERO;
    let path = (0..SNOW_END - phase)
        .map(|age| {
            let combined = age + phase;
            if combined < SNOW_CONVERGE {
                // Native downward displacement converts to negative Bevy Y.
                position.y -= Trig::F32Trunc
                    .sin(Angle(Q12::ratio(age as i32, 40).0))
                    .mul(70) as f32
                    * BATTLE_SCALE;
            } else {
                if combined == SNOW_CONVERGE {
                    step = -position / 5.0;
                }
                position += step;
            }
            position
        })
        .collect::<Vec<_>>();
    let origin = path.first().cloned().unwrap_or(Vec3::ZERO);
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(SNOW),
            palettes: SpriteChoice::Fixed(2),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(0),
                ticks: path.len() as u16,
            },
            color: SpriteColor::Steps(&SNOW_COLORS),
            anchor: EffectAnchor::recipient(PointSelection::Attachment(0)).unshifted(),
            scale: SpriteScale::uniform(Q12(scale).to_f32()),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: origin },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::Path(path.into()),
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds three smoke sprites around the recipient's ground point.
///
/// They start at a random native radius `1000..=1499` with Q12 scale
/// `0x1000..=0x37ff`. Sinking smoke starts native `500..=2999` high and
/// descends 50 per frame; ground smoke moves outward at 130 per frame.
fn smoke(sinking: bool) -> EffectOperation {
    let (height, horizontal, vertical) = if sinking {
        (Vec2::new(500.0, 2999.0), 0.0, -50.0)
    } else {
        (Vec2::ZERO, 130.0, 0.0)
    };
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(SMOKE),
            palettes: SpriteChoice::Fixed(3),
            anchor: ground().unshifted(),
            scale: SpriteScale::UniformRange {
                min: Q12(0x1000).to_f32(),
                max: Q12(0x37ff).to_f32(),
            },
            ..SpriteRecipe::DEFAULT
        },
        count: 3,
        distribution: ParticleDistribution::Radial(RadialBurst {
            radius: Vec2::new(1000.0, 1499.0) * BATTLE_SCALE,
            height: height * BATTLE_SCALE,
            extent: 0.0,
            speed: Vec2::splat(horizontal * BATTLE_SCALE * BATTLE_RATE),
            vertical: Vec2::splat(vertical * BATTLE_SCALE * BATTLE_RATE),
        }),
        ..ParticleRecipe::DEFAULT
    })
}

/// Selects the ground below the branch recipient's first attachment.
const fn ground() -> EffectAnchor {
    EffectAnchor::recipient(PointSelection::Attachment(0)).ground()
}

/// Builds a mesh clip at the recipient's ground point from per-age scales and black mix weights.
fn clip(
    mesh: MeshAssetId,
    translation: Vec3,
    samples: impl Iterator<Item = (Vec3, f32)>,
) -> EffectOperation {
    let samples = samples
        .map(|(scale, black)| MeshSample {
            transform: Transform {
                translation,
                rotation: Quat::IDENTITY,
                scale,
            },
            display_mix: Vec4::new(0.0, 0.0, 0.0, black),
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    EffectOperation::Mesh(MeshRecipe {
        mesh,
        anchor: ground(),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Returns the clips of the crystal as `(age offset, operation)`.
///
/// The crystal has Q12 scale `0x450`. The additive crystal fades in over ages
/// 0..=4 with black weight `1 - age / 5`, the opaque crystal draws ages
/// 5..=44 and the additive crystal fades out over ages 45..=59 with weight `(age - 45) / 15`.
fn crystal() -> [(u32, EffectOperation); 3] {
    let scale = Vec3::splat(Q12(0x450).to_f32());
    let lift = Vec3::new(0.0, CRYSTAL_HEIGHT, 0.0);
    [
        (
            0,
            clip(
                FADING_CRYSTAL,
                lift,
                (0..5).map(|age| (scale, Q12(0x1000 - Q12::ratio(age, 5).0).to_f32())),
            ),
        ),
        (5, clip(CRYSTAL, lift, (5..45).map(|_| (scale, 0.0)))),
        (
            45,
            clip(
                FADING_CRYSTAL,
                lift,
                (45..60).map(|age| (scale, Q12::ratio(age - 45, 15).to_f32())),
            ),
        ),
    ]
}

/// Returns the clips of the ground mesh as `(age offset, operation)`.
///
/// The Q12 scale is `0x80 + age * 0x2d0 / 5` on ages 0..=4, then `0x350`. The
/// opaque mesh draws through age 34; the additive mesh fades out over ages
/// 35..=49 with black weight `(age - 35) / 15`.
fn base() -> [(u32, EffectOperation); 2] {
    let scale = |age: i32| Vec3::splat(Q12(0x80 + age.min(5) * 0x2d0 / 5).to_f32());
    [
        (
            0,
            clip(BASE, Vec3::ZERO, (0..35).map(|age| (scale(age), 0.0))),
        ),
        (
            35,
            clip(
                FADING_BASE,
                Vec3::ZERO,
                (35..50).map(|age| (scale(age), Q12::ratio(age - 35, 15).to_f32())),
            ),
        ),
    ]
}

/// Builds the gust for 15 frames.
///
/// The Q12 X/Z scale is `0x100 + age * 0xf00 / 15` and the Y scale
/// `0x100 + age * 0x700 / 15`. The black weight is zero through age 9, then `(age - 10) / 5`.
fn gust() -> EffectOperation {
    clip(
        GUST,
        Vec3::ZERO,
        (0..15).map(|age| {
            let width = Q12(0x100 + age * 0xf00 / 15).to_f32();
            let height = Q12(0x100 + age * 0x700 / 15).to_f32();
            let black = Q12::ratio((age - 10).max(0), 5).to_f32();
            (Vec3::new(width, height, width), black)
        }),
    )
}

/// Builds a flat ring for 13 frames.
///
/// The ring sits native `320..=2499` high. Its Q12 X/Z scale starts at
/// `0x400..=0x6ff` and grows by an increment `0x300..=0x3ff` that is multiplied
/// by `0x950 >> 12` after each frame. The Y scale is zero, which flattens the
/// mesh; Lifestream keeps a small positive height. The black weight is zero
/// through age 2, then `(age - 3) / 10`.
fn ring(random: &mut SmallRng) -> EffectOperation {
    let height = random.random_range(320..2500) as f32 * BATTLE_SCALE;
    let mut scale = random.random_range(0x400..0x700);
    let mut increment = random.random_range(0x300..0x400);
    let samples = (0..13)
        .map(|age| {
            let width = Q12(scale).to_f32();
            scale += increment;
            increment = Q12(0x950).mul(increment);
            let black = Q12::ratio((age - 3).max(0), 10).to_f32();
            (Vec3::new(width, 0.001, width), black)
        })
        .collect::<Vec<_>>();
    clip(RING, Vec3::new(0.0, height, 0.0), samples.into_iter())
}

/// Builds the screen-plane flash for eight frames.
///
/// The Q12 scale is `0x400 + age * 0x440` on ages 0..=3, then `0x1500`. The
/// black weight is zero through age 3, then `(age - 4) / 4`.
fn flash() -> EffectOperation {
    let samples = (0..8)
        .map(|age| MeshSample {
            transform: Transform::from_scale(Vec3::splat(
                Q12(if age < 4 { 0x400 + age * 0x440 } else { 0x1500 }).to_f32(),
            )),
            display_mix: Vec4::new(0.0, 0.0, 0.0, Q12((age - 4).max(0) * 0x400).to_f32()),
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    EffectOperation::Mesh(MeshRecipe {
        mesh: LIGHT,
        anchor: EffectAnchor::frame(FLASH_FRAME, Vec3::ZERO),
        animation: MeshAnimation::Samples(samples.into()),
        motion: Some(MeshMotion::ViewDepth(FLASH_DEPTH)),
        ..MeshRecipe::DEFAULT
    })
}

impl EffectBehavior for Freeze {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            // The stage fade rises by 0x100 per frame to 0x400, holds and falls by
            // 0x100 per frame from age 94.
            let samples = (0..RESTORE_AGE + 4)
                .map(|age| {
                    let fade = age.min(4).min(RESTORE_AGE + 4 - age) * 0x100;
                    color::stage_weight(fade as i32)
                })
                .collect::<Vec<_>>();
            context.branch(None, 0).start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(samples),
                    // Stage color (0, 0, 128) in raw 8-bit channels.
                    color: Vec3::new(0.0, 0.0, color::flat(128)),
                },
                target: ArenaTarget::Modulate,
            })?;
        }
        for recipient in 0..context.recipients {
            let mut operations = Vec::new();
            match age {
                4 => {
                    for sound in [0x1c4, 0x1c5] {
                        operations.push(EffectOperation::Sound {
                            voice: SoundVoice::Group,
                            recipe: SoundRecipe::at(
                                sound,
                                EffectAnchor::recipient(PointSelection::Attachment(0)),
                            ),
                        });
                    }
                }
                34 => {
                    operations.push(EffectOperation::CaptureFrame(FrameRecipe {
                        slot: FrameSlot(FLASH_FRAME),
                        origin: ground(),
                        axes: Vec3::ONE,
                        heading: FrameHeading::Direction(Vec3::Z),
                        offset: Vec3::new(0.0, CRYSTAL_HEIGHT, 0.0),
                        reach: None,
                        floor: false,
                    }));
                    operations.push(flash());
                    for (delay, operation) in crystal() {
                        self.pending.at(age + delay, Some(recipient), operation);
                    }
                }
                44 => {
                    for (delay, operation) in base() {
                        self.pending.at(age + delay, Some(recipient), operation);
                    }
                }
                54 => operations.push(gust()),
                79 | 82 | 85 => operations.push(ring(&mut context.random)),
                _ => {}
            }
            if (4..24).contains(&age) {
                for _ in 0..3 {
                    operations.push(snow(&mut context.random, (age - 4) as usize));
                }
            }
            if (39..79).contains(&age) {
                for sinking in [true, false] {
                    operations.push(smoke(sinking));
                }
            }
            let mut branch = context.branch(Some(recipient), 0);
            branch.start_all(operations)?;
            if age == REVEAL_AGE {
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        self.pending.start_due(context, age)?;
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
