//! Defines HEATBU, a spray of heat clouds from the acting enemy over the recipients under a red stage tint.
//!
//! Abnormal Breath and Tropic Wind play [`HEATBU`](crate::enemy::heatbu::HEATBU) (enemy effect
//! `0x66`). [`Heatbu`] is a mask-wide owner of 56 ticks. It saves the acting enemy's attachment
//! selector 8 point on age 0 as the source of every cloud.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Saves the source point; plays sound `0x165` at the recipients' center. |
//! | 0..=55 | Tints the stage toward `(0x20, 0, 0)`: stage fade `0x140 * age` on ages 0..=7, `0xa00` on ages 8..=46 and `max(0, 0xa00 - 0x140 * (age - 47))` on ages 47..=55. |
//! | 2..=32 | Starts a cloud at the source point. |
//! | 45 | Reveals every result. |
//! | 55 | Stops the channel 1 sound and clears the tint. |
//! | 56 | Returns once the clouds end. |
//!
//! # Clouds
//!
//! The target point is the recipients' center at native Y `-1536`. A cloud
//! has native velocity
//! `(trunc((cx + random % 4096 - 2048 - sx) / 17), trunc((-(random % 2304) - sy) / 9), trunc((cz + random % 4096 - 2048 - sz) / 17))`,
//! with the Y velocity forced negative (upward). It starts at Q12 scale zero
//! with the step `trunc(((2621 * ((random & 0xfff) + 2048)) >> 12) / 11)`.
//!
//! A cloud draws the single `MAGIKAL` group facing the camera on ages
//! 0..=18, `scale >> 2` native units toward the camera, at request gray 128
//! through age 10 and `128 - 16 * (age - 10)` after; the sprite path doubles
//! a gray below 128. After each draw it adds its X/Z velocity on ages
//! 0..=16, its Y velocity on ages 7..=18, halves its Y velocity (arithmetic
//! shift) on ages 16..=18 after the move and adds the scale step on ages
//! 0..=10. The draw is additive.

use super::frames::continued;
use crate::native::{native, word, world_float};
use lifestream_battle::authoring::color;
use lifestream_fixed::Q12;

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorRadial, ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, FrameHeading,
        FrameRecipe, FrameSlot, ParticleDistribution, ParticleRecipe, SoundRecipe, SpriteAssetId,
        SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_types::SoundChannel;
use rand::RngExt;
use std::borrow::Cow;

