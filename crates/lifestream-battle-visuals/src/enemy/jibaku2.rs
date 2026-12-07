//! Defines JIBAKU2, an electric explosion around the acting enemy, used by Bomb Blast.
//!
//! [`Jibaku2`] starts a recipient branch every four ticks. Each branch
//! captures the acting enemy's attachment selector 0 on its age 0 and places
//! every part around that point.
//!
//! # Timeline
//!
//! Ages are branch ages; branch `n` starts on invocation age `4 * n`.
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0..=14 | Starts a random `ELEHIT1..4` sprite at offsets in `[-600, 599]` from the source. |
//! | 15 | Starts twelve `HAHEN1` fragments and twelve `HIBANA` sparks; plays sound `0x98` at the acting enemy. |
//! | 16..=20 | Starts four `KEMU11` smoke clouds and eight rising `BAKU1` bursts. |
//! | 16, 20, 24 | Starts a growing `BAKU11` mesh on a 1200-unit circle around the source. |
//! | 33..=43 | Starts an `ELEC1` sprite and a `JO_C01` sprite at offsets in `[-600, 599]` from the source. |
//! | 40 | Reveals the recipient's result. |
//! | 50 | Ends the branch. |
//!
//! Invocation age 0 plays sound `0x13e` at the acting enemy and darkens the
//! arena toward black: the stage fade rises to `0x1000` over twenty ticks
//! and falls over twenty ticks from invocation age 39.
//!
//! # Parts
//!
//! - Sprites: draw their table groups in age order at RGB 128, at Q12 scale
//!   `0x2000` (`0x3000` for `BAKU1`). `BAKU1` starts at native Y -200 above
//!   the source X/Z and moves after each draw by `(sin(a) * 60 >> 12,
//!   -120 - random % 40, cos(a) * 60 >> 12)` for a random angle `a`.
//! - Smoke: stands at source X/Z plus `[-800, 799]` and native Y
//!   `-(random % 1200)`. Draw `a` of 24 shows group `min(a, 7)` at Q12 scale
//!   `0x2000 + 192 * a` and RGB `96 - 4 * a`.
//! - Meshes: `BAKU11` on the ground at `(sin(k * 0x555) * 1200 >> 12, 0, cos(k * 0x555) * 1200 >> 12)`
//!   for `k = 0, 1, 2`, turned by `64 * age` about native Y with Q12 axes
//!   `(0x3000, 0x2000, 0x3000) + 0x100 * age` and control `128 - 4 * age`,
//!   for 30 ticks. A control `c` below 128 keeps `2 * c` of 255.
//! - Fragments: start on the ground at source X/Z plus `[-200, 199]` with a
//!   native velocity `(0, m, 0)` with `m = -300 + 2 * (random % 100) - 100`,
//!   turned about Z then X by random angles in `[-400, 399]`. Each draw moves
//!   the fragment, reflects it off the ground and adds gravity 20; it rolls by
//!   `0x200` per tick. It holds a random group of 20 at Q12 scale `0x2000`
//!   (`0x2800` for groups 4 and up), at RGB 128 through age 7 and
//!   `16 * (15 - age)` after, for 15 ticks.
//! - Sparks: start on the ground at source X/Z. Spark `i` keeps angle
//!   `c = -(random % 1024)` and moves by `(cos(c) * 200 >> 12, sin(c) * 200 >> 12, 0)`
//!   turned about native Y by `i * 0x100` after each draw. It is a world sheet
//!   turned by native Euler `(0, i * 0x100, c + 0x400)` at Q12 scale `0x6000`,
//!   with RGB `128 - 16 * age`, for eight ticks.
//!
//! Fragments and sparks are actor-pool children, so they draw from the
//! following tick.
//!
//! # Differences
//!
//! - The fragments' first roll is an uninitialized record word in the
//!   original. Lifestream starts it at a random angle (uninitialized values).

use crate::native::{native, world_float};
use crate::sprite_euler;
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::recipe::{RampTop, StageRamp};
use lifestream_fixed::{Angle, Trig};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{angular_rate, euler_yxz};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, BasisFrame, EffectAnchor, EffectOperation, FrameHeading,
        FrameRecipe, FrameSlot, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample,
        ParticleDistribution, ParticleIntegrator, ParticleRecipe, PointSelection, RadialSample,
        SoundRecipe, SpriteAngle, SpriteAssetId, SpriteBasis, SpriteChoice, SpriteColor,
        SpriteOrientation, SpritePlayback, SpriteRecipe, SpriteRotation, SpriteSample, SpriteScale,
        SpriteTrack, TrackPlane, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, mem, sync::Arc};

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F32Trunc;

