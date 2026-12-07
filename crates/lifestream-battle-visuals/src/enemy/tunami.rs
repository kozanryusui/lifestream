//! Defines TUNAMI, a water surface that rolls over the arena and splashes every recipient.
//!
//! Big Wave, Huge Tidal Wave and Leviathan Scales play [`TUNAMI`](crate::enemy::tunami::TUNAMI)
//! (enemy effect `0x1a`); Sewer Tsunami plays [`GESUI1`](crate::enemy::tunami::GESUI1) (`0x48`) and
//! [`GESUI1_REVERSED`](crate::enemy::tunami::GESUI1_REVERSED) (`0x49`), which draw the same grid
//! and splashes with the `SPECIAL/GESUI1` images. [`Tunami`] is a mask-wide owner. The water grid
//! stands in native world axes; it does not move with the source or the recipients.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x132` at the acting enemy, darkens the arena to black over 4 ticks and starts the water grid for 50 ticks. |
//! | 20 | Lightens the arena over 8 ticks. |
//! | 37..=43 | Starts a `JO_C03` splash and a `BAKU1` splash near each recipient. |
//! | 40 | Reveals every result. |
//! | 59 | Returns. |
//!
//! # Water grid
//!
//! The grid has rows `r = -4..=15` and columns `c = 0..=15` of 1000 native
//! units. With grid age `a`, the values below are signed 16-bit integers:
//!
//! - `origin = a * (400 - 3a) - 1000` and row `q = r - trunc(origin / 1000)`.
//! - Corner `(q, c)` sits at native `x = (c - 8) * 1000`,
//!   `z = (origin + (q - 8) * 1000) * direction`.
//! - Its native height is `(sin[256 + 96c] * crest >> 12) - 200` with
//!   `crest = sin[p] * -2500 >> 12`, phase `p = 160a - 400q` and `p = 0`
//!   outside `0..=2048`. `sin` is the Q12 sine of `0x1000` angle units per turn.
//! - The direction is `-1` when the target-mask center's native Z is below the native Z of the
//!   acting enemy's attachment 9, else `+1`.
//!   [`GESUI1_REVERSED`](crate::enemy::tunami::GESUI1_REVERSED) uses `-1` when the center's native
//!   Z is above it instead, so unequal positions send its wave the other way.
//!
//! Quad `(r, c)` lists the corners `(q, c)`, `(q + 1, c)`, `(q, c + 1)` and
//! `(q + 1, c + 1)` with the texel bytes `(64c, 64q)`, `(64(c + 1), 64q)`,
//! `(64c, 64(q + 1))` and `(64(c + 1), 64(q + 1))`, in this order. A second
//! byte that wraps to zero becomes 255. When `c & 7 > 3` the U pair reflects,
//! and when `q & 7 > 3` the V pair reflects: the first byte becomes 255 if
//! zero, else `-byte`; the second becomes 0 if 255, else `-byte`.
//!
//! The water modulates the texture by raw gray `C`; `C = 128` keeps the
//! texture color and lower values keep `2C / 255` of it.
//!
//! | Grid age | `C` | Material |
//! | --- | --- | --- |
//! | 0..=3 | `32a` | Additive |
//! | 4..=43 | 128 | Alpha-blended |
//! | 44..=49 | `128 - 16 (a - 43)` | Additive |
//!
//! A quad draws only when the truncated mean view depth of its first three
//! corners, shifted right by two, is positive and every corner is in front
//! of the camera.
//!
//! # Splashes
//!
//! `JO_C03` draws at Q12 scale `0x2800` from the `seffect3` page at native
//! offsets in `[-300, 299]` per axis; `BAKU1` at Q12 `0x1800` at offsets in
//! `[-700, 699]`. Both sit at the recipient's first attachment sampled at
//! birth, play their table groups once at raw gray 128 and do not move.
//!
//! # Differences
//!
//! - Overlapping casts in the game share the direction and the wave state;
//!   each invocation here keeps its own. Category: shared-buffer side effects.
//! - Random offsets come from the effect's visual stream in a different draw
//!   order. Category: randomness details.

