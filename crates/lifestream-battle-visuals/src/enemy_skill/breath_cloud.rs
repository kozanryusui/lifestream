//! Defines the Aqualung and Bad Breath sprite clouds over the recipients.
//!
//! Both clouds start a cohort of sprites on each of ages 2..=32 at random
//! fixed points in a box around the recipients' center on the ground. The
//! sprites do not move. The `Aqua` and `Bad Breath` items play the same
//! definitions.
//!
//! | Cloud | Sprites per age | Box half width | Box height | Sprite life | Sound |
//! | --- | --- | --- | --- | --- | --- |
//! | [`Aqualung`] | 2 `AQUA` | `0xa00` | 2304 | 14 frames, scale rises then falls | `0x9d` |
//! | [`BadBreath`] | 4 `KUSAI` | `0x8c0` | 2016 | 12 frames, one group per age | `0xa2` |
//!
//! Box sizes are native units; the box height derives from the
//! center heights `-1536` and `-1344`: `3 * (height / 2)`.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays the cloud sound at the recipients' center; Aqualung starts its blue arena tint. |
//! | 2..=32 | Starts a sprite cohort on each age. |
//! | 40 | Reveals every result; the Aqualung tint starts to fall back. |
//! | 48 | Returns; the last Aqualung sprites end on age 45, the last Bad Breath sprites on age 43. |

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorRadial, ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation,
        ParticleDistribution, ParticleRecipe, RadialSample, SoundPlacement, SoundRecipe,
        SpriteAngle, SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe, SpriteSample,
        SpriteScale, SpriteTrack, TrackPlane, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_fixed::Q12;

use anyhow::Result;
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::{borrow::Cow, sync::Arc};

/// Declares the `AQUA` sprite bank and the Aqualung dispatch entry.
pub(crate) static AQUALUNG: EffectScript = EffectScript {
    name: "aqualung",
    assets: &[EffectAsset::Sprite(SpriteSource::new(
        0,
        "ff7/data/battle/aqua.s",
        SpriteTextures::Single("ff7/data/battle/aqua.tex"),
        SpriteFrames::Range { start: 0, end: 1 },
        EffectBlend::Additive,
    ))],
    entries: &EffectScriptEntry::start(&Aqualung),
};

/// Declares the `KUSAI` sprite bank and the Bad Breath dispatch entry.
pub(crate) static BAD_BREATH: EffectScript = EffectScript {
    name: "bad-breath",
    assets: &[EffectAsset::Sprite(SpriteSource::new(
        0,
        "ff7/data/battle/kusai.s",
        SpriteTextures::Single("ff7/data/battle/kusai_1.tex"),
        SpriteFrames::Range { start: 0, end: 12 },
        EffectBlend::Additive,
    ))],
    entries: &EffectScriptEntry::start(&BadBreath),
};

/// Plays the Aqualung cloud and blue arena tint, then reveals every result.
#[derive(Clone, Copy)]
struct Aqualung;

/// Plays the Bad Breath cloud, then reveals every result.
///
/// The cloud draws sprite bank 0 of its script. Action bindings must supply
/// at least one result recipient.
#[derive(Clone)]
pub(crate) struct BadBreath;

/// Defines the first and last ages that start a sprite cohort.
const COHORT_AGES: (u32, u32) = (2, 32);

/// Defines the age that reveals the results.
const REVEAL_AGE: u32 = 40;

/// Defines the return age.
const RETURN_AGE: u32 = 48;

/// Defines the Aqualung sprite display duration in battle frames: sprites draw ages 0..=13.
const AQUA_TICKS: usize = 14;

/// Defines the Aqualung arena tint target: raw stage RGB `(0, 0, 0x30)`.
const AQUA_TINT: Vec3 = Vec3::new(0.0, 0.0, color::flat(0x30));

/// Returns a random native offset in the box `±half` wide and `height` tall above the center.
///
/// X and Z add `random % (2 * half) - half`; native Y is `-(random % height)`.
fn spot(random: &mut SmallRng, half: i32, height: i32) -> Vec3 {
    let x = random.random_range(0..half * 2) - half;
    let y = random.random_range(0..height);
    let z = random.random_range(0..half * 2) - half;
    // Native (x, -y, z) converts to Bevy (x, y, -z) at the battle scale.
    Vec3::new(x as f32, y as f32, -(z as f32)) * BATTLE_SCALE
}

/// Returns a random Q12 sprite scale `seed * ((random & 0xfff) + 0x800) >> 12`.
fn scale(random: &mut SmallRng, seed: i32) -> i32 {
    Q12(random.random_range(0..0x1000) + 0x800).mul(seed)
}

