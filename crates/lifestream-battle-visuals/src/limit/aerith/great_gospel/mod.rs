//! Defines Great Gospel's rain, sky, angels, light lines, sunrays and sparkles.
//!
//! [`GreatGospel`] runs a timeline for the whole invocation in an effect frame
//! on the ground below Aerith. Rain falls and ripples on the ground while the
//! arena darkens, a puddle shimmers, the sky opens with a turning dome, three
//! angels circle high above, light lines fall from the sky, sunrays fan across
//! the screen and sparkles rise at every recipient. A camera program frames
//! Aerith, the arena and the sky. The actor stream owns Aerith's motion.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Starts the camera program, darkens the arena by `0x800 / 0x1000` over 10 frames, starts the rain and plays sound `0x242`. |
//! | 0..=59 | Births rain drops at a rate that rises over 22 frames, holds through age 39 and falls over 20 frames. |
//! | 40 | Returns the arena to its colors over 25 frames. |
//! | 65 | Starts the 40-frame `PUDDLE_1` mesh. |
//! | 105 | Starts the 30-frame `SKY_A` dome, the three angels, the first light lines and the five sunrays. |
//! | 105..=124 | Births a light line per frame on a native radius-500 circle at native height `-10000`. |
//! | 135..=149 | Births a light line per frame at native height `-7500` and a sparkle per frame at each recipient. |
//! | 149 | Reveals every result. |
//! | 165 | Ends the effect. |
//!
//! # Effect frame
//!
//! The frame stands on the ground below Aerith's motion root and faces along
//! her facing. The original frame turns Aerith's native yaw by `0x800`, so its
//! native local `+Z` points along her facing. Native local `(x, y, z)` therefore
//! converts to frame-local Bevy `(-x, -y, z) * 0.01`. A native rotation keeps
//! its X angle and negates its Y and Z angles, and a half turn around Bevy Y
//! follows it. Native Euler angles compose as yaw, then pitch, then roll.
//!
//! # Rain
//!
//! A drop starts at native X/Z in `-2000..2000` around the frame, halved from
//! age 40, and native height `-5000..-4501`. It moves by native `(0, 500, -50)`
//! per frame and draws an additive one-pixel line from its point to the next
//! point, raw grey `0x20` at the top and `0x60` at the bottom, from the frame
//! after its birth. When the next point is below the
//! ground, a `RIPPLE_1` sprite starts flat on the ground there and the drop ends. The emission
//! rate `r` is a Q12 value; each frame adds `(r * age & 255) + r` to an
//! accumulator and births a drop for every full 256.
//!
//! # Angels
//!
//! Each angel is the `01.RSD` mesh at Q12 scale `0x100` on a native circle of
//! radius `400..499` at native height `-10000..-8501`, pitched by `0x200`. It
//! turns by native yaw `-32..31` and climbs by native `-20..19` per frame. The
//! three angels draw the same mesh, so they all show the shape of the last
//! angel, which advances through the ten shapes in [`data::SHAPES`] once per frame.
//!
//! # Sunrays
//!
//! Five `SUNSHINE.RSD` meshes sit in camera space at native `(0, -600, 4096)`
//! and move by `(200 * i, 240 * i, 0)` over ten frames, then fade over five
//! frames. Native camera axes are X right, Y down and Z forward; camera-local
//! Bevy axes are X right, Y up and negative Z forward.
//!
//! # Differences from the original
//!
//! - The original's private pool holds 300 drops and ripples and fails when it
//!   is full. At most 16 drops per frame for ten frames and their six-frame
//!   ripples stay below that limit, so Lifestream has no pool limit.
//! - The original selects between two camera programs with a random bit; both
//!   are identical, so Lifestream plays the program without the draw.
//! - Shape changes interpolate between battle frames, and the morph writes
//!   new face normals; the original snaps to each shape and keeps the source normals.
//! - `01.RSD` uses descriptor mode `6`, which keeps the loaded material. Its
//!   only material does not update the blend state, so the original keeps the
//!   state of the preceding draw, which depends on every earlier draw of the
//!   frame. Lifestream draws the angels opaque (render state inherited from
//!   earlier draws).

