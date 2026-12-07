//! Defines UZUMAKI, a tornado with spiraling sparks and ribbons around each recipient.
//!
//! Tornade Wave and Dragon Dance play [`UZUMAKI`](crate::enemy::uzumaki::UZUMAKI). [`Uzumaki`]
//! starts a recipient branch every 90 ticks. Each branch captures the recipient's attachment
//! selector 0 on the ground (native Y 0) on its age 0.
//!
//! # Timeline
//!
//! Ages are branch ages; branch `n` starts on invocation age `90 * n`.
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Empties the spark and ribbon pools, plays sound `0x4e` at the center and darkens the arena toward black to `0x400` over four ticks. |
//! | 4..=48 | Draws the tornado meshes, the sparks and the ribbons. |
//! | 4..=33 | Adds a spark record; ages 4, 9, .., 29 also add a ribbon record. |
//! | 34 | Reveals the recipient's result. |
//! | 34..=48 | Sets the shared scale `k` to `0x1000 + trunc((age - 34) * -0x1000 / 15)`. |
//! | 49 | Ends the branch and its pools. |
//!
//! # Records
//!
//! A record starts at radius `5000 + random % 1000`, height 0 and angle
//! `random & 0xfff`. On each draw it first takes three steps:
//!
//! - angle `a += trunc(0x25000 / r)`; height `y -= trunc(15000 / (r - 300))`;
//! - `d = -110` when `y >> 3 < -109`, otherwise `y >> 4`; `r = max(400, r - (d + 100))`;
//! - it writes `(r, y, 0)` turned about native Y by `a`, plus the center, to an eight-point history.
//!
//! A record ends after its draw of age 50.
//!
//! - Spark: draws the `n - 1` oldest of its last `n = min(age, 5)` history
//!   points as a camera-facing 47 by 47 `TORNAD00` quad, with gray
//!   `trunc(128 * j / 5) * k >> 12` for point `j = 1..n`.
//! - Ribbon: joins its last `n = min(age, 8)` history points with vertical
//!   quads 50 native units high. The first edge is black, each later edge
//!   adds `16 * k >> 12` to the gray and the last edge is black again.
//!
//! # Tornado
//!
//! `TORNADO1` and `TORNADO2` stand at the center, turned about native Y by
//! the shared phase, which rises by 128 after each draw. On draw `a < 15`
//! the control is `trunc(128 * a / 15)` and the Q12 axes are
//! `(trunc(5376 * a / 15), 5376, trunc(5376 * a / 15))`. From draw 15, with
//! `b = a - 15`, the control is `128 - trunc(128 * b / 30)` and every axis is
//! `5376 + trunc(4096 * b / 30)`. A control `c` below 128 keeps `2 * c` of 255.
//! Each branch's tornado starts at the phase that the earlier branches leave.
//!
//! # Differences
//!
//! - The original never clears the stage fade, so the arena stays darker
//!   after the cast until a later effect writes the fade. Lifestream restores
//!   the arena when the cast ends (shared-state side effect between casts).
//! - The tornado phase is a global that no cast resets. Lifestream starts
//!   every cast at zero (shared-state side effect between casts).
//! - The original pools hold 100 records each and drop births while full.
//!   Lifestream adds every record (capacity).

use crate::native::{native, word, world_float};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe,
        FrameSlot, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample, ParticleDistribution,
        ParticleRecipe, Polygon, PolygonRecipe, PolygonShape, PolygonVertex, SoundRecipe,
        SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe, SpriteScale,
        VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    table::{sprite, SpriteQuad},
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, sync::Arc};

