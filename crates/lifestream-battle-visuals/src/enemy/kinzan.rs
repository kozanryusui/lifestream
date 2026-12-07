//! Defines KINZAN, a burst of spinning coins from the acting enemy under an amber screen.
//!
//! Gold Mountain plays [`KINZAN`](crate::enemy::kinzan::KINZAN) (enemy effect `0x54`). [`Kinzan`]
//! starts a recipient branch every four ticks. Each branch captures the acting enemy's attachment
//! selector 9 on its age 0 as the cast's shared origin; its coins start at the origin that is
//! current at their birth.
//!
//! # Timeline
//!
//! Ages are branch ages; branch `n` starts on invocation age `4 * n`.
//! Invocation age 0 plays sound `0x11e` at the acting enemy.
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Moves the shared origin. |
//! | 0..=69 | Draws the amber screen overlay from the shared byte `v`; after the draw `v` rises by 4 on ages 0..=15 and falls by 4 on ages 55..=69. |
//! | 0..=37 | Starts three coins at the shared origin. |
//! | 60 | Reveals the recipient's result. |
//! | 70 | Ends the branch; the coins finish their own lifetimes. |
//!
//! The overlay at branch age `e` is additive RGB `(c, c, (c >> 1))` with
//! `c = (v * (3 + (e & 1))) >> 2` truncated to a byte: three quarters of `v`
//! on even ages and `v` on odd ages.
//!
//! # Coins
//!
//! A coin draws on each of its ages `0..=29`, then moves:
//!
//! - Birth: native X/Z velocity `(sin(a) * q >> 12, cos(a) * q >> 12)` for a
//!   random angle `a` and `q = random % 200`, native Y velocity
//!   `-200 - random % 200`, a random `COIN` group `0..=3` held for the whole
//!   lifetime and a random roll `0..=0xfff`.
//! - Draw: the camera-facing group rolled about the view axis by the roll
//!   word, at Q12 scale `0x1000`. Ages 0..=22 draw the texture's own alpha at
//!   white; ages 23..=29 draw additively at request gray `16 * (30 - age)`,
//!   which the sprite path doubles to `0xe0, 0xc0, ..., 0x20`.
//! - Move: adds the velocity to the position. A positive native Y (below the
//!   floor) clamps to zero and reverses the Y velocity. Then the Y velocity
//!   gains 20 and the roll gains `0x200`.
//!
//! # Differences
//!
//! - The original never resets the overlay byte, so a cast ends at 4 and the
//!   next cast starts there. Lifestream starts every cast at zero
//!   (shared-state side effect between casts).
//! - The coins update in birth order after the owners on each tick; the
//!   original updates its callbacks in slot order, which can place a coin's
//!   first draw on the next tick (slot order).