mod data;

use crate::native::{velocity, world};
use crate::sprite_euler;
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{palette_row, EffectBlend, MeshBlend};

use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshMorph, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorRadial, ArenaFadeRecipe, ArenaTarget, BasisFrame, CameraCommand, CameraMotion,
        CameraProgramSource, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot,
        LinePath, LineRecipe, LineSegment, LineVertex, LockRelease, MeshAnimation, MeshAssetId,
        MeshMotion, MeshRecipe, MeshSample, ParticleDistribution, ParticleRecipe, PointSelection,
        SoundRecipe, SpriteAssetId, SpriteBasis, SpriteChoice, SpriteColor, SpriteOrientation,
        SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, f32::consts::PI, sync::Arc};

const RAIN_SOUND: u16 = 0x242;

/// Declares the meshes, the sprite banks and the dispatch entry.
pub(crate) static GREAT_GOSPEL: EffectScript = EffectScript {
    name: "great-gospel",
    assets: &[
        // Every native mesh descriptor multiplier is 200 and precedes world-unit conversion.
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            morph: Some(MeshMorph::Cycle(&SHAPE_LIST)),
            ..MeshSource::new(ANGEL, "ff7/data/battle/limit/eva/01.rsd", MeshBlend::Source)
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                LINE,
                "ff7/data/battle/limit/eva/line_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                PUDDLE,
                "ff7/data/battle/puddle_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            texture_directory: Some("ff7/data/battle"),
            scale: 200.0,
            ..MeshSource::new(
                SKY,
                "ff7/data/battle/limit/eva/sky_a.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                SUNSHINE,
                "ff7/data/battle/sunshine.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Sprite(SpriteSource::new(
            KIRA,
            "ff7/data/battle/limit/eva/kira_1.s",
            SpriteTextures::Single("ff7/data/battle/gospel01.tex"),
            SpriteFrames::Range {
                start: 0,
                end: KIRA_GROUPS,
            },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource {
            palette: palette_row(0x7848),
            ..SpriteSource::new(
                RIPPLE,
                "ff7/data/battle/limit/eva/ripple_1.s",
                SpriteTextures::Single("ff7/data/battle/gospel01.tex"),
                SpriteFrames::Range { start: 0, end: 6 },
                EffectBlend::Additive,
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&GREAT_GOSPEL_START),
};

/// Supplies the state cloned at each Great Gospel invocation.
static GREAT_GOSPEL_START: GreatGospel = GreatGospel {
    ripples: Vec::new(),
    line_angle: 0,
};

/// Rains, opens the sky, flies the angels and births the light lines, sunrays and sparkles.
#[derive(Clone)]
struct GreatGospel {
    /// Lists the pending ripples: the age of their first frame and their frame-local point.
    ripples: Vec<(u32, Vec3)>,
    /// Holds the second light lines' native circle angle in `0x1000` units per turn, starting at zero.
    line_angle: i32,
}

/// Identifies the `01` angel mesh.
const ANGEL: usize = 0;

/// Identifies the `LINE_1` light line mesh.
const LINE: usize = 1;

/// Identifies the `PUDDLE_1` mesh.
const PUDDLE: usize = 2;

/// Identifies the `SKY_A` dome mesh.
const SKY: usize = 3;

/// Identifies the `SUNSHINE` sunray mesh.
const SUNSHINE: usize = 4;

/// Identifies the `KIRA_1` sparkle bank.
const KIRA: usize = 5;

/// Identifies the `RIPPLE_1` ripple bank.
const RIPPLE: usize = 6;

/// Defines the number of `KIRA_1` sprite groups, which is the sparkle lifetime in battle frames.
const KIRA_GROUPS: usize = 8;

/// Defines the effect frame slot.
const BASE: usize = 0;

/// Defines the number of frames that birth rain drops.
const RAIN_TICKS: i32 = 60;

/// Defines the age that starts the puddle.
const PUDDLE_AGE: u32 = 65;

/// Defines the age that opens the sky.
const SKY_AGE: u32 = 105;

/// Defines the age that starts the second light lines and the sparkles.
const SPARKLE_AGE: u32 = 135;

/// Defines the age that reveals every result: the last sparkle birth.
const RESULT_AGE: u32 = 149;

/// Defines the age that ends the effect.
const RETURN_AGE: u32 = 165;

/// Lists the angel shapes in cycle order.
static SHAPE_LIST: [&[[i16; 3]]; 10] = [
    &data::SHAPES[0],
    &data::SHAPES[1],
    &data::SHAPES[2],
    &data::SHAPES[3],
    &data::SHAPES[4],
    &data::SHAPES[5],
    &data::SHAPES[6],
    &data::SHAPES[7],
    &data::SHAPES[8],
    &data::SHAPES[9],
];

/// Converts a native frame-local position to frame-local Bevy units: `(-x, -y, z) * 0.01`.
const fn base(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(-x * BATTLE_SCALE, -y * BATTLE_SCALE, z * BATTLE_SCALE)
}

/// Converts native frame-local yaw and pitch in `0x1000` units per turn to a frame-local Bevy rotation.
///
/// The native rotation composes yaw, then pitch. Bevy keeps the pitch angle,
/// negates the yaw and applies the frame's half turn around Y.
fn base_rotation(yaw: f32, pitch: f32) -> Quat {
    Quat::from_rotation_y(PI)
        * Quat::from_rotation_y(-yaw * Angle::RADIANS_PER_UNIT)
        * Quat::from_rotation_x(pitch * Angle::RADIANS_PER_UNIT)
}

/// Converts a native camera-program coordinate to frame-local Bevy units.
macro_rules! offset {
    ($x:expr, $y:expr, $z:expr) => {
        base($x as f32, $y as f32, $z as f32)
    };
}

/// Defines the camera program in the effect frame.
///
/// The original eye and focus lanes each advance for 164 frames: holds of 13,
/// then eye distance moves of 8 and 8, linear and distance moves of 10, a hold
/// of 25, a hold of 10, linear moves of 30 and holds of 30 and 30.
const CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: EffectAnchor::frame(BASE, Vec3::ZERO),
    follow: false,
    ticks: 165,
    commands: &[
        CameraCommand::focus(CameraMotion::Set(offset!(0, -650, 250))),
        CameraCommand::eye(CameraMotion::Set(offset!(400, -800, 600))),
        CameraCommand::focus(CameraMotion::Hold(13)),
        CameraCommand::eye(CameraMotion::Hold(13)),
        CameraCommand::focus(CameraMotion::Hold(8)),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 8,
            target: offset!(1000, -1000, -1000),
        }),
        CameraCommand::focus(CameraMotion::Hold(8)),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 8,
            target: offset!(-1000, -2000, -1000),
        }),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 10,
            target: offset!(0, -400, 300),
        }),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 10,
            target: offset!(-1000, -600, 6000),
        }),
        CameraCommand::focus(CameraMotion::Hold(25)),
        CameraCommand::eye(CameraMotion::Hold(25)),
        CameraCommand::focus(CameraMotion::Set(offset!(0, -700, 300))),
        CameraCommand::eye(CameraMotion::Set(offset!(0, -1200, 1300))),
        CameraCommand::focus(CameraMotion::Hold(10)),
        CameraCommand::eye(CameraMotion::Hold(10)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 30,
            target: offset!(0, 0, 1000),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 30,
            target: offset!(0, -7500, 7000),
        }),
        CameraCommand::focus(CameraMotion::Set(offset!(0, -8000, 0))),
        CameraCommand::eye(CameraMotion::Set(offset!(0, -5000, -1000))),
        CameraCommand::focus(CameraMotion::Hold(30)),
        CameraCommand::eye(CameraMotion::Hold(30)),
        CameraCommand::focus(CameraMotion::Set(offset!(0, 0, 0))),
        CameraCommand::eye(CameraMotion::Set(offset!(-2000, -5000, 10000))),
        CameraCommand::focus(CameraMotion::Hold(30)),
        CameraCommand::eye(CameraMotion::Hold(30)),
        CameraCommand::End,
    ],
};