/// Declares the cloud bank and the dispatch entry of the HEATBU breaths.
///
/// The descriptor has flags `0x2a39` (additive). The `HEAT` texture holds a
/// single palette, so the table's packed palette `0x3ff0` binds row 0; the
/// texture loads from the battle directory.
pub(crate) static HEATBU: EffectScript = EffectScript {
    name: "heatbu",
    assets: &[EffectAsset::Sprite(SpriteSource::new(
        CLOUD.0,
        "ff7/data/battle/special/heatbu/magikal.s",
        SpriteTextures::Single("ff7/data/battle/heat.tex"),
        SpriteFrames::Range { start: 0, end: 1 },
        EffectBlend::Additive,
    ))],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Identifies the `MAGIKAL` cloud bank.
const CLOUD: SpriteAssetId = SpriteAssetId(0);
/// Identifies the world-axis frame captured on age 0.
const WORLD: usize = 0;
/// Defines the owner age that clears the tint and stops the sound.
const LAST_AGE: u32 = 55;
/// Defines the owner age that reveals every result.
const REVEAL_AGE: u32 = 45;
/// Defines the draws of a cloud.
const CLOUD_TICKS: i32 = 19;

/// Plays the clouds, the stage tint and the result reveals.
///
/// Action bindings must supply the acting actor's attachment selector 8.
#[derive(Clone)]
struct Heatbu {
    /// Native source point and the recipients' center at native Y `-1536`, saved on age 0.
    flight: Option<(IVec3, IVec3)>,
    /// Live clouds in birth order.
    clouds: Vec<Cloud>,
    /// Continuity key of the next started cloud.
    keys: u16,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Heatbu = Heatbu {
    flight: None,
    clouds: Vec::new(),
    keys: 0,
};

/// Stores a cloud.
#[derive(Clone)]
struct Cloud {
    /// Native position.
    position: IVec3,
    /// Native velocity per tick.
    velocity: IVec3,
    /// Q12 scale.
    scale: i32,
    /// Q12 scale step per tick.
    step: i32,
    /// Cloud age.
    age: i32,
    /// Continuity key of the cloud sprite.
    key: u16,
}

/// Returns the stage tint weights of owner ages 0..=55.
///
/// Stage fade `f` weighs `min(f >> 4, 255) / 255`.
fn tint() -> Vec<f32> {
    (0..=LAST_AGE as i32)
        .map(|age| {
            let fade = match age {
                0..=7 => 0x140 * age,
                8..=46 => 0xa00,
                55 => 0,
                _ => (0xa00 - 0x140 * (age - 47)).max(0),
            };
            color::stage_weight(fade)
        })
        .collect()
}

/// Builds the one-tick sprite of `cloud`.
fn sprite(cloud: &Cloud) -> EffectOperation {
    let request = if cloud.age <= 10 {
        128
    } else {
        128 - 16 * (cloud.age - 10)
    };
    let gray = color::modulation(request);
    // The scale passes as a 16-bit word.
    let scale = word(cloud.scale);
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor {
                // The center moves scale >> 2 native units toward the camera.
                radial: AnchorRadial::Fixed {
                    distance: -((scale >> 2) as f32) * BATTLE_SCALE,
                },
                ..EffectAnchor::frame(WORLD, world_float(cloud.position))
            },
            assets: SpriteChoice::Fixed(CLOUD),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(0),
                ticks: 1,
            },
            scale: SpriteScale::uniform(Q12(scale).to_f32()),
            color: SpriteColor::gray(gray),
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

impl EffectBehavior for Heatbu {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        if age == 0 {
            let source = context
                .source
                .as_ref()
                .and_then(|source| source.attachments.get(8).cloned().flatten())
                .context("heatbu requires the acting actor's attachment selector 8")?;
            // The invocation placement is the recipients' center.
            let center = native(context.origin);
            self.flight = Some((native(source), IVec3::new(center.x, -1536, center.z)));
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
                0x165,
                EffectAnchor::INVOCATION,
            )));
            operations.push(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(tint()),
                    color: color::flat_rgb(IVec3::new(0x20, 0, 0)),
                },
                target: ArenaTarget::Modulate,
            });
        }
        if (2..33).contains(&age) {
            if let Some((source, center)) = self.flight {
                let x = center.x + context.random.random_range(0..4096) - 2048;
                let y = -context.random.random_range(0..2304);
                let z = center.z + context.random.random_range(0..4096) - 2048;
                // Signed division truncates toward zero.
                let mut velocity =
                    IVec3::new((x - source.x) / 17, (y - source.y) / 9, (z - source.z) / 17);
                if velocity.y > 0 {
                    velocity.y = -velocity.y;
                }
                let step = Q12(context.random.random_range(0..4096) + 2048).mul(2621) / 11;
                self.clouds.push(Cloud {
                    position: source,
                    velocity,
                    scale: 0,
                    step,
                    age: 0,
                    key: self.keys,
                });
                self.keys = self.keys.wrapping_add(1);
            }
        }
        for cloud in &mut self.clouds {
            operations.push(continued(sprite(cloud), cloud.key));
            if cloud.age <= 16 {
                cloud.position.x += cloud.velocity.x;
                cloud.position.z += cloud.velocity.z;
            }
            if cloud.age >= 7 {
                cloud.position.y += cloud.velocity.y;
            }
            if cloud.age >= 16 {
                cloud.velocity.y >>= 1;
            }
            if cloud.age <= 10 {
                cloud.scale += cloud.step;
            }
            cloud.age += 1;
        }
        self.clouds.retain(|cloud| cloud.age < CLOUD_TICKS);
        if age == LAST_AGE {
            operations.push(EffectOperation::StopSound(SoundChannel::Channel1));
        }
        let mut root = context.branch(None, 0);
        root.start_all(operations)?;
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= LAST_AGE && self.clouds.is_empty()))
    }
}
