//! Defines Magic Breath's sparks that fly from the acting actor over the recipients.
//!
//! [`MagicBreath`] darkens the arena and starts a `MAGIKAL` spark on each of
//! ages 2..=32 at the acting actor's attachment 8. Each spark flies toward a
//! random point in a box above the recipients' center and grows from zero
//! scale. Spark paths are computed at birth with the integer motion of the
//! source.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x9c` at the recipients' center; saves the spark origin; starts the arena fade. |
//! | 2..=32 | Starts a spark for 19 frames on each age. |
//! | 45 | Reveals every result. |
//! | 47..=54 | The arena fade falls back. |
//! | 55 | Clears the arena fade and returns; the last sparks end on age 50. |

use crate::native::{native_vec, world_float};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::recipe::StageRamp;
use lifestream_fixed::Q12;

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorSlot, ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation,
        ParticleDistribution, ParticleIntegrator, ParticleRecipe, PointSelection, RadialSample,
        SoundPlacement, SoundRecipe, SpriteAngle, SpriteAssetId, SpriteChoice, SpriteColor,
        SpritePlayback, SpriteRecipe, SpriteSample, SpriteTrack, TrackPlane, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, sync::Arc};

/// Declares the spark sprite bank and the dispatch entry.
pub(crate) static MAGIC_BREATH: EffectScript = EffectScript {
    name: "magic-breath",
    assets: &[EffectAsset::Sprite(SpriteSource::new(
        0,
        "ff7/data/battle/blue/magikal/magikal.s",
        SpriteTextures::Single("ff7/data/battle/magikal.tex"),
        SpriteFrames::Range { start: 0, end: 1 },
        EffectBlend::Additive,
    ))],
    entries: &EffectScriptEntry::start(&MagicBreath {
        source: IVec3::ZERO,
        center: IVec3::ZERO,
    }),
};

/// Emits the sparks and darkens the arena, then reveals every result.
///
/// Action bindings must supply the acting actor's attachment selector 8 and at
/// least one result recipient with an attachment.
#[derive(Clone)]
struct MagicBreath {
    /// Spark origin in native units, captured on age 0.
    source: IVec3,
    /// Recipients' center in native units with Y `-1536`, captured on age 0.
    center: IVec3,
}

/// Defines the slot of the spark origin.
const ORIGIN: usize = 0;

/// Defines the first and last ages that start a spark.
const SPARK_AGES: (u32, u32) = (2, 32);

/// Defines the spark display duration in battle frames: sparks draw ages 0..=18.
const SPARK_TICKS: usize = 19;

/// Defines the age that reveals the results.
const REVEAL_AGE: u32 = 45;

/// Defines the age that clears the arena fade and returns.
const RETURN_AGE: u32 = 55;

/// Returns the spark colors: native RGB 128 through age 10, then `128 - (age - 10) * 16`.
///
/// Sprite rendering doubles native channels below 128, so 112..0 display as 224..0 of 255.
const fn spark_colors() -> [Vec4; SPARK_TICKS] {
    let mut colors = [Vec4::ONE; SPARK_TICKS];
    let mut age = 11;
    while age < SPARK_TICKS {
        let intensity = color::modulation(128 - (age as i32 - 10) * 16);
        colors[age] = Vec4::new(intensity, intensity, intensity, 1.0);
        age += 1;
    }
    colors
}

/// Lists the spark colors in spark age order.
static SPARK_COLORS: [Vec4; SPARK_TICKS] = spark_colors();