/// Declares the mesh, the sprite banks and the dispatch entry.
///
/// `BAKU11` has descriptor flags `0x40b1` (additive) and multiplier 25.
/// Sprite palette rows are the packed palette `>> 6` minus 480.
pub(crate) static JIBAKU2: EffectScript = EffectScript {
    name: "jibaku2",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            cull: false,
            ..MeshSource::new(
                BLAST.0,
                "ff7/data/battle/special/jibaku2/baku11.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        // ELEHIT1..4 use packed palette 0x78c8: row 3.
        bank(
            0,
            "ff7/data/battle/special/jibaku2/elehit1.s",
            JIBAKU01,
            12,
            3,
        ),
        bank(
            1,
            "ff7/data/battle/special/jibaku2/elehit2.s",
            JIBAKU01,
            12,
            3,
        ),
        bank(
            2,
            "ff7/data/battle/special/jibaku2/elehit3.s",
            JIBAKU01,
            12,
            3,
        ),
        bank(
            3,
            "ff7/data/battle/special/jibaku2/elehit4.s",
            JIBAKU01,
            12,
            3,
        ),
        // ELEC1 uses packed palette 0x7888: row 2.
        bank(4, "ff7/data/battle/special/jibaku2/elec1.s", JIBAKU02, 8, 2),
        // BAKU1 uses packed palette 0x7808: row 0.
        bank(
            5,
            "ff7/data/battle/special/jibaku2/baku1.s",
            JIBAKU00,
            16,
            0,
        ),
        // JO_C01 binds stage-host stream 3, the SEFFECT3 page; packed palette 0x7e07 selects row 24.
        bank(
            6,
            "ff7/data/battle/special/jibaku2/jo_c01.s",
            "ff7/data/battle/seffect3.tex",
            8,
            24,
        ),
        // HAHEN1 uses packed palette 0x7848: row 1.
        bank(
            7,
            "ff7/data/battle/special/jibaku2/hahen1.s",
            JIBAKU03,
            20,
            1,
        ),
        // HIBANA uses packed palette 0x7908: row 4.
        bank(
            8,
            "ff7/data/battle/special/jibaku2/hibana.s",
            JIBAKU02,
            1,
            4,
        ),
        // KEMU11 uses packed palette 0x7948: row 5. The cloud holds its last group.
        EffectAsset::Sprite(SpriteSource {
            palette: 5,
            ..SpriteSource::new(
                SMOKE.0,
                "ff7/data/battle/special/jibaku2/kemu11.s",
                SpriteTextures::Single(JIBAKU03),
                SpriteFrames::Indices(&[
                    0, 1, 2, 3, 4, 5, 6, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7,
                ]),
                EffectBlend::Additive,
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Defines the `JIBAKU00` texture page.
const JIBAKU00: &str = "ff7/data/battle/jibaku00.tex";
/// Defines the `JIBAKU01` texture page.
const JIBAKU01: &str = "ff7/data/battle/jibaku01.tex";
/// Defines the `JIBAKU02` texture page.
const JIBAKU02: &str = "ff7/data/battle/jibaku02.tex";
/// Defines the `JIBAKU03` texture page.
const JIBAKU03: &str = "ff7/data/battle/jibaku03.tex";

/// Declares sprite bank `asset` from table `table`, playing its first `groups` groups under palette row `palette`.
const fn bank(
    asset: usize,
    table: &'static str,
    texture: &'static str,
    groups: usize,
    palette: u8,
) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette,
        ..SpriteSource::new(
            asset,
            table,
            SpriteTextures::Single(texture),
            SpriteFrames::Range {
                start: 0,
                end: groups,
            },
            EffectBlend::Additive,
        )
    })
}

/// Returns the palette row that [`JIBAKU2`] declares for sprite bank `bank`.
fn palette(bank: usize) -> u8 {
    match bank {
        0..=3 => 3,
        4 => 2,
        5 => 0,
        6 => 24,
        7 => 1,
        8 => 4,
        _ => 5,
    }
}

/// Identifies the `BAKU11` mesh.
const BLAST: MeshAssetId = MeshAssetId(0);
/// Identifies the `ELEC1` bank; banks 0..=3 are `ELEHIT1..4`.
const ELECTRIC: usize = 4;
/// Identifies the `BAKU1` bank.
const BURST: usize = 5;
/// Identifies the `JO_C01` bank.
const GLOW: usize = 6;
/// Identifies the `HAHEN1` bank.
const FRAGMENT: usize = 7;
/// Identifies the `HIBANA` bank.
const SPARK: usize = 8;
/// Identifies the `KEMU11` bank.
const SMOKE: SpriteAssetId = SpriteAssetId(9);
/// Identifies the world-axis frame captured on age 0.
const WORLD: usize = 0;
/// Defines the recipient branch spacing.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);
/// Defines a branch's duration in battle frames.
const BRANCH_TICKS: u32 = 50;
/// Defines the draws of a fragment.
const FRAGMENT_TICKS: usize = 15;
/// Defines the draws of a spark.
const SPARK_TICKS: usize = 8;
/// Defines the draws of a smoke cloud.
const SMOKE_TICKS: usize = 24;
/// Defines the draws of a mesh.
const BLAST_TICKS: i32 = 30;
/// Defines the stage fade ramp duration in battle frames.
const FADE_TICKS: u32 = 20;
/// Defines the invocation age of the fade-back request.
const FADE_BACK_AGE: u32 = 39;

/// Plays the recipient branches, the arena darkening and the result reveals.
///
/// Action bindings must supply the acting actor's attachment selector 0.
#[derive(Clone)]
struct Jibaku2 {
    /// Native source point of each branch, captured on its age 0.
    sources: Vec<Option<IVec3>>,
    /// Actor-pool children waiting for the next tick, with their recipient branch.
    pending: Vec<(usize, EffectOperation)>,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Jibaku2 = Jibaku2 {
    sources: Vec::new(),
    pending: Vec::new(),
};

/// Builds a camera-facing sprite of `bank` at native `point` that moves by native `step` after each draw.
fn sprite(bank: usize, point: IVec3, step: IVec3, scale: f32) -> EffectOperation {
    let draws = match bank {
        BURST => 16,
        0..=3 => 12,
        _ => 8,
    };
    let path: Arc<[Vec3]> = (0..draws).map(|age| world_float(step * age)).collect();
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::frame(WORLD, world_float(point)).unshifted(),
            assets: SpriteChoice::Fixed(SpriteAssetId(bank)),
            palettes: SpriteChoice::Fixed(palette(bank)),
            scale: SpriteScale::uniform(scale),
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::Path(path),
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds a stationary smoke cloud at native `point`.
fn smoke(point: IVec3) -> EffectOperation {
    // Native Q12 scale 0x2000 + 192 * age: 1 + age * 192 / 8192 times the birth scale.
    let samples: Arc<[SpriteSample]> = (0..SMOKE_TICKS)
        .map(|age| SpriteSample {
            offset: Vec2::ZERO,
            scale: Vec2::splat(1.0 + age as f32 * 192.0 / 8192.0),
            roll: 0.0,
            radial: RadialSample::Offset { distance: 0.0 },
        })
        .collect();
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::frame(WORLD, world_float(point)).unshifted(),
            assets: SpriteChoice::Fixed(SMOKE),
            palettes: SpriteChoice::Fixed(palette(SMOKE.0)),
            // Native Q12 scale 0x2000 is 2.0.
            scale: SpriteScale::uniform(2.0),
            // Native RGB 96 - 4 * age ends at 4 on age 23.
            color: SpriteColor::Fade {
                from: Vec3::splat(color::modulation(96)).extend(1.0),
                to: Vec3::splat(color::modulation(4)).extend(1.0),
                start: 0,
                end: 23,
            },
            track: Some(Arc::new(SpriteTrack {
                plane: TrackPlane::Camera,
                samples,
                orientation: SpriteAngle::Fixed { angle: 0.0 },
            })),
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds growing mesh `index` of three around native ground point `source`.
fn blast(source: IVec3, index: i32) -> EffectOperation {
    let (sin, cos) = TRIG.sin_cos(Angle(index * 0x555));
    let center = IVec3::new(source.x + (sin.mul(1200)), 0, source.z + (cos.mul(1200)));
    let samples: Arc<[MeshSample]> = (0..BLAST_TICKS)
        .map(|age| MeshSample {
            transform: Transform {
                rotation: euler_yxz(IVec3::new(0, 64 * age, 0)),
                // Native Q12 axes (0x3000, 0x2000, 0x3000) + 0x100 * age.
                scale: (Vec3::new(12288.0, 8192.0, 12288.0) + Vec3::splat((256 * age) as f32))
                    / 4096.0,
                ..Transform::IDENTITY
            },
            display_mix: color::keep(color::modulation(128 - 4 * age)),
            ..MeshSample::IDENTITY
        })
        .collect();
    EffectOperation::Mesh(MeshRecipe {
        anchor: EffectAnchor::frame(WORLD, world_float(center)).unshifted(),
        mesh: BLAST,
        animation: MeshAnimation::Samples(samples),
        ..MeshRecipe::DEFAULT
    })
}

/// Samples a fragment that starts at native ground point `point` (native Y 0).
fn fragment(context: &mut EffectContext, point: IVec3) -> EffectOperation {
    let magnitude = -300 + 2 * context.random.random_range(0..100) - 100;
    let (sin_x, cos_x) = TRIG.sin_cos(Angle(context.random.random_range(0..800) - 400));
    let (sin_z, cos_z) = TRIG.sin_cos(Angle(context.random.random_range(0..800) - 400));
    // Rz maps (0, m, 0) to (-sin_z * m, cos_z * m, 0); Rx then turns Y into Z.
    let y = cos_z.mul(magnitude);
    let mut velocity = IVec3::new((-sin_z).mul(magnitude), cos_x.mul(y), sin_x.mul(y));
    let group = context.random.random_range(0..20_usize);
    let mut position = IVec3::ZERO;
    let mut path = Vec::with_capacity(FRAGMENT_TICKS);
    for _ in 0..FRAGMENT_TICKS {
        path.push(world_float(position));
        position += velocity;
        // Native Y points down: a fragment below the ground returns to it and reverses.
        if position.y > 0 {
            position.y = 0;
            velocity.y = -velocity.y;
        }
        velocity.y += 20;
    }
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::frame(WORLD, world_float(point)).unshifted(),
            assets: SpriteChoice::Fixed(SpriteAssetId(FRAGMENT)),
            palettes: SpriteChoice::Fixed(palette(FRAGMENT)),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(group),
                ticks: FRAGMENT_TICKS as u16,
            },
            // Native Q12 scale 0x2000 for groups 0..=3, 0x2800 after.
            scale: SpriteScale::uniform(if group < 4 { 2.0 } else { 2.5 }),
            rotation: SpriteRotation {
                phase: SpriteAngle::Random,
                // Native view Y reverses, so roll +0x200 per tick turns negative.
                speed: -angular_rate(0x200 as f32),
            },
            // Native RGB 128 through age 7, then 16 * (15 - age) to 16 at age 14.
            color: SpriteColor::Fade {
                from: Vec4::ONE,
                to: Vec3::splat(color::modulation(16)).extend(1.0),
                start: 7,
                end: 14,
            },
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::Path(path.into()),
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds spark `index` at native ground point `point` with launch angle `angle`.
fn spark(point: IVec3, index: i32, angle: i32) -> EffectOperation {
    let (sin, cos) = TRIG.sin_cos(Angle(angle));
    let (x, y) = (cos.mul(200), sin.mul(200));
    let (sin_y, cos_y) = TRIG.sin_cos(Angle(index * 256));
    // A native Y turn maps (x, y, 0) to (cos * x, y, -sin * x).
    let step = IVec3::new(cos_y.mul(x), y, (-sin_y).mul(x));
    let path: Arc<[Vec3]> = (0..SPARK_TICKS as i32)
        .map(|age| world_float(step * age))
        .collect();
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::frame(WORLD, world_float(point)).unshifted(),
            assets: SpriteChoice::Fixed(SpriteAssetId(SPARK)),
            palettes: SpriteChoice::Fixed(palette(SPARK)),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(0),
                ticks: SPARK_TICKS as u16,
            },
            // Native Q12 scale 0x6000 is 6.0.
            scale: SpriteScale::uniform(6.0),
            // The native sheet turns by Euler (0, index * 0x100, angle + 0x400) in world axes.
            orientation: SpriteOrientation::Euler {
                basis: SpriteBasis::Frame(BasisFrame::Anchor),
                angles: VectorSpread::Fixed {
                    value: sprite_euler(Vec3::new(
                        0.0,
                        (index * 256) as f32,
                        (angle + 1024) as f32,
                    )),
                },
                rates: VectorSpread::Fixed { value: Vec3::ZERO },
            },
            // Native RGB 128 - 16 * age ends at 16 on age 7.
            color: SpriteColor::Fade {
                from: Vec4::ONE,
                to: Vec3::splat(color::modulation(16)).extend(1.0),
                start: 0,
                end: 7,
            },
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::Path(path),
        ..ParticleRecipe::DEFAULT
    })
}

/// Returns independent random native offsets in `-half..half` on each axis.
fn jitter(context: &mut EffectContext, half: i32) -> IVec3 {
    IVec3::new(
        context.random.random_range(-half..half),
        context.random.random_range(-half..half),
        context.random.random_range(-half..half),
    )
}

impl EffectBehavior for Jibaku2 {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            self.sources = vec![None; context.recipients];
            let mut root = context.branch(None, 0);
            root.start(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(WORLD),
                origin: EffectAnchor::INVOCATION,
                // A zero axis mask places the frame at the world origin; heading +Z keeps world axes.
                axes: Vec3::ZERO,
                heading: FrameHeading::Direction(Vec3::Z),
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }))?;
            root.start(EffectOperation::sound(SoundRecipe::at(
                0x13e,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )))?;
            root.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(
                        StageRamp::q16(
                            0x1000,
                            FADE_TICKS,
                            FADE_BACK_AGE,
                            FADE_TICKS,
                            RampTop::Reached,
                        )
                        .weights(FADE_BACK_AGE + FADE_TICKS + 1),
                    ),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Mix,
            })?;
        }
        let mut started = mem::take(&mut self.pending);
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age >= BRANCH_TICKS {
                continue;
            }
            if age == 0 {
                let source = context
                    .source
                    .as_ref()
                    .and_then(|source| source.attachments.first().cloned().flatten())
                    .context("jibaku2 requires the acting actor's attachment selector 0")?;
                if let Some(slot) = self.sources.get_mut(recipient) {
                    *slot = Some(native(source));
                }
            }
            let Some(source) = self.sources.get(recipient).cloned().flatten() else {
                continue;
            };
            let ground = IVec3::new(source.x, 0, source.z);
            let mut operations = Vec::new();
            if age < 15 {
                let offset = jitter(context, 600);
                let bank = context.random.random_range(0..4_usize);
                // Native Q12 scale 0x2000 is 2.0.
                operations.push(sprite(bank, source + offset, IVec3::ZERO, 2.0));
            }
            if age == 15 {
                for _ in 0..12 {
                    let point = IVec3::new(
                        source.x + context.random.random_range(-200..200),
                        0,
                        source.z + context.random.random_range(-200..200),
                    );
                    let operation = fragment(context, point);
                    self.pending.push((recipient, operation));
                }
                for index in 0..12 {
                    let angle = -context.random.random_range(0..1024);
                    self.pending.push((recipient, spark(ground, index, angle)));
                }
                operations.push(EffectOperation::sound(SoundRecipe::at(
                    0x98,
                    EffectAnchor::source(PointSelection::Attachment(0)),
                )));
            }
            if matches!(age, 16 | 20 | 24) {
                operations.push(blast(source, (age as i32 - 15) >> 2));
            }
            if (16..21).contains(&age) {
                for _ in 0..4 {
                    let x = source.x + context.random.random_range(-800..800);
                    let y = -context.random.random_range(0..1200);
                    let z = source.z + context.random.random_range(-800..800);
                    operations.push(smoke(IVec3::new(x, y, z)));
                }
                for _ in 0..8 {
                    let (sin, cos) = TRIG.sin_cos(Angle(context.random.random_range(0..0x1000)));
                    let rise = -120 - context.random.random_range(0..40);
                    let step = IVec3::new(sin.mul(60), rise, cos.mul(60));
                    // Native Q12 scale 0x3000 is 3.0.
                    operations.push(sprite(
                        BURST,
                        IVec3::new(source.x, -200, source.z),
                        step,
                        3.0,
                    ));
                }
            }
            if (33..44).contains(&age) {
                for bank in [ELECTRIC, GLOW] {
                    let offset = jitter(context, 600);
                    operations.push(sprite(bank, source + offset, IVec3::ZERO, 2.0));
                }
            }
            if age == 40 {
                operations.push(EffectOperation::RevealRecipient);
            }
            started.extend(
                operations
                    .into_iter()
                    .map(|operation| (recipient, operation)),
            );
        }
        for (recipient, operation) in started {
            context.branch(Some(recipient), 0).start(operation)?;
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)? && self.pending.is_empty(),
        ))
    }
}
