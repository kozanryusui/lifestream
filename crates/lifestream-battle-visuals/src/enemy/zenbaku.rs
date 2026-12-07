//! Defines ZENBAKU, explosions and smoke over a wide box around the target-mask center.
//!
//! Grenade, Transform and the Right arm item (item effect `0x16`) play
//! [`ZENBAKU`](crate::enemy::zenbaku::ZENBAKU). [`Zenbaku`] draws no geometry of its own; it starts
//! an explosion and a smoke sprite at random points of a fixed box on each emission age.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 2..=36 | Starts a `BAKU_1` explosion (16 frames) and a `SMOKE_1` puff (8 frames). |
//! | 2, 4, .., 36 | Plays sound `0x7c` at the recipients. |
//! | 44 | Reveals every result. |
//! | 52 | Returns: the last explosion, born on age 36, draws through age 51. |
//!
//! # Records
//!
//! Each family writes one or two records per emission age (random count
//! `(random & 1) + 1`) and draws the first. The others only consume random
//! values. A record draws `random` values in the order scale, X, Y, Z:
//!
//! - native X and Z: the target-mask center plus `random % 4928 - 2464`;
//! - native Y: `-(random % 2016)`, above the ground;
//! - `BAKU_1` Q12 scale: `i16(20388 * (random % 5120 + 2048) >> 12)`, with
//!   `20388 = trunc((896 << 12) / 180)`;
//! - `SMOKE_1` Q12 scale: `i16(18350 * (random % 4352 + 1792) >> 12)`, with
//!   `18350 = trunc((896 << 12) / 200)`.
//!
//! The explosion scale reaches `35674`, so the upper part of its range wraps
//! to a negative 16-bit value: those explosions draw turned by a half turn
//! and move away from the camera. Each sprite moves `-(scale >> 4)` native
//! units along its view ray, toward the camera for a positive scale. The
//! sprites draw their table groups in age order at gray 128.
//!
//! # Differences
//!
//! - The original keeps the records in a 444-record ring that every cast
//!   shares; a later cast can overwrite a record that an earlier sprite still
//!   draws. Lifestream gives each sprite its own record (shared-state side
//!   effect between casts).

use crate::native::world_float;
use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_fixed::Q12;

use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorRadial, EffectAnchor, EffectOperation, ParticleDistribution, ParticleRecipe,
        SoundPlacement, SoundRecipe, SpriteAssetId, SpriteChoice, SpriteRecipe, SpriteScale,
        VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::ops::RangeInclusive;

/// Declares the explosion and smoke banks and the dispatch entry.
pub(crate) static ZENBAKU: EffectScript = EffectScript {
    name: "zenbaku",
    assets: &[
        // The effect directory has no `BAKU_1` table, so it loads from the battle directory.
        EffectAsset::Sprite(SpriteSource::new(
            EXPLOSION.0,
            "ff7/data/battle/baku_1.s",
            SpriteTextures::Single("ff7/data/battle/special/zenbaku/baku1.tex"),
            SpriteFrames::Range { start: 0, end: 16 },
            EffectBlend::Additive,
        )),
        // Packed palette 0x7848 addresses the single palette row of `SMOKE_1`.
        EffectAsset::Sprite(SpriteSource::new(
            SMOKE.0,
            "ff7/data/battle/special/zenbaku/smoke_1.s",
            SpriteTextures::Single("ff7/data/battle/special/zenbaku/smoke_1.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&Zenbaku),
};

/// Emits the explosion and smoke sprites, plays the sounds and reveals every result on age 44.
///
/// The invocation placement must be the target-mask center.
#[derive(Clone, Copy)]
struct Zenbaku;

/// Identifies the `BAKU_1` explosion bank.
const EXPLOSION: SpriteAssetId = SpriteAssetId(0);

/// Identifies the `SMOKE_1` bank.
const SMOKE: SpriteAssetId = SpriteAssetId(1);

/// Defines the first and last emission ages.
const EMISSION: RangeInclusive<u32> = 2..=36;

/// Defines the age that reveals the results.
const REVEAL_AGE: u32 = 44;

/// Defines the age on which the root returns.
const RETURN_AGE: u32 = 52;

/// Defines the explosion scale numerator: `trunc((896 << 12) / 180)`.
const EXPLOSION_SCALE: i32 = Q12::ratio(896, 180).0;

/// Defines the smoke scale numerator: `trunc((896 << 12) / 200)`.
const SMOKE_SCALE: i32 = Q12::ratio(896, 200).0;

/// Draws a record and returns its native offset from the ground point below the center and its Q12 scale.
///
/// `scale` is the family's numerator; `base` and `span` give its random factor `random % span + base`.
fn record(context: &mut EffectContext, scale: i32, base: i32, span: i32) -> (IVec3, i16) {
    let factor = context.random.random_range(0..span) + base;
    // The original stores the scale as a signed 16-bit word, so large products wrap.
    let scale = Q12(scale).mul(factor) as i16;
    let offset = IVec3::new(
        context.random.random_range(0..4928) - 2464,
        -context.random.random_range(0..2016),
        context.random.random_range(0..4928) - 2464,
    );
    (offset, scale)
}

/// Builds the sprite of a record.
fn sprite(asset: SpriteAssetId, offset: IVec3, scale: i16) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor {
                // The sprite moves -(scale >> 4) native units along its view ray; negative is toward the camera.
                radial: AnchorRadial::Fixed {
                    distance: -f32::from(scale >> 4) * BATTLE_SCALE,
                },
                ..EffectAnchor::INVOCATION.ground()
            },
            assets: SpriteChoice::Fixed(asset),
            // A negative Q12 scale turns the quad by a half turn.
            scale: SpriteScale::uniform(Q12(i32::from(scale)).to_f32()),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed {
                value: world_float(offset),
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}

impl EffectBehavior for Zenbaku {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if EMISSION.contains(&age) {
            // Each family draws its record count, then its records; only the first record draws.
            let mut drawn = Vec::with_capacity(2);
            for (asset, scale, base, span) in [
                (EXPLOSION, EXPLOSION_SCALE, 2048, 5120),
                (SMOKE, SMOKE_SCALE, 1792, 4352),
            ] {
                let count = context.random.random_range(0..2_u32) + 1;
                let (offset, value) = record(context, scale, base, span);
                drawn.push(sprite(asset, offset, value));
                for _ in 1..count {
                    record(context, scale, base, span);
                }
            }
            let mut effect = context.branch(None, 0);
            effect.start_all(drawn)?;
            if age.is_multiple_of(2) {
                effect.start(EffectOperation::sound(SoundRecipe {
                    sound: 0x7c,
                    placement: SoundPlacement::Recipients,
                }))?;
            }
        }
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