impl MagicBreath {
    /// Builds a spark aimed at a random point in the box above the recipients' center.
    fn spark(&self, context: &mut EffectContext) -> EffectOperation {
        // Destination X and Z lie within center - 2048 ..= center + 2047; destination Y
        // is -(random % 2304), above the ground. Native division truncates toward zero.
        let destination = IVec3::new(
            self.center.x + context.random.random_range(0..4096) - 2048,
            -context.random.random_range(0..2304),
            self.center.z + context.random.random_range(0..4096) - 2048,
        );
        let difference = destination - self.source;
        // The vertical velocity always points up (negative native Y).
        let velocity = IVec3::new(
            difference.x / 17,
            -(difference.y / 9).abs(),
            difference.z / 17,
        );
        // The scale step is trunc((0xa3d * ((random & 0xfff) + 0x800) >> 12) / 11) in Q12.
        let growth = Q12(0xa3d).mul(context.random.random_range(0..0x1000) + 0x800) / 11;
        let mut position = IVec3::ZERO;
        let mut vertical = velocity.y;
        let mut scale = 0;
        let mut path = Vec::with_capacity(SPARK_TICKS);
        let mut samples = Vec::with_capacity(SPARK_TICKS);
        for age in 0..SPARK_TICKS {
            path.push(world_float(position));
            samples.push(SpriteSample {
                offset: Vec2::ZERO,
                scale: Vec2::splat(Q12(scale).to_f32()),
                roll: 0.0,
                radial: RadialSample::Offset { distance: 0.0 },
            });
            // Each age draws before its update: X and Z move before age 17, Y moves
            // after age 6 and its velocity halves after age 15, and the scale grows
            // before age 11.
            if age < 17 {
                position.x += velocity.x;
                position.z += velocity.z;
            }
            if age > 6 {
                position.y += vertical;
                if age > 15 {
                    vertical >>= 1;
                }
            }
            if age < 11 {
                scale += growth;
            }
        }
        EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                playback: SpritePlayback::Hold {
                    frame: SpriteChoice::Fixed(0),
                    ticks: SPARK_TICKS as u16,
                },
                color: SpriteColor::Steps(&SPARK_COLORS),
                anchor: EffectAnchor::saved(ORIGIN).unshifted(),
                assets: SpriteChoice::Fixed(SpriteAssetId(0)),
                track: Some(Arc::new(SpriteTrack {
                    plane: TrackPlane::Camera,
                    samples: samples.into(),
                    orientation: SpriteAngle::Fixed { angle: 0.0 },
                })),
                ..SpriteRecipe::DEFAULT
            },
            distribution: ParticleDistribution::Independent {
                position: VectorSpread::Fixed { value: Vec3::ZERO },
                velocity: VectorSpread::Fixed { value: Vec3::ZERO },
            },
            integrator: ParticleIntegrator::Path(path.into()),
            ..ParticleRecipe::DEFAULT
        })
    }
}

/// Darkens the stage to Q12 `0x800` in eight frames, holds and lightens it from age 47 by `0x100` per frame.
const DARKNESS: StageRamp = StageRamp {
    delay: 0,
    rise_step: 256 << 16,
    rise_frames: 8,
    hold: 2048,
    fall_age: 47,
    fall_from: 2048 << 16,
    fall_step: 256 << 16,
};

impl EffectBehavior for MagicBreath {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            let source = context
                .source
                .as_ref()
                .and_then(|source| source.attachments.get(8).cloned().flatten())
                .context("magic breath requires the acting actor's attachment selector 8")?;
            let points = context
                .recipient_points
                .iter()
                .map(|point| {
                    point
                        .as_ref()
                        .map(|point| point.position)
                        .context("magic breath requires each recipient's attachment")
                })
                .collect::<Result<Vec<_>>>()?;
            self.source = native_vec(source).as_ivec3();
            let center = points.iter().sum::<Vec3>() / points.len().max(1) as f32;
            self.center = native_vec(center).as_ivec3().with_y(-1536);
            let mut effect = context.branch(None, 0);
            effect.start(EffectOperation::sound(SoundRecipe {
                sound: 0x9c,
                placement: SoundPlacement::Recipients,
            }))?;
            effect.start(EffectOperation::CaptureAnchor {
                slot: AnchorSlot(ORIGIN),
                anchor: EffectAnchor::source(PointSelection::Attachment(8)),
            })?;
            effect.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(DARKNESS.weights(RETURN_AGE)),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Mix,
            })?;
        }
        if (SPARK_AGES.0..=SPARK_AGES.1).contains(&age) {
            let operation = self.spark(context);
            context.branch(None, 0).start(operation)?;
        }
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