use crate::native::{word, world_float};
use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::recipe::{RampTop, StageRamp};
use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures, TextureSource},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, ParticleDistribution,
        ParticleRecipe, PointSelection, QuadTrailBuilder, QuadTrailFrame, QuadTrailRecipe,
        SoundRecipe, SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe,
        SpriteScale, TextureAssetId, TrailQuad, TrailVertex, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_fixed::{Angle, Trig};
use lifestream_render::model::ModelDepth;

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, sync::Arc};

/// Declares the water texture, the splash banks and the dispatch entry.
pub(crate) static TUNAMI: EffectScript = EffectScript {
    name: "tunami",
    assets: &[
        EffectAsset::Texture(TextureSource {
            asset: WATER,
            texture: "ff7/data/battle/special/tunami/1.tex",
            palette: 0,
        }),
        // Packed palette 0x7848 addresses the single row of `BAKU1`.
        EffectAsset::Sprite(SpriteSource::new(
            BURST.0,
            "ff7/data/battle/special/tunami/baku1.s",
            SpriteTextures::Single("ff7/data/battle/special/tunami/baku1.tex"),
            SpriteFrames::Range { start: 0, end: 12 },
            EffectBlend::Additive,
        )),
        // `JO_C03` has no texture of its own; packed palette 0x7d87 gives row 502 - 480 = 22 of `seffect3`.
        EffectAsset::Sprite(SpriteSource {
            palette: SPLASH_PALETTE,
            ..SpriteSource::new(
                SPLASH.0,
                "ff7/data/battle/special/tunami/jo_c03.s",
                SpriteTextures::Single("ff7/data/battle/seffect3.tex"),
                SpriteFrames::Range { start: 0, end: 8 },
                EffectBlend::Additive,
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&Tunami { reversed: false }),
};

/// Declares enemy effect `0x48`: the `SPECIAL/GESUI1` grid with the [`TUNAMI`] direction.
pub(crate) static GESUI1: EffectScript = EffectScript {
    name: "gesui1",
    assets: GESUI1_ASSETS,
    entries: &EffectScriptEntry::start(&Tunami { reversed: false }),
};

/// Declares enemy effect `0x49`: the `SPECIAL/GESUI1` grid with the reversed direction.
pub(crate) static GESUI1_REVERSED: EffectScript = EffectScript {
    name: "gesui1 reversed",
    assets: GESUI1_ASSETS,
    entries: &EffectScriptEntry::start(&Tunami { reversed: true }),
};

/// Lists the `SPECIAL/GESUI1` water texture and splash banks; `BAKU1` and the water have a single palette row.
const GESUI1_ASSETS: &[EffectAsset] = &[
    EffectAsset::Texture(TextureSource {
        asset: WATER,
        texture: "ff7/data/battle/special/gesui1/1.tex",
        palette: 0,
    }),
    EffectAsset::Sprite(SpriteSource::new(
        BURST.0,
        "ff7/data/battle/special/gesui1/baku1.s",
        SpriteTextures::Single("ff7/data/battle/special/gesui1/baku1.tex"),
        SpriteFrames::Range { start: 0, end: 12 },
        EffectBlend::Additive,
    )),
    EffectAsset::Sprite(SpriteSource {
        palette: SPLASH_PALETTE,
        ..SpriteSource::new(
            SPLASH.0,
            "ff7/data/battle/special/gesui1/jo_c03.s",
            SpriteTextures::Single("ff7/data/battle/seffect3.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )
    }),
];

/// Identifies the water texture.
const WATER: TextureAssetId = TextureAssetId(0);
/// Identifies the `BAKU1` splash bank.
const BURST: SpriteAssetId = SpriteAssetId(0);
/// Identifies the `JO_C03` splash bank.
const SPLASH: SpriteAssetId = SpriteAssetId(1);
/// Selects the `JO_C03` palette row of `seffect3`.
const SPLASH_PALETTE: u8 = 22;

/// Defines the water grid lifetime in battle frames.
const WATER_TICKS: u16 = 50;
/// Defines the age that lightens the arena.
const LIGHTEN_AGE: u32 = 20;
/// Defines the age that reveals every result.
const REVEAL_AGE: u32 = 40;
/// Defines the age on which the root returns.
const RETURN_AGE: u32 = 59;

/// Plays the water grid, the arena fade, the splashes and the result reveal.
#[derive(Clone, Copy)]
struct Tunami {
    /// Reverses the native Z direction rule.
    reversed: bool,
}

/// Selects the grid ages and the material that a water trail draws.
#[derive(Debug)]
enum WaterPass {
    /// Draws grid ages 0..=3 and 44..=49 additively.
    Edge,
    /// Draws grid ages 4..=43 with texel alpha.
    Full,
}

/// Rebuilds the water grid quads of a pass on every battle frame.
#[derive(Debug)]
struct WaterGrid {
    /// Native Z direction sign, `1` or `-1`, chosen at age 0.
    direction: i32,
    /// Grid ages and material of this trail.
    pass: WaterPass,
}

/// Returns the native height of corner row `q` and column `c` at grid age `age`.
fn height(age: i32, q: i32, c: i32) -> i32 {
    let phase = word(160 * age - 400 * q);
    let phase = if (0..=2048).contains(&phase) {
        phase
    } else {
        0
    };
    let crest = word(Trig::F64Round.sin(Angle(phase)).mul(-2500));
    word(Trig::F64Round.sin(Angle(256 + 96 * c)).mul(crest)) - 200
}

/// Returns the texel byte pair of an interval starting at cell `cell`, reflected when `cell & 7 > 3`.
fn texels(cell: i32) -> (u8, u8) {
    let first = (cell * 64) as u8;
    let mut second = ((cell + 1) * 64) as u8;
    if second == 0 {
        second = 255;
    }
    if cell & 7 > 3 {
        let first = if first == 0 {
            255
        } else {
            first.wrapping_neg()
        };
        let second = if second == 255 {
            0
        } else {
            second.wrapping_neg()
        };
        (first, second)
    } else {
        (first, second)
    }
}

/// Returns the raw gray of grid age `age`.
fn gray(age: i32) -> i32 {
    match age {
        0..=3 => 32 * age,
        4..=43 => 128,
        _ => 128 - 16 * (age - 43),
    }
}

impl QuadTrailBuilder for WaterGrid {
    fn build(&self, frame: &QuadTrailFrame, quads: &mut Vec<TrailQuad>) -> Result<bool> {
        let age = i32::from(frame.age);
        if age >= i32::from(WATER_TICKS) {
            return Ok(false);
        }
        let full = (4..=43).contains(&age);
        if full != matches!(self.pass, WaterPass::Full) {
            return Ok(true);
        }
        let value = color::modulation(gray(age));
        let color = Vec4::new(value, value, value, 1.0);
        let origin = word(word(age * (400 - 3 * age)) - 1000);
        let shift = origin / 1000;
        // Native depth along the view; Bevy view-local -Z is forward, at 0.01 world units per native unit.
        let depth = |position: Vec3| {
            frame.view.as_ref().map(|view| {
                -(view.compute_affine().inverse().transform_point3(position).z) / BATTLE_SCALE
            })
        };
        for row in -4..=15 {
            let q = word(row - shift);
            let (v0, v1) = texels(q);
            for c in 0..=15 {
                let (u0, u1) = texels(c);
                let corner = |q: i32, c: i32| {
                    let x = word((c - 8) * 1000);
                    let z = word((origin + (q - 8) * 1000) * self.direction);
                    world_float(IVec3::new(x, height(age, q, c), z))
                };
                let positions = [
                    corner(q, c),
                    corner(q + 1, c),
                    corner(q, c + 1),
                    corner(q + 1, c + 1),
                ];
                let depths = positions.map(&depth);
                if let [Some(d0), Some(d1), Some(d2), Some(d3)] = depths {
                    // The mean of the first three depths truncates, then shifts right by two.
                    let mean = ((d0 + d1 + d2) / 3.0).trunc() as i32;
                    if mean >> 2 <= 0 || [d0, d1, d2, d3].iter().any(|depth| *depth <= 0.0) {
                        continue;
                    }
                }
                let texel = [(u0, v0), (u1, v0), (u0, v1), (u1, v1)];
                let vertices = [0, 1, 2, 3].map(|index| TrailVertex {
                    position: positions[index],
                    color,
                    texel: Vec2::new(f32::from(texel[index].0), f32::from(texel[index].1)),
                });
                quads.push(TrailQuad(vertices));
            }
        }
        Ok(true)
    }
}

/// Builds a splash of bank `asset` at Q12 scale `scale` over `0x1000` and native offset `offset`.
fn splash(asset: SpriteAssetId, palette: u8, scale: f32, offset: IVec3) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::recipient(PointSelection::Attachment(0)).unshifted(),
            assets: SpriteChoice::Fixed(asset),
            palettes: SpriteChoice::Fixed(palette),
            playback: SpritePlayback::Bank,
            scale: SpriteScale::uniform(scale),
            color: SpriteColor::gray(color::modulation(128)),
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed {
                value: world_float(offset),
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}

/// Returns a native offset with each axis in `-half..half`.
fn jitter(context: &mut EffectContext, half: i32) -> IVec3 {
    IVec3::new(
        context.random.random_range(-half..half),
        context.random.random_range(-half..half),
        context.random.random_range(-half..half),
    )
}

/// Builds the water trail of `pass` in native Z direction `direction`.
fn water(direction: i32, pass: WaterPass) -> EffectOperation {
    let blend = match pass {
        WaterPass::Edge => EffectBlend::Additive,
        WaterPass::Full => EffectBlend::Opaque,
    };
    EffectOperation::QuadTrail(QuadTrailRecipe {
        texture: Some(WATER),
        blend,
        depth: ModelDepth::Automatic,
        ..QuadTrailRecipe::new(
            vec![EffectAnchor::INVOCATION],
            1,
            WATER_TICKS,
            Arc::new(WaterGrid { direction, pass }),
        )
    })
}

impl EffectBehavior for Tunami {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            // Bevy Z is native -Z: a center below the source in native Z lies above it in Bevy Z.
            let source = context
                .source
                .as_ref()
                .and_then(|source| source.attachments.get(9).cloned().flatten());
            let direction = match (source, self.reversed) {
                (Some(source), false) if context.origin.z > source.z => -1,
                (Some(source), true) if context.origin.z < source.z => -1,
                _ => 1,
            };
            let mut root = context.branch(None, 0);
            root.start(EffectOperation::sound(SoundRecipe::at(
                0x132,
                EffectAnchor::source(PointSelection::Attachment(9)),
            )))?;
            root.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(
                        StageRamp::q16(0x1000, 4, LIGHTEN_AGE, 8, RampTop::Peak)
                            .weights(LIGHTEN_AGE + 9),
                    ),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Modulate,
            })?;
            root.start(water(direction, WaterPass::Edge))?;
            root.start(water(direction, WaterPass::Full))?;
        }
        if (37..=43).contains(&age) {
            for recipient in 0..context.recipients {
                let small = jitter(context, 300);
                let large = jitter(context, 700);
                let mut branch = context.branch(Some(recipient), 0);
                // Native Q12 scales 0x2800 and 0x1800 are 2.5 and 1.5.
                branch.start(splash(SPLASH, SPLASH_PALETTE, 2.5, small))?;
                branch.start(splash(BURST, 0, 1.5, large))?;
            }
        }
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
