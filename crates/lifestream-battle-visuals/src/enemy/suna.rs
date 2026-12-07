//! Defines SUNA, a sand vortex from the acting enemy toward the recipients with sand grains and hit sparks.
//!
//! Sandstorm plays [`SUNA`](crate::enemy::suna::SUNA) (enemy effect `0x0c`). [`Suna`] is a
//! mask-wide owner of 50 ticks. It saves the acting enemy's attachment selector 8 point as the
//! source on age 0. The direction to the recipients' center gives the heading `h` (native +Z toward
//! the center: `atan2(dx, dz)` in `0x1000` units per turn), the horizontal distance `d` and the
//! native velocity `(trunc(dx / 20), 0, trunc(dz / 20))`.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x69` at the acting enemy; starts the vortex and the grain pool. |
//! | 32..=38 | Starts two hit sparks per recipient. |
//! | 35 | Reveals every result. |
//! | 50 | Returns once the vortex and the grains end. |
//!
//! # Vortex
//!
//! `SUNA2` draws on ages 0..=52 at the source, turned by native Euler
//! `(-128 * a, h - 0x400, 0x400)` (Z, then X, then Y), with Q12 axes
//! `(x, y, x)`: `x = ((8 * a + 256) * 0x1a00) >> 8` and
//! `y = i16(trunc(d * 0x1500 / 0xaf0))`. Its control is `16 * I`: `I`
//! starts at zero, rises by 1 after the draws of ages 0..=7 and falls by 1
//! after the draws of ages 46..=52. A control `k` below 128 keeps `2 * k` of
//! 255, and 128 keeps all. The draw is additive.
//!
//! # Grains
//!
//! The pool draws every live grain, raises its expansion `e` by 8, starts
//! eight grains on its ages 1..=39 and then ages every grain: the angle falls
//! by `0x80` and the age rises by 1; a grain ends at age 25. A grain starts
//! with radius `random & 0x1ff`, angle `random & 0xfff` and age 0, so it
//! first draws at age 1. The pool ends after age 40 once it is empty.
//!
//! A grain of age `t`, radius `r` and angle `a` draws at the source plus
//! `t` times the velocity plus the native point `(u, v, 0)` turned by native
//! Euler Y `h`, with `u = i16((trunc(cos(a) * r * t / 20) * (e + 256)) >> 20)`
//! and `v` the same with `sin`. It is an additive one-window-pixel dot
//! of raw RGB `(16 * f, 16 * f, 0)`, `f = 8` through age 16 and `25 - t` after.
//!
//! # Hit sparks
//!
//! A spark starts at the recipient's current attachment selector 0 point
//! plus independent native offsets in `[-500, 499]` and plays the eight
//! groups of a random `HIT1..4` table at Q12 scale `0x1000`, additively.
//!
//! # Differences
//!
//! - The original keeps the grains in a pool of 200 records and an attempt
//!   on a full pool starts nothing; a single cast never fills it. Lifestream
//!   starts every grain (capacity).

use crate::native::{native, word, world_float};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot, MeshAnimation,
        MeshAssetId, MeshRecipe, MeshSample, ParticleDistribution, ParticleRecipe, PointParticle,
        PointRecipe, PointSelection, PointShape, SoundRecipe, SpriteAssetId, SpriteChoice,
        SpriteColor, SpritePlayback, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::sync::Arc;

/// Declares the vortex mesh, the hit banks and the dispatch entry of Sandstorm.
///
/// The mesh descriptor has flags `0x00b1` (additive) and multiplier 25. The
/// hit descriptors have flags `0x2a39` (additive). The tables name packed
/// palette `0x7848`, but `HIT1` holds a single palette, so they bind row 0.
pub(crate) static SUNA: EffectScript = EffectScript {
    name: "suna",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                VORTEX.0,
                "ff7/data/battle/special/suna/suna2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        hit(HITS[0].0, "ff7/data/battle/special/suna/hit1.s"),
        hit(HITS[1].0, "ff7/data/battle/special/suna/hit2.s"),
        hit(HITS[2].0, "ff7/data/battle/special/suna/hit3.s"),
        hit(HITS[3].0, "ff7/data/battle/special/suna/hit4.s"),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Declares an eight-group hit spark bank on the `HIT1` texture.
const fn hit(asset: usize, table: &'static str) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource::new(
        asset,
        table,
        SpriteTextures::Single("ff7/data/battle/special/suna/hit1.tex"),
        SpriteFrames::Range { start: 0, end: 8 },
        EffectBlend::Additive,
    ))
}

