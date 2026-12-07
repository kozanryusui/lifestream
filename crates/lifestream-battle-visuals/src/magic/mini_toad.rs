//! Defines Mini and Toad.
//!
//! Each effect runs a branch per result recipient, starting one tick apart.
//! A branch captures the recipient's first attachment. On branch ages 2..=27
//! it starts a batch of stationary sprites at random positions around that
//! point; each sprite plays the bank's groups once. The batch size, the
//! placement and the sprite size differ per spell.
//!
//! | Effect | Sprites per age | Sprite groups | Vertical placement | Reveal | Branch end |
//! | --- | ---: | ---: | --- | ---: | ---: |
//! | Mini | 3 | 8 | From `h` below to `3h` above the point, `h = -y / 2` | 28, with sound `0xb1` at the point | 35 |
//! | Toad | 4 | 12 | From the ground up to twice the point height | 12 | 40 |
//!
//! Both play sound `0x134` at the recipients on the first tick. The radius
//! `r = min(extent + 0xe0, 0x4f2)` native units sets the horizontal range
//! `[-r, r)` around the point and the sprite size.

use crate::native::world;
use crate::random::rand15;
use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_fixed::Q12;

use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorRadial, AnchorSlot, EffectAnchor, EffectOperation, ParticleDistribution,
        ParticleRecipe, PointSelection, SoundPlacement, SoundRecipe, SpriteRecipe, SpriteScale,
        VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;

/// Declares Mini's sprite bank.
pub(crate) static MINI: EffectScript = EffectScript {
    name: "minimam",
    assets: &[EffectAsset::Sprite(SpriteSource::new(
        0,
        "ff7/data/battle/mini_1.s",
        SpriteTextures::Single("ff7/data/battle/mini_1.tex"),
        SpriteFrames::Range { start: 0, end: 8 },
        EffectBlend::Additive,
    ))],
    entries: &EffectScriptEntry::start(&Shrink::Mini),
};

/// Declares Toad's sprite bank.
pub(crate) static TOAD: EffectScript = EffectScript {
    name: "todo",
    assets: &[EffectAsset::Sprite(SpriteSource::new(
        0,
        "ff7/data/battle/todo_3.s",
        SpriteTextures::Single("ff7/data/battle/magic/todo/todo_1.tex"),
        SpriteFrames::Range { start: 0, end: 12 },
        EffectBlend::Additive,
    ))],
    entries: &EffectScriptEntry::start(&Shrink::Toad),
};

/// Selects the Mini or Toad sprite schedule.
///
/// Action bindings must supply at least one result recipient with an attachment.
#[derive(Clone, Copy)]
enum Shrink {
    /// Starts three sprites per age in a band around the point and reveals at age 28.
    Mini,
    /// Starts four sprites per age between the ground and twice the point height and reveals at age 12.
    Toad,
}

/// Starts successive recipient branches one tick apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(1);

/// Identifies the saved recipient point in each branch.
const POINT: usize = 0;

impl Shrink {
    /// Returns the sprites per age, reveal age, branch duration and size divisor.
    ///
    /// The base Q12 sprite scale is `(r << 12) / divisor`.
    fn schedule(&self) -> (u32, u32, u32, i32) {
        match self {
            Self::Mini => (3, 28, 35, 0x21c),
            Self::Toad => (4, 12, 40, 0x1c2),
        }
    }

    /// Builds a sprite at a random position around the point at native height `y`.
    ///
    /// `radius` is `r` in native units. Native offsets convert to Bevy
    /// `(x, -y, -z)` at the battle scale. The Q12 scale is the base scale times
    /// `((random & 0xfff) + 0x800) >> 12`; the camera-ray offset is `-(scale >> 2)` native units.
    fn sprite(&self, context: &mut EffectContext, radius: i32, y: i32) -> EffectOperation {
        let (_, _, _, divisor) = self.schedule();
        let random = &mut context.random;
        let x = random.random_range(0..2 * radius) - radius;
        let z = random.random_range(0..2 * radius) - radius;
        let rise = match self {
            // Native Y is py - (random % 4h) + h with h = -(py >> 1).
            Self::Mini => {
                let half = -(y >> 1);
                half - random.random_range(0..(4 * half).max(1))
            }
            // Native Y is -(random % -2py), measured from the ground.
            Self::Toad => -random.random_range(0..(-2 * y).max(1)) - y,
        };
        let scale = Q12::ratio(radius, divisor).mul((rand15(random) & 0xfff) + 0x800);
        EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                anchor: EffectAnchor {
                    radial: AnchorRadial::Fixed {
                        distance: -((scale >> 2) as f32) * BATTLE_SCALE,
                    },
                    ..EffectAnchor::saved(POINT)
                },
                scale: SpriteScale::uniform(Q12(scale).to_f32()),
                ..SpriteRecipe::DEFAULT
            },
            distribution: ParticleDistribution::Independent {
                position: VectorSpread::Fixed {
                    value: world(IVec3::new(x, rise, z)),
                },
                velocity: VectorSpread::Fixed { value: Vec3::ZERO },
            },
            ..ParticleRecipe::DEFAULT
        })
    }
}

impl EffectBehavior for Shrink {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let (count, reveal, duration, _) = self.schedule();
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe {
                    sound: 0x134,
                    placement: SoundPlacement::Recipients,
                }))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            // Native radius min(size + 0xe0, 0x4f2) and point height; Bevy Y converts back to native -Y.
            let (radius, y) = context
                .recipient_points
                .get(recipient)
                .and_then(Option::as_ref)
                .map(|point| {
                    (
                        ((point.extent / BATTLE_SCALE) as i32 + 0xe0).min(0x4f2),
                        (-point.position.y / BATTLE_SCALE) as i32,
                    )
                })
                .context("mini and toad require each recipient's attachment")?;
            let sprites = if (2..28).contains(&age) {
                (0..count)
                    .map(|_| self.sprite(context, radius.max(1), y))
                    .collect()
            } else {
                Vec::new()
            };
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(POINT),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                })?;
            }
            branch.start_all(sprites)?;
            if age == reveal {
                branch.start(EffectOperation::RevealRecipient)?;
                if matches!(self, Self::Mini) {
                    branch.start(EffectOperation::sound(SoundRecipe::at(
                        0xb1,
                        EffectAnchor::saved(POINT),
                    )))?;
                }
            }
        }
        Ok(Flow::until(context.recipients_done(&SPACING, duration)?))
    }
}