/// Returns the arena darkening weights: half black over 10 frames, held through age 39 and cleared over 25 frames.
fn darkening() -> ArenaFadeRecipe {
    let samples = (0..65)
        .map(|age| {
            // Stage fade 0x800 is half of the Q12 maximum 0x1000.
            if age < 10 {
                color::stage_weight(0x800) * (age + 1) as f32 / 10.0
            } else if age < 40 {
                color::stage_weight(0x800)
            } else {
                color::stage_weight(0x800) * (1.0 - (age - 39) as f32 / 25.0)
            }
        })
        .collect();
    ArenaFadeRecipe {
        samples: Cow::Owned(samples),
        color: Vec3::ZERO,
    }
}

/// Returns the number of rain drops born on emitter frame `age`.
///
/// The Q12 rate rises as `age * 0x1000 / 22`, holds `0x1000` on ages 22..=39 and
/// falls as `0x1000 - (age - 40) * 0x1000 / 20`. The accumulator
/// `(rate * age & 255) + rate` births a drop for every full 256.
fn rain_count(age: i32) -> i32 {
    let rate = if age < 22 {
        Q12::ratio(age, 22).0
    } else if age < 40 {
        0x1000
    } else {
        0x1000 - Q12::ratio(age - 40, 20).0
    };
    (((rate * age) & 0xff) + rate) / 256
}