/// Identifies the `SUNA2` vortex mesh.
const VORTEX: MeshAssetId = MeshAssetId(0);
/// Identifies the `HIT1..4` spark banks.
const HITS: [SpriteAssetId; 4] = [
    SpriteAssetId(0),
    SpriteAssetId(1),
    SpriteAssetId(2),
    SpriteAssetId(3),
];

/// Identifies the world-axis frame captured on age 0.
const WORLD: usize = 0;
/// Defines the owner age at which the root may return.
const OWNER_TICKS: u32 = 50;
/// Defines the owner age that reveals every result.
const REVEAL_AGE: u32 = 35;
/// Defines the draws of the vortex.
const VORTEX_TICKS: i32 = 53;
/// Defines the grain age that ends a grain.
const GRAIN_TICKS: i32 = 25;

/// Plays the vortex, the grain pool, the hit sparks and the result reveals.
///
/// Action bindings must supply the acting actor's attachment selector 8 and
/// each recipient's attachment selector 0.
#[derive(Clone)]
struct Suna {
    /// Flight geometry, saved on age 0.
    flight: Option<Flight>,
    /// Vortex age.
    vortex: i32,
    /// Vortex control `I`.
    control: i32,
    /// Pool age, or `None` once the pool ends.
    pool: Option<i32>,
    /// Pool expansion `e`.
    expansion: i32,
    /// Live grains: radius, angle and age.
    grains: Vec<(i32, i32, i32)>,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Suna = Suna {
    flight: None,
    vortex: 0,
    control: 0,
    pool: Some(0),
    expansion: 0,
    grains: Vec::new(),
};

/// Stores the source point and the direction to the recipients' center.
#[derive(Clone)]
struct Flight {
    /// Native source point.
    source: IVec3,
    /// Native grain velocity per grain age.
    velocity: IVec3,
    /// Native heading `h`.
    heading: i32,
    /// Q12 vortex Y scale.
    height: i32,
}

/// Returns a grain's native offset component: `i16((trunc(trig * r * t / 20) * (e + 256)) >> 20)`.
fn spread(trig: i32, radius: i32, age: i32, expansion: i32) -> i32 {
    // The original multiplies in wrapping signed 32-bit arithmetic.
    let base = trig.wrapping_mul(radius).wrapping_mul(age) / 20;
    word(base.wrapping_mul(expansion + 256) >> 20)
}

impl Suna {
    /// Draws the vortex and runs the grain pool.
    fn children(&mut self, context: &mut EffectContext, operations: &mut Vec<EffectOperation>) {
        let Some(flight) = self.flight.clone() else {
            return;
        };
        if self.vortex < VORTEX_TICKS {
            let age = self.vortex;
            let width = Q12(((8 * age + 256) * 0x1a00) >> 8).to_f32();
            let kept = color::modulation(16 * self.control);
            operations.push(EffectOperation::Mesh(MeshRecipe {
                anchor: EffectAnchor::frame(WORLD, world_float(flight.source)).unshifted(),
                mesh: VORTEX,
                animation: MeshAnimation::Samples(Arc::new([MeshSample {
                    transform: Transform {
                        rotation: euler_yxz(IVec3::new(-128 * age, flight.heading - 0x400, 0x400)),
                        scale: Vec3::new(width, Q12(flight.height).to_f32(), width),
                        ..Transform::IDENTITY
                    },
                    display_mix: color::keep(kept),
                    ..MeshSample::IDENTITY
                }])),
                ..MeshRecipe::DEFAULT
            }));
            if age < 8 {
                self.control += 1;
            }
            if age > 45 {
                self.control -= 1;
            }
            self.vortex += 1;
        }
        let Some(age) = self.pool else {
            return;
        };
        let turn = euler_yxz(IVec3::new(0, flight.heading, 0));
        let points: Arc<[PointParticle]> = self
            .grains
            .iter()
            .map(|(radius, angle, grain)| {
                let (sin, cos) = Trig::F32Trunc.sin_cos(Angle(*angle));
                let local = IVec3::new(
                    spread(cos.0, *radius, *grain, self.expansion),
                    spread(sin.0, *radius, *grain, self.expansion),
                    0,
                );
                let factor = if *grain <= 16 { 8 } else { 25 - *grain };
                let color = color::flat(16 * factor);
                PointParticle {
                    position: world_float(flight.source + flight.velocity * *grain)
                        + turn * world_float(local),
                    velocity: Vec3::ZERO,
                    colors: Arc::from([Vec3::new(color, color, 0.0)]),
                }
            })
            .collect();
        if !points.is_empty() {
            operations.push(EffectOperation::Points(PointRecipe {
                // Packet 0x6a draws a one-window-pixel dot: half a logical pixel.
                shape: PointShape::Corner(0.5),
                ..PointRecipe::new(EffectAnchor::frame(WORLD, Vec3::ZERO), points)
            }));
        }
        let live = self.grains.len();
        self.expansion += 8;
        if (1..40).contains(&age) {
            for _ in 0..8 {
                let radius = context.random.random_range(0..0x200);
                let angle = context.random.random_range(0..0x1000);
                self.grains.push((radius, angle, 0));
            }
        }
        for (_, angle, grain) in &mut self.grains {
            *angle -= 0x80;
            *grain += 1;
        }
        self.grains.retain(|(_, _, grain)| *grain < GRAIN_TICKS);
        self.pool = if age + 1 > 40 && live == 0 {
            None
        } else {
            Some(age + 1)
        };
    }
}

impl EffectBehavior for Suna {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        if age == 0 {
            let source = context
                .source
                .as_ref()
                .and_then(|source| source.attachments.get(8).cloned().flatten())
                .map(native)
                .context("suna requires the acting actor's attachment selector 8")?;
            // The invocation placement is the recipients' center.
            let difference = native(context.origin) - source;
            let heading =
                Angle::units_from_radians((difference.x as f32).atan2(difference.z as f32)).round()
                    as i32;
            // The original squares 16-bit differences and narrows the root to 16 bits.
            let (dx, dz) = (word(difference.x), word(difference.z));
            let distance = i32::from(((dx * dx + dz * dz) as f32).sqrt() as i16);
            self.flight = Some(Flight {
                source,
                // Signed division truncates toward zero.
                velocity: IVec3::new(difference.x / 20, 0, difference.z / 20),
                heading,
                height: word(distance * 0x1500 / 0xaf0),
            });
            operations.push(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(WORLD),
                origin: EffectAnchor::INVOCATION,
                // A zero axis mask places the frame at the world origin; heading +Z keeps world axes.
                axes: Vec3::ZERO,
                heading: FrameHeading::Direction(Vec3::Z),
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }));
            operations.push(EffectOperation::sound(SoundRecipe::at(
                0x69,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )));
        }
        if (32..39).contains(&age) {
            for recipient in context.recipient_points.clone().iter().flatten() {
                let Some(point) = recipient.attachments.first().cloned().flatten() else {
                    continue;
                };
                for _ in 0..2 {
                    let offset = IVec3::new(
                        context.random.random_range(0..1000) - 500,
                        context.random.random_range(0..1000) - 500,
                        context.random.random_range(0..1000) - 500,
                    );
                    let bank = context.random.random_range(0..HITS.len());
                    let Some(bank) = HITS.get(bank).cloned() else {
                        continue;
                    };
                    operations.push(EffectOperation::ParticleBurst(ParticleRecipe {
                        sprite: SpriteRecipe {
                            anchor: EffectAnchor::frame(WORLD, world_float(native(point) + offset))
                                .unshifted(),
                            assets: SpriteChoice::Fixed(bank),
                            playback: SpritePlayback::Bank,
                            // Native Q12 scale 0x1000 is 1.0; gray 128 keeps the colors.
                            scale: SpriteScale::uniform(1.0),
                            color: SpriteColor::gray(color::modulation(128)),
                            ..SpriteRecipe::DEFAULT
                        },
                        count: 1,
                        distribution: ParticleDistribution::Independent {
                            position: VectorSpread::Fixed { value: Vec3::ZERO },
                            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                        },
                        ..ParticleRecipe::DEFAULT
                    }));
                }
            }
        }
        self.children(context, &mut operations);
        let mut root = context.branch(None, 0);
        root.start_all(operations)?;
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        let done = age + 1 >= OWNER_TICKS && self.vortex >= VORTEX_TICKS && self.pool.is_none();
        Ok(Flow::until(done))
    }
}
