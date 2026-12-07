//! Defines the enemy effects that draw quads from the common `seffect1` page.
//!
//! Both effects start all recipient branches together and load no private
//! assets. Their quads are camera-facing 31-by-31 sprite-unit cells of
//! `seffect1.tex` whose U origin advances by 32 texels per frame.
//!
//! | Script | Effect | Use |
//! | --- | --- | --- |
//! | [`HOST_SPARKLE`](crate::enemy::host_quads::HOST_SPARKLE) | `0x5e` | Sparkles over the recipient's model points, used by Howling. |
//! | [`HOST_RAIN`](crate::enemy::host_quads::HOST_RAIN) | `0x72` | Quads that fall around the recipient, used by Lick. |
//!
//! # Sparkle branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0..=29 | Spawns two quads at the recipient's model points with native `±250` jitter and a random Q12 scale `0x1000..0x2000`; each plays nine frames 500 native units toward the camera. |
//! | 29 | Reveals the recipient's result. |
//!
//! # Falling branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0..=29 | Spawns three quads at a random angle and native radius `0..1000` around the recipient, at native height `-2100..-2001`; each falls 100 native units per tick until it passes the ground. |
//! | 30 | Reveals the recipient's result. |
//!
//! A falling quad starts its eight-frame U cycle at a random phase. Its gray
//! rises as `trunc(age * 128 / 5)` over ages 0..=4 and then holds 128; the
//! request doubles gray values below 128.
//!
//! A sparkle branch keeps a model-point cursor that starts at zero. Before
//! each birth the cursor advances by `1 + (random & 3)` points, modulo the
//! recipient's model-point count, and the quad starts at that point.

use crate::native::velocity;
use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::color;
use lifestream_fixed::Angle;

use lifestream_battle::authoring::{
    asset::{AtlasSource, AtlasVariant, EffectAsset},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorRadial, EffectAnchor, EffectOperation, ParticleDistribution, ParticleRecipe,
        PointSelection, SoundRecipe, SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback,
        SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;

/// Declares the sparkle quads and the dispatch entry of effect `0x5e`.
pub(crate) static HOST_SPARKLE: EffectScript = EffectScript {
    name: "host_sparkle",
    assets: &[atlas(&SPARKLE_VARIANTS, &[SPARKLE_PALETTE])],
    entries: &EffectScriptEntry::start(&SPARKLE_TEMPLATE),
};

/// Supplies the sparkle state with empty cursors, cloned at each start.
static SPARKLE_TEMPLATE: HostQuads = HostQuads::Sparkle {
    cursors: Vec::new(),
};

/// Declares the falling quads and the dispatch entry of effect `0x72`.
pub(crate) static HOST_RAIN: EffectScript = EffectScript {
    name: "host_rain",
    assets: &[atlas(&RAIN_VARIANTS, &[RAIN_PALETTE])],
    entries: &EffectScriptEntry::start(&HostQuads::Rain),
};

/// Declares a quad atlas of `seffect1.tex`.
pub(super) const fn atlas(
    variants: &'static [AtlasVariant],
    palettes: &'static [u8],
) -> EffectAsset {
    EffectAsset::Atlas(AtlasSource {
        texture: "ff7/data/battle/seffect1.tex",
        blend: EffectBlend::Additive,
        depth: ModelDepth::Automatic,
        // Native corner (-16, -16) and extent 31 multiply by 8 * 0.01; Bevy Y points up.
        origin: Vec2::new(-1.28, 1.28),
        size: Vec2::splat(2.48),
        uv_size: Vec2::new(30.0, 30.0),
        variants,
        palettes,
    })
}

/// Lists the sparkle frames: U advances by 32 texels per age and returns to zero on age 8.
static SPARKLE_VARIANTS: [AtlasVariant; 1] = [AtlasVariant {
    asset: SpriteAssetId(0),
    frames: &[
        [0, 0],
        [32, 0],
        [64, 0],
        [96, 0],
        [128, 0],
        [160, 0],
        [192, 0],
        [224, 0],
        [0, 0],
    ],
}];

/// Lists the eight phases of the falling quad cycle: U is `((age + phase) & 7) * 32`.
static RAIN_VARIANTS: [AtlasVariant; 8] = [
    rain(0),
    rain(1),
    rain(2),
    rain(3),
    rain(4),
    rain(5),
    rain(6),
    rain(7),
];

/// Declares the falling quad cycle for start `phase`, long enough for 22 frames.
const fn rain(phase: usize) -> AtlasVariant {
    AtlasVariant {
        asset: SpriteAssetId(phase),
        frames: RAIN_FRAMES
            .split_at(phase)
            .1
            .split_at(RAIN_TICKS as usize)
            .0,
    }
}

/// Lists the U cycle twice plus the tail that the latest phase needs.
static RAIN_FRAMES: [[u16; 2]; 29] = {
    let mut frames = [[0, 0]; 29];
    let mut index = 0;
    while index < 29 {
        frames[index] = [((index & 7) * 32) as u16, 0];
        index += 1;
    }
    frames
};

/// Lists the bank identities of the falling quad phases.
static RAIN_ASSETS: [SpriteAssetId; 8] = [
    SpriteAssetId(0),
    SpriteAssetId(1),
    SpriteAssetId(2),
    SpriteAssetId(3),
    SpriteAssetId(4),
    SpriteAssetId(5),
    SpriteAssetId(6),
    SpriteAssetId(7),
];

/// Lists the falling quad gray over ages 0..=4 and the held gray 128: raw `trunc(age * 128 / 5)`.
static RAIN_COLORS: [Vec4; 6] = [
    Vec4::new(0.0, 0.0, 0.0, 1.0),
    Vec4::new(
        color::modulation(25),
        color::modulation(25),
        color::modulation(25),
        1.0,
    ),
    Vec4::new(
        color::modulation(51),
        color::modulation(51),
        color::modulation(51),
        1.0,
    ),
    Vec4::new(
        color::modulation(76),
        color::modulation(76),
        color::modulation(76),
        1.0,
    ),
    Vec4::new(
        color::modulation(102),
        color::modulation(102),
        color::modulation(102),
        1.0,
    ),
    Vec4::ONE,
];

/// Selects the sparkle palette row: request word `0x7a07 >> 6 = 488` minus the palette origin 480.
const SPARKLE_PALETTE: u8 = 8;

/// Selects the falling quad palette row: request word `0x7947 >> 6 = 485` minus the palette origin 480.
const RAIN_PALETTE: u8 = 5;

/// Defines a falling quad's lifetime: native Y from `-2100` passes zero after 22 steps of 100.
const RAIN_TICKS: u16 = 22;

/// Starts every recipient branch on the same tick.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(0);

/// Defines the number of spawning ticks of a branch.
const SPAWN_TICKS: u32 = 30;

/// Defines the branch age at which a branch ends after its last quads finish.
const BRANCH_TICKS: u32 = SPAWN_TICKS + RAIN_TICKS as u32;

/// Selects the variant of an effect that draws `seffect1` quads.
#[derive(Clone)]
enum HostQuads {
    /// Effect `0x5e`: sparkles over the recipient's model points.
    Sparkle {
        /// Model-point cursor of each recipient branch, in recipient order; starts at zero.
        cursors: Vec<usize>,
    },
    /// Effect `0x72`: quads that fall around the recipient.
    Rain,
}

impl EffectBehavior for HostQuads {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            let sound = match self {
                Self::Sparkle { .. } => 0x166,
                Self::Rain => 0x11e,
            };
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::center(sound)))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let mut operations = Vec::new();
            if age < SPAWN_TICKS {
                match self {
                    Self::Sparkle { cursors } => {
                        let points = context
                            .recipient_points
                            .get(recipient)
                            .and_then(|point| point.as_ref())
                            .map_or(0, |point| point.points);
                        if cursors.len() <= recipient {
                            cursors.resize(recipient + 1, 0);
                        }
                        // A recipient without model points spawns no sparkles.
                        if let (Some(cursor), true) = (cursors.get_mut(recipient), points > 0) {
                            for _ in 0..2 {
                                // The cursor advances by 1 + (random & 3) points before each birth.
                                let step = 1 + context.random.random_range(0..4);
                                *cursor = (*cursor + step) % points;
                                operations.push(sparkle(*cursor, SPARKLE_PALETTE));
                            }
                        }
                    }
                    Self::Rain => {
                        for _ in 0..3 {
                            let angle = context.random.random_range(0..4096) as f32
                                * Angle::RADIANS_PER_UNIT;
                            let radius = context.random.random_range(0..1000) as f32;
                            let height = context.random.random_range(2001..=2100) as f32;
                            operations.push(rain_quad(angle, radius, height));
                        }
                    }
                }
            }
            let reveal = match self {
                Self::Sparkle { .. } => SPAWN_TICKS - 1,
                Self::Rain => SPAWN_TICKS,
            };
            if age == reveal {
                operations.push(EffectOperation::RevealRecipient);
            }
            let mut branch = context.branch(Some(recipient), 0);
            branch.start_all(operations)?;
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}