/// Lists the sparkle colors of a target color: raw grey 128 blended toward `target` by `age / 8`.
///
/// The sprite path doubles raw channels below 128 and draws 128 as full white.
const fn sparkle_colors(target: [i32; 3]) -> [Vec4; KIRA_GROUPS] {
    let mut colors = [Vec4::ONE; KIRA_GROUPS];
    let mut age = 0;
    while age < KIRA_GROUPS {
        // Progress age * 0x1000 / 8 mixes grey 128 toward the target.
        let progress = Q12::ratio(age as i32, KIRA_GROUPS as i32).0;
        let mut channels = [1.0; 3];
        let mut lane = 0;
        while lane < 3 {
            channels[lane] = color::modulation(128 + Q12(progress).mul(target[lane] - 128));
            lane += 1;
        }
        colors[age] = Vec4::new(channels[0], channels[1], channels[2], 1.0);
        age += 1;
    }
    colors
}

/// Lists the red, green and blue sparkle color sequences.
static SPARKLES: [[Vec4; KIRA_GROUPS]; 3] = [
    sparkle_colors([128, 64, 64]),
    sparkle_colors([64, 128, 64]),
    sparkle_colors([64, 64, 128]),
];

/// Returns a light line clip at a native circle angle, height and pitch.
///
/// The line's native X scale grows over five frames to `width`; then its
/// Q12 black interpolation grows over `fade_ticks` frames. `height` and
/// `thickness` give the native Q12 Y/Z scale.
fn light_line(angle: f32, height: f32, pitch: f32, scale: Vec2, fade_ticks: i32) -> MeshRecipe {
    let samples: Vec<_> = (0..5 + fade_ticks)
        .map(|age| {
            let (width, interpolation) = if age < 5 {
                (Q12::ratio(age, 5).0, 0)
            } else {
                (0x1000, Q12::ratio(age - 5, fade_ticks).0)
            };
            MeshSample {
                transform: Transform {
                    translation: base(
                        500.0 * (angle * Angle::RADIANS_PER_UNIT).sin(),
                        height,
                        500.0 * (angle * Angle::RADIANS_PER_UNIT).cos(),
                    ),
                    rotation: base_rotation(angle, pitch),
                    scale: Vec3::new(Q12(width).to_f32() * scale.x, scale.y, scale.y),
                },
                display_mix: color::keep(color::inverse_level(interpolation)),
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    MeshRecipe {
        mesh: MeshAssetId(LINE),
        anchor: EffectAnchor::frame(BASE, Vec3::ZERO),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

impl GreatGospel {
    /// Births the rain drops of emitter frame `age` and schedules their ripples.
    fn rain(&mut self, context: &mut EffectContext, age: i32) -> Result<()> {
        // Drops spread over native X/Z -2000..2000, halved from age 40.
        let shift = if age < 40 { 0 } else { 1 };
        let mut segments = Vec::new();
        for _ in 0..rain_count(age) {
            let x = (context.random.random_range(0..4000) - 2000) >> shift;
            let y = context.random.random_range(0..500) - 5000;
            let z = (context.random.random_range(0..4000) - 2000) >> shift;
            // The drop draws while its next point stays at or above the ground: y + 500 * k <= 0.
            let draws = -y / 500;
            let point = |step: i32| base(x as f32, (y + 500 * step) as f32, (z - 50 * step) as f32);
            // Line k joins point k, raw grey 0x20, to point k + 1, raw grey 0x60.
            let frames: Arc<[[LineVertex; 2]]> = (0..draws)
                .map(|step| {
                    [
                        LineVertex {
                            position: point(step),
                            color: Vec3::splat(color::flat(0x20)),
                        },
                        LineVertex {
                            position: point(step + 1),
                            color: Vec3::splat(color::flat(0x60)),
                        },
                    ]
                })
                .collect();
            // A drop born on this frame first draws on the next frame.
            segments.push(LineSegment {
                delay: 1,
                path: LinePath::Samples(frames),
            });
            // The drop lands on the frame after its last line, and the ripple draws on the next frame.
            let landing = point(draws + 1) * Vec3::new(1.0, 0.0, 1.0);
            self.ripples.push((context.age + draws as u32 + 2, landing));
        }
        if segments.is_empty() {
            return Ok(());
        }
        context
            .branch(None, 0)
            .start(EffectOperation::Lines(LineRecipe::new(
                EffectAnchor::frame(BASE, Vec3::ZERO),
                segments.into(),
            )))
    }

    /// Starts the sky dome, the angels and the sunrays.
    fn open_sky(&self, context: &mut EffectContext) -> Result<()> {
        // The dome turns by native yaw -4 after each frame.
        let sky: Vec<_> = (0..30)
            .map(|age| MeshSample {
                transform: Transform::from_rotation(base_rotation(-4.0 * age as f32, 0.0)),
                ..MeshSample::IDENTITY
            })
            .collect();
        context
            .branch(None, 0)
            .start(EffectOperation::Mesh(MeshRecipe {
                mesh: MeshAssetId(SKY),
                anchor: EffectAnchor::frame(BASE, Vec3::ZERO),
                animation: MeshAnimation::Samples(sky.into()),
                ..MeshRecipe::DEFAULT
            }))?;
        // The angels share a mesh, so every angel draws the last angel's shape.
        let mut shape = 0;
        let mut angels = Vec::new();
        for angel in 0..3 {
            shape = context.random.random_range(0..10);
            let yaw = Q12::ratio(angel, 3).0 + context.random.random_range(0..341);
            let radius = context.random.random_range(0..100) + 400;
            let height = context.random.random_range(0..1500) - 10000;
            let climb = context.random.random_range(0..40) - 20;
            let turn = context.random.random_range(0..64) - 32;
            angels.push((yaw, radius, height, climb, turn));
        }
        for (birth, (yaw, radius, height, climb, turn)) in angels.into_iter().enumerate() {
            let samples: Vec<_> = (0..30)
                .map(|age| {
                    let yaw = (yaw + turn * age) as f32;
                    let radius = radius as f32;
                    MeshSample {
                        transform: Transform {
                            translation: base(
                                radius * (yaw * Angle::RADIANS_PER_UNIT).sin(),
                                (height + climb * age) as f32,
                                radius * (yaw * Angle::RADIANS_PER_UNIT).cos(),
                            ),
                            rotation: base_rotation(yaw, 0x200 as f32),
                            // Native Q12 scale 0x100 is 1/16.
                            scale: Vec3::splat(Q12(0x100).to_f32()),
                        },
                        shape: (shape + age) as f32,
                        ..MeshSample::IDENTITY
                    }
                })
                .collect();
            context
                .branch(None, birth as u32)
                .start(EffectOperation::Mesh(MeshRecipe {
                    mesh: MeshAssetId(ANGEL),
                    anchor: EffectAnchor::frame(BASE, Vec3::ZERO),
                    animation: MeshAnimation::Samples(samples.into()),
                    ..MeshRecipe::DEFAULT
                }))?;
        }
        for ray in 0..5 {
            let scale = Q12(context.random.random_range(0..0x300) + 0x100).to_f32();
            let samples: Vec<_> = (0..15)
                .map(|age: i32| {
                    let (progress, interpolation) = if age < 10 {
                        (Q12::ratio(age, 10).0, 0)
                    } else {
                        (0x1000, Q12::ratio(age - 10, 5).0)
                    };
                    // Native camera offset (200 * i, -600 + 240 * i, 4096) scaled by the
                    // progress converts to camera-local Bevy (x, -y, -z) * 0.01.
                    let x = Q12(progress).mul(ray * 1000 / 5);
                    let y = -600 + Q12(progress).mul(ray * 1200 / 5);
                    MeshSample {
                        transform: Transform {
                            translation: world(IVec3::new(x, y, 4096)),
                            rotation: Quat::IDENTITY,
                            scale: Vec3::splat(scale),
                        },
                        display_mix: color::keep(color::inverse_level(interpolation)),
                        ..MeshSample::IDENTITY
                    }
                })
                .collect();
            context
                .branch(None, ray as u32)
                .start(EffectOperation::Mesh(MeshRecipe {
                    mesh: MeshAssetId(SUNSHINE),
                    motion: Some(MeshMotion::Eye),
                    animation: MeshAnimation::Samples(samples.into()),
                    ..MeshRecipe::DEFAULT
                }))?;
        }
        Ok(())
    }

    /// Births a sparkle at each recipient's attachment point.
    fn sparkles(&self, context: &mut EffectContext, birth: u32) -> Result<()> {
        for recipient in 0..context.recipients {
            let color = context.random.random_range(0..SPARKLES.len());
            let Some(colors) = SPARKLES.get(color) else {
                continue;
            };
            context
                .branch(Some(recipient), birth)
                .start(EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        assets: SpriteChoice::Fixed(SpriteAssetId(KIRA)),
                        color: SpriteColor::Steps(colors),
                        // The sprite sits native 500 toward the camera from its point.
                        anchor: EffectAnchor {
                            radial: AnchorRadial::Fixed { distance: -5.0 },
                            ..EffectAnchor::recipient(PointSelection::Attachment(0))
                        },
                        // Native Q12 scale 0x1800..0x1fff converts to 1.5..1.99976.
                        scale: SpriteScale::UniformRange {
                            min: Q12(0x1800).to_f32(),
                            max: Q12(0x1fff).to_f32(),
                        },
                        ..SpriteRecipe::DEFAULT
                    },
                    distribution: ParticleDistribution::Independent {
                        // Native jitter -800..799 on every axis converts to -8..7.99.
                        position: VectorSpread::BoxRange {
                            min: Vec3::splat(-8.0),
                            max: Vec3::splat(7.99),
                        },
                        // The sparkle rises by native 20 per frame.
                        velocity: VectorSpread::Fixed {
                            value: velocity(IVec3::new(0, -20, 0)),
                        },
                    },
                    ..ParticleRecipe::DEFAULT
                }))?;
        }
        Ok(())
    }
}

impl EffectBehavior for GreatGospel {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            let mut effect = context.branch(None, 0);
            // The control guard clears the battle lock when no other worker remains.
            effect.start(EffectOperation::LockBattle(LockRelease::Drained {
                tail: 0,
            }))?;
            effect.start(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(BASE),
                origin: EffectAnchor::source(PointSelection::Index(0)).ground(),
                axes: Vec3::ONE,
                heading: FrameHeading::Facing,
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }))?;
            effect.start(EffectOperation::WordCamera(CAMERA.load()?))?;
            effect.start(EffectOperation::ArenaFade {
                recipe: darkening(),
                target: ArenaTarget::Mix,
            })?;
            effect.start(EffectOperation::sound(SoundRecipe::center(RAIN_SOUND)))?;
        }
        if (age as i32) < RAIN_TICKS {
            self.rain(context, age as i32)?;
        }
        let ripples: Vec<_> = self
            .ripples
            .iter()
            .filter(|(start, _)| *start == age)
            .map(|(_, point)| *point)
            .collect();
        for (birth, point) in ripples.into_iter().enumerate() {
            context
                .branch(None, birth as u32)
                .start(EffectOperation::Sprite(SpriteRecipe {
                    assets: SpriteChoice::Fixed(SpriteAssetId(RIPPLE)),
                    palettes: SpriteChoice::Fixed(1),
                    anchor: EffectAnchor::frame(BASE, point),
                    // The base's half turn and native Euler (0x400, 0, 0) lay the ripple flat on the ground.
                    orientation: SpriteOrientation::Euler {
                        basis: SpriteBasis::Frame(BasisFrame::Anchor),
                        angles: VectorSpread::Fixed {
                            value: sprite_euler(Vec3::new(0x400 as f32, 0x800 as f32, 0.0)),
                        },
                        rates: VectorSpread::Fixed { value: Vec3::ZERO },
                    },
                    ..SpriteRecipe::DEFAULT
                }))?;
        }
        if age == PUDDLE_AGE {
            // The U offset word is floor(floor(age * 0x1000 / 40) * 16 / 0x1000), in 1/256 of the page.
            let samples: Vec<_> = (0..40)
                .map(|age: i32| MeshSample {
                    transform: Transform {
                        rotation: base_rotation(0.0, 0.0),
                        // Native Q12 scale 0x500 is 0.3125.
                        scale: Vec3::splat(Q12(0x500).to_f32()),
                        ..Transform::IDENTITY
                    },
                    texture_offset: Vec2::new(Q12::ratio(age, 40).mul(16) as f32 / 256.0, 0.0),
                    ..MeshSample::IDENTITY
                })
                .collect();
            context
                .branch(None, 0)
                .start(EffectOperation::Mesh(MeshRecipe {
                    mesh: MeshAssetId(PUDDLE),
                    anchor: EffectAnchor::frame(BASE, Vec3::ZERO),
                    animation: MeshAnimation::Samples(samples.into()),
                    ..MeshRecipe::DEFAULT
                }))?;
        }
        if age == SKY_AGE {
            self.open_sky(context)?;
        }
        if let Some(birth) = age.checked_sub(SKY_AGE).filter(|birth| *birth < 20) {
            let angle = context.random.random_range(0..0x1000) as f32;
            context
                .branch(None, birth)
                .start(EffectOperation::Mesh(light_line(
                    angle,
                    -10000.0,
                    0x200 as f32,
                    Vec2::ONE,
                    5,
                )))?;
        }
        if let Some(birth) = age.checked_sub(SPARKLE_AGE).filter(|birth| *birth < 15) {
            // The second emitter's angle advances by 0x400 plus a random 0..0x7ff per line.
            self.line_angle += 0x400 + context.random.random_range(0..0x800);
            // Native Q12 X scale grows to 0x3000 and Y/Z scale is 0x2000.
            context
                .branch(None, 20 + birth)
                .start(EffectOperation::Mesh(light_line(
                    self.line_angle as f32,
                    -7500.0,
                    0xc0 as f32,
                    Vec2::new(3.0, 2.0),
                    10,
                )))?;
            self.sparkles(context, birth)?;
        }
        if age == RESULT_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