use super::frames::continued;
use crate::native::{native, world};
use lifestream_fixed::{Angle, Trig};

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::{
    asset::{EffectAsset, QuadSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    color,
    recipe::{
        EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot, MeshAnimation,
        MeshAssetId, MeshMotion, MeshRecipe, MeshSample, ParticleDistribution, ParticleRecipe,
        PointSelection, ScreenOrigin, SoundRecipe, SpriteAssetId, SpriteBasis, SpriteChoice,
        SpriteColor, SpriteOrientation, SpritePlayback, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use super::super::sprite_euler;
use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::sync::Arc;

/// Declares the two coin banks, the overlay quad and the dispatch entry of Gold Mountain.
///
/// Packed palette `0x7808` selects row 0. The effect directory has no files,
/// so the coins load from the battle directory.
pub(crate) static KINZAN: EffectScript = EffectScript {
    name: "kinzan",
    assets: &[
        // Descriptor flags 0x2a3c draw by the texture's own alpha.
        EffectAsset::Sprite(SpriteSource::new(
            SOLID.0,
            "ff7/data/battle/coin.s",
            SpriteTextures::Single("ff7/data/battle/coin.tex"),
            SpriteFrames::Range { start: 0, end: 4 },
            EffectBlend::Opaque,
        )),
        // Descriptor flags 0x2a39 draw additively.
        EffectAsset::Sprite(SpriteSource::new(
            FADING.0,
            "ff7/data/battle/coin.s",
            SpriteTextures::Single("ff7/data/battle/coin.tex"),
            SpriteFrames::Range { start: 0, end: 4 },
            EffectBlend::Additive,
        )),
        EffectAsset::Quad(QuadSource::viewport(OVERLAY, EffectBlend::Additive)),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Identifies the coin bank of ages 0..=22.
const SOLID: SpriteAssetId = SpriteAssetId(0);
/// Identifies the additive coin bank of ages 23..=29.
const FADING: SpriteAssetId = SpriteAssetId(1);
/// Identifies the overlay quad.
const OVERLAY: MeshAssetId = MeshAssetId(0);
/// Identifies the world-axis frame captured on age 0.
const WORLD: usize = 0;
/// Defines the recipient branch spacing.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);
/// Defines a branch's duration in battle frames.
const BRANCH_TICKS: u32 = 70;
/// Defines the branch age at which coin births stop.
const BIRTH_TICKS: u32 = 38;
/// Defines a coin's lifetime in battle frames.
const COIN_TICKS: u32 = 30;
/// Defines the first coin age that draws the additive fading bank.
const FADE_AGE: u32 = 23;

/// Plays the recipient branches, the coins, the overlay and the result reveals.
///
/// Action bindings must supply the acting actor's attachment selector 9.
#[derive(Clone)]
struct Kinzan {
    /// Native shared origin, moved by each branch's age 0.
    origin: IVec3,
    /// Live coins in birth order.
    coins: Vec<Coin>,
    /// Shared overlay word `v`.
    intensity: i32,
    /// Continuity key of the next started coin.
    keys: u16,
}

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Kinzan = Kinzan {
    origin: IVec3::ZERO,
    coins: Vec::new(),
    intensity: 0,
    keys: 0,
};

/// Stores a coin.
#[derive(Clone)]
struct Coin {
    /// Native position.
    position: IVec3,
    /// Native velocity per tick.
    velocity: IVec3,
    /// `COIN` group `0..=3`.
    group: usize,
    /// Native roll word, `0x1000` per turn.
    roll: i32,
    /// Coin age in battle frames.
    age: u32,
    /// Continuity key of the coin sprite.
    key: u16,
}

/// Builds the one-tick sprite of `coin`.
fn sprite(coin: &Coin) -> EffectOperation {
    // Request gray 16 * 8 = 0x80 holds before the fade; fading coins draw 16 * (30 - age).
    let (bank, gray) = if coin.age < FADE_AGE {
        (SOLID, color::modulation(16 * 8))
    } else {
        (FADING, color::modulation((16 * (30 - coin.age)) as i32))
    };
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::frame(WORLD, world(coin.position)).unshifted(),
            assets: SpriteChoice::Fixed(bank),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(coin.group),
                ticks: 1,
            },
            scale: SpriteScale::uniform(1.0),
            color: SpriteColor::gray(gray),
            orientation: SpriteOrientation::Euler {
                basis: SpriteBasis::View,
                angles: VectorSpread::Fixed {
                    value: sprite_euler(Vec3::new(0.0, 0.0, coin.roll as f32)),
                },
                rates: VectorSpread::Fixed { value: Vec3::ZERO },
            },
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

/// Builds the one-tick additive amber screen overlay of shared word `v` at branch age `age`.
fn overlay(intensity: i32, age: u32) -> EffectOperation {
    // The color word keeps 16 bits; red and green take its low byte, blue half the word.
    let color = ((intensity * (3 + (age & 1) as i32)) >> 2) as i16;
    let red = color::flat(i32::from(color as u8));
    let blue = color::flat(i32::from((color >> 1) as u8));
    EffectOperation::Mesh(MeshRecipe {
        mesh: OVERLAY,
        motion: Some(MeshMotion::Screen(ScreenOrigin::CENTER)),
        animation: MeshAnimation::Samples(Arc::new([MeshSample {
            display_mix: Vec4::new(red, red, blue, 1.0),
            ..MeshSample::IDENTITY
        }])),
        ..MeshRecipe::DEFAULT
    })
}

impl EffectBehavior for Kinzan {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let mut root = Vec::new();
        if context.age == 0 {
            root.push(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(WORLD),
                origin: EffectAnchor::INVOCATION,
                // A zero axis mask places the frame at the world origin; heading +Z keeps world axes.
                axes: Vec3::ZERO,
                heading: FrameHeading::Direction(Vec3::Z),
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }));
            root.push(EffectOperation::sound(SoundRecipe::at(
                0x11e,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )));
        }
        let ages = context.recipient_ages(&SPACING)?;
        let mut reveals = Vec::new();
        for (recipient, age) in &ages {
            if *age >= BRANCH_TICKS {
                continue;
            }
            if *age == 0 {
                let origin = context
                    .source
                    .as_ref()
                    .and_then(|source| source.attachments.get(9).cloned().flatten())
                    .context("kinzan requires the acting actor's attachment selector 9")?;
                self.origin = native(origin);
            }
            root.push(overlay(self.intensity, *age));
            if *age < 16 {
                self.intensity += 4;
            }
            if *age >= BRANCH_TICKS - 15 {
                self.intensity -= 4;
            }
            if *age < BIRTH_TICKS {
                for _ in 0..3 {
                    let angle = context.random.random_range(0..0x1000);
                    let radius = context.random.random_range(0..200);
                    let rise = context.random.random_range(0..200);
                    let group = context.random.random_range(0..4);
                    let roll = context.random.random_range(0..0x1000);
                    self.coins.push(Coin {
                        position: self.origin,
                        velocity: IVec3::new(
                            Trig::F64RoundMasked.sin(Angle(angle)).mul(radius),
                            -200 - rise,
                            Trig::F64RoundMasked.cos(Angle(angle)).mul(radius),
                        ),
                        group,
                        roll,
                        age: 0,
                        key: self.keys,
                    });
                    self.keys = self.keys.wrapping_add(1);
                }
            }
            if *age == 60 {
                reveals.push(*recipient);
            }
        }
        for coin in &mut self.coins {
            root.push(continued(sprite(coin), coin.key));
            coin.position += coin.velocity;
            if coin.position.y > 0 {
                coin.position.y = 0;
                coin.velocity.y = -coin.velocity.y;
            }
            coin.velocity.y += 20;
            coin.roll += 0x200;
            coin.age += 1;
        }
        self.coins.retain(|coin| coin.age < COIN_TICKS);
        let mut effect = context.branch(None, 0);
        effect.start_all(root)?;
        for recipient in reveals {
            context
                .branch(Some(recipient), 0)
                .start(EffectOperation::RevealRecipient)?;
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)? && self.coins.is_empty(),
        ))
    }
}