/// Builds a sparkle of bank zero at model point `point` of the recipient with palette row `palette`.
pub(super) fn sparkle(point: usize, palette: u8) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor {
                // Native camera-ray offset -500 becomes -5 world units at 0.01.
                radial: AnchorRadial::Fixed { distance: -5.0 },
                ..EffectAnchor::recipient(PointSelection::Index(point))
            },
            assets: SpriteChoice::Fixed(SpriteAssetId(0)),
            palettes: SpriteChoice::Fixed(palette),
            scale: SpriteScale::q12_masked(0x1000, 0xfff),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            // Native offsets [-250, 249] per axis become world units at 0.01, with Y and Z negated.
            position: VectorSpread::BoxRange {
                min: Vec3::new(-2.5, -2.49, -2.49),
                max: Vec3::new(2.49, 2.5, 2.5),
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds a falling quad at native `angle` in radians, `radius` and height `-height` about the recipient.
fn rain_quad(angle: f32, radius: f32, height: f32) -> EffectOperation {
    // Native (sin * r, -height, cos * r) converts to Bevy (x, -y, -z) at 0.01 from the ground point.
    let offset = Vec3::new(
        (angle.sin() * radius).floor(),
        height,
        -(angle.cos() * radius).floor(),
    ) * BATTLE_SCALE;
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::recipient(PointSelection::Attachment(0))
                .ground()
                .unshifted(),
            assets: SpriteChoice::Random(&RAIN_ASSETS),
            palettes: SpriteChoice::Fixed(RAIN_PALETTE),
            playback: SpritePlayback::Bank,
            color: SpriteColor::Steps(&RAIN_COLORS),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: offset },
            // Native Y +100 per tick falls.
            velocity: VectorSpread::Fixed {
                value: velocity(IVec3::new(0, 100, 0)),
            },
        },
        ..ParticleRecipe::DEFAULT
    })
}