/// Builds a fixed sprite at `position` from the recipients' center on the ground.
fn sprite(mut sprite: SpriteRecipe, position: Vec3) -> EffectOperation {
    sprite.anchor.ground = true;
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: position },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}

/// Returns the Aqualung arena tint weight on `age`: Q12 `age * 0x180` before age 8,
/// `0xc00` through age 39, then falling by `0x180` per frame.
fn aqua_tint(age: i32) -> f32 {
    let fade = match age {
        0..8 => age * 0x180,
        8..40 => 0xc00,
        _ => (0xc00 - (age - 40) * 0x180).max(0),
    };
    color::stage_weight(fade)
}

impl Aqualung {
    /// Builds an `AQUA` sprite with its rising and falling scale.
    fn sprite(random: &mut SmallRng) -> EffectOperation {
        let initial = scale(random, 0xbb3);
        let position = spot(random, 0xa00, 2304);
        // The scale grows by trunc(initial / 6) after draws 0..=5, resets to the
        // initial scale after draw 6, then falls by the same step to at least zero.
        let step = initial / 6;
        let mut current = 0;
        let mut samples = Vec::with_capacity(AQUA_TICKS);
        for age in 0..AQUA_TICKS {
            samples.push(SpriteSample {
                offset: Vec2::ZERO,
                scale: Vec2::splat(Q12(current).to_f32()),
                roll: 0.0,
                // The sprite sits scale >> 2 native units toward the camera.
                radial: RadialSample::Offset {
                    distance: -((current >> 2) as f32) * BATTLE_SCALE,
                },
            });
            current = match age {
                0..6 => (current + step).min(0x7000),
                6 => initial,
                _ => (current - step).max(0),
            };
        }
        sprite(
            SpriteRecipe {
                playback: SpritePlayback::Hold {
                    frame: SpriteChoice::Fixed(0),
                    ticks: AQUA_TICKS as u16,
                },
                anchor: EffectAnchor::INVOCATION.unshifted(),
                track: Some(Arc::new(SpriteTrack {
                    plane: TrackPlane::Camera,
                    samples: samples.into(),
                    orientation: SpriteAngle::Fixed { angle: 0.0 },
                })),
                ..SpriteRecipe::DEFAULT
            },
            position,
        )
    }
}

impl BadBreath {
    /// Builds a `KUSAI` sprite that plays its twelve groups once, one group per age.
    fn sprite(random: &mut SmallRng) -> EffectOperation {
        let scale = scale(random, 0x27d2);
        let position = spot(random, 0x8c0, 2016);
        // Raw RGB 0x20.
        let gray = color::modulation(0x20);
        sprite(
            SpriteRecipe {
                color: SpriteColor::gray(gray),
                // The sprite sits scale >> 2 native units toward the camera.
                anchor: EffectAnchor {
                    radial: AnchorRadial::Fixed {
                        distance: -((scale >> 2) as f32) * BATTLE_SCALE,
                    },
                    ..EffectAnchor::INVOCATION
                },
                scale: SpriteScale::uniform(Q12(scale).to_f32()),
                ..SpriteRecipe::DEFAULT
            },
            position,
        )
    }
}

/// Starts the cloud operations shared by both definitions on `age`.
///
/// `cohort` builds a sprite and runs `count` times on each cohort age.
fn cloud(
    context: &mut EffectContext,
    sound: u16,
    count: usize,
    cohort: fn(&mut SmallRng) -> EffectOperation,
) -> Result<Flow> {
    let age = context.age;
    if age == 0 {
        context
            .branch(None, 0)
            .start(EffectOperation::sound(SoundRecipe {
                sound,
                placement: SoundPlacement::Recipients,
            }))?;
    }
    if (COHORT_AGES.0..=COHORT_AGES.1).contains(&age) {
        let operations: Vec<_> = (0..count).map(|_| cohort(&mut context.random)).collect();
        let mut effect = context.branch(None, 0);
        effect.start_all(operations)?;
    }
    if age == REVEAL_AGE {
        context.reveal_recipients()?;
    }
    Ok(Flow::until(age >= RETURN_AGE))
}

impl EffectBehavior for Aqualung {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            // The tint clears on the return age.
            context.branch(None, 0).start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned((0..RETURN_AGE as i32).map(aqua_tint).collect()),
                    color: AQUA_TINT,
                },
                target: ArenaTarget::Mix,
            })?;
        }
        cloud(context, 0x9d, 2, Self::sprite)
    }
}

impl EffectBehavior for BadBreath {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        cloud(context, 0xa2, 4, Self::sprite)
    }
}