/// Declares the tornado meshes, the spark quad and the dispatch entry.
///
/// The meshes have descriptor flags `0x00b1` (additive) and multiplier 25.
/// The spark quad's packed palette `0x7808` selects row 0.
pub(crate) static UZUMAKI: EffectScript = EffectScript {
    name: "uzumaki",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                TORNADO.0,
                "ff7/data/battle/special/uzumaki/tornado1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                TORNADO_INNER.0,
                "ff7/data/battle/special/uzumaki/tornado2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Sprite(SpriteSource::table(
            SPARK.0,
            &[&[SPARK_RECT]],
            SpriteTextures::Single("ff7/data/battle/special/uzumaki/tornad00.tex"),
            SpriteFrames::Indices(&[0]),
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Defines the spark quad: corner `(-24, -24)`, extent `(47, 47)` and texture rectangle `(0, 0)`.
const SPARK_RECT: SpriteQuad = sprite!(0; [-24, -24] [47, 47]; [0, 0]);
/// Identifies the `TORNADO1` mesh.
const TORNADO: MeshAssetId = MeshAssetId(0);
/// Identifies the `TORNADO2` mesh.
const TORNADO_INNER: MeshAssetId = MeshAssetId(1);
/// Identifies the spark quad bank.
const SPARK: SpriteAssetId = SpriteAssetId(0);
/// Identifies the world-axis frame captured on age 0.
const WORLD: usize = 0;
/// Defines the recipient branch spacing.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(90);
/// Defines a branch's duration in battle frames.
const BRANCH_TICKS: u32 = 50;
/// Defines the first branch age that draws.
const DRAW_AGE: u32 = 4;
/// Defines the draws of the tornado meshes.
const TORNADO_TICKS: i32 = 45;

/// Plays the recipient branches, the shared pools, the arena darkening and the result reveals.
///
/// Action bindings must supply each recipient's attachment selector 0.
#[derive(Clone)]
struct Uzumaki {
    /// Native ground center of the running branch.
    center: IVec3,
    /// Live spark records.
    sparks: Vec<Record>,
    /// Live ribbon records.
    ribbons: Vec<Record>,
    /// Shared Q12 scale `k`.
    scale: i32,
    /// Shared tornado phase, `0x1000` per turn.
    phase: i32,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Uzumaki = Uzumaki {
    center: IVec3::ZERO,
    sparks: Vec::new(),
    ribbons: Vec::new(),
    scale: 0x1000,
    phase: 0,
};

/// Stores an orbiting record and its history.
#[derive(Clone)]
struct Record {
    /// Record age in battle frames.
    age: i32,
    /// Native radius.
    radius: i32,
    /// Native height.
    height: i32,
    /// Native angle, `0x1000` per turn.
    angle: i32,
    /// Next history slot.
    cursor: usize,
    /// Native history points.
    history: [IVec3; 8],
}

impl Record {
    /// Creates a record at native `radius` and `angle`.
    fn new(radius: i32, angle: i32) -> Self {
        Self {
            age: 0,
            radius,
            height: 0,
            angle,
            cursor: 0,
            history: [IVec3::ZERO; 8],
        }
    }

    /// Takes the three orbit steps and writes a history point after each.
    fn advance(&mut self, center: IVec3) {
        for _ in 0..3 {
            // The original narrows each field to a signed 16-bit word.
            self.angle = word(self.angle + 0x25000 / self.radius);
            self.height = word(self.height - 15000 / (self.radius - 300));
            let step = if (self.height >> 3) < -109 {
                -110
            } else {
                self.height >> 4
            };
            self.radius = (self.radius - (step + 100)).max(400);
            let (sin, cos) = Trig::F32Trunc.sin_cos(Angle(self.angle));
            // A native Y turn maps (r, y, 0) to (cos * r, y, -sin * r).
            self.history[self.cursor] = IVec3::new(
                (cos.mul(self.radius)) + center.x,
                self.height,
                ((-sin).mul(self.radius)) + center.z,
            );
            self.cursor = (self.cursor + 1) & 7;
        }
    }

    /// Returns the last `count` history points, oldest first.
    fn last(&self, count: usize) -> Vec<IVec3> {
        (0..count)
            .map(|index| self.history[(self.cursor + 8 - count + index) & 7])
            .collect()
    }
}

/// Builds a one-tick spark quad at native `point` with raw gray `gray`.
fn spark(point: IVec3, gray: i32) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::frame(WORLD, world_float(point)).unshifted(),
            assets: SpriteChoice::Fixed(SPARK),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(0),
                ticks: 1,
            },
            // Native Q12 scale 0x1000 is 1.0.
            scale: SpriteScale::uniform(1.0),
            color: SpriteColor::gray(color::modulation(gray)),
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

/// Builds a ribbon's one-tick quads from its history `points`, oldest first, at shared scale `scale`.
fn ribbon(points: &[IVec3], scale: i32) -> Vec<Polygon> {
    let step = Q12(0x10).mul(scale);
    let vertex = |point: IVec3, lift: i32, gray: i32| PolygonVertex {
        position: world_float(point + IVec3::new(0, lift, 0)),
        offset: Vec2::ZERO,
        // The packet keeps the low byte of the gray.
        color: Vec3::splat(color::flat(gray & 0xff)),
    };
    let segments = points.len().saturating_sub(1);
    let mut gray = 0;
    let mut polygons = Vec::with_capacity(segments);
    for (index, pair) in points.windows(2).enumerate() {
        let first = gray;
        gray = if index + 1 == segments {
            0
        } else {
            gray + step
        };
        polygons.push(Polygon {
            delay: 0,
            frames: Arc::new([PolygonShape::Quad([
                vertex(pair[0], -25, first),
                vertex(pair[0], 25, first),
                vertex(pair[1], -25, gray),
                vertex(pair[1], 25, gray),
            ])]),
        });
    }
    polygons
}

/// Builds the tornado clips at native `center`, starting at phase `phase`.
fn tornado(center: IVec3, phase: i32) -> [EffectOperation; 2] {
    let samples: Arc<[MeshSample]> = (0..TORNADO_TICKS)
        .map(|age| {
            let (control, axes) = if age < 15 {
                let width = 5376 * age / 15;
                (
                    128 * age / 15,
                    Vec3::new(width as f32, 5376.0, width as f32),
                )
            } else {
                let late = age - 15;
                (
                    128 - 128 * late / 30,
                    Vec3::splat((5376 + 4096 * late / 30) as f32),
                )
            };
            MeshSample {
                transform: Transform {
                    rotation: euler_yxz(IVec3::new(0, phase + 128 * age, 0)),
                    scale: axes / 4096.0,
                    ..Transform::IDENTITY
                },
                display_mix: color::keep(color::modulation(control)),
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    [TORNADO, TORNADO_INNER].map(|mesh| {
        EffectOperation::Mesh(MeshRecipe {
            anchor: EffectAnchor::frame(WORLD, world_float(center)).unshifted(),
            mesh,
            animation: MeshAnimation::Samples(samples.clone()),
            ..MeshRecipe::DEFAULT
        })
    })
}

/// Returns the arena fade weights from invocation age 0 through `end`: a rise to `0x400` over four ticks.
///
/// The stage fade is a Q16 accumulator that rises by `(0x400 << 16) / 4` per
/// tick. Stage fade `f` weighs `min(f >> 4, 255) / 255`.
fn darkening(end: u32) -> Vec<f32> {
    (0..=i64::from(end))
        .map(|age| {
            let fade = (age.min(4) * ((0x400 << 16) / 4)) >> 16;
            // The fade stays in 0..=0x400, so the narrowing keeps it.
            color::stage_weight(fade as i32)
        })
        .collect()
}

impl EffectBehavior for Uzumaki {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let mut operations = Vec::new();
        if context.age == 0 {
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
            // The darkening holds until the last branch ends.
            let end = 90 * context.recipients.saturating_sub(1) as u32 + BRANCH_TICKS;
            operations.push(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(darkening(end)),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Mix,
            });
        }
        let mut reveal = None;
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age >= BRANCH_TICKS {
                continue;
            }
            if age == 0 {
                let point = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .and_then(|point| point.attachments.first().cloned().flatten())
                    .context("uzumaki requires the recipient's attachment selector 0")?;
                let point = native(point);
                self.center = IVec3::new(point.x, 0, point.z);
                self.sparks.clear();
                self.ribbons.clear();
                self.scale = 0x1000;
                operations.push(EffectOperation::sound(SoundRecipe::at(
                    0x4e,
                    EffectAnchor::frame(WORLD, world_float(self.center)).unshifted(),
                )));
            }
            if (DRAW_AGE..34).contains(&age) {
                if (age - DRAW_AGE).is_multiple_of(5) {
                    let radius = 5000 + context.random.random_range(0..1000);
                    let angle = context.random.random_range(0..0x1000);
                    self.ribbons.push(Record::new(radius, angle));
                }
                let radius = 5000 + context.random.random_range(0..1000);
                let angle = context.random.random_range(0..0x1000);
                self.sparks.push(Record::new(radius, angle));
            }
            if (34..49).contains(&age) {
                // The original divides toward zero.
                self.scale = 0x1000 + (age as i32 - 34) * -0x1000 / 15;
            }
            if age == 34 {
                reveal = Some(recipient);
            }
            if age == DRAW_AGE {
                operations.extend(tornado(self.center, self.phase));
                self.phase += 128 * TORNADO_TICKS;
            }
            if (DRAW_AGE..49).contains(&age) {
                for record in &mut self.sparks {
                    record.advance(self.center);
                    let count = record.age.min(5) as usize;
                    for (index, point) in record.last(count).into_iter().enumerate() {
                        if index + 1 < count {
                            let gray = Q12(128 * (index as i32 + 1) / 5).mul(self.scale);
                            operations.push(spark(point, gray));
                        }
                    }
                    record.age += 1;
                }
                self.sparks.retain(|record| record.age <= 50);
                let mut polygons = Vec::new();
                for record in &mut self.ribbons {
                    record.advance(self.center);
                    let count = record.age.min(8) as usize;
                    polygons.extend(ribbon(&record.last(count), self.scale));
                    record.age += 1;
                }
                self.ribbons.retain(|record| record.age <= 50);
                if !polygons.is_empty() {
                    operations.push(EffectOperation::Polygons(PolygonRecipe::new(
                        EffectAnchor::frame(WORLD, Vec3::ZERO),
                        polygons.into(),
                    )));
                }
            }
            if age + 1 == BRANCH_TICKS {
                self.sparks.clear();
                self.ribbons.clear();
            }
        }
        let mut root = context.branch(None, 0);
        root.start_all(operations)?;
        if let Some(recipient) = reveal {
            context
                .branch(Some(recipient), 0)
                .start(EffectOperation::RevealRecipient)?;
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}
