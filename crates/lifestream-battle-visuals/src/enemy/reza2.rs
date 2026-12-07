//! Defines REZA2's oscillating beam ribbons from a muzzle flash to each recipient.
//!
//! Four Laser and Sandgun play [`REZA2`](crate::enemy::reza2::REZA2). [`Reza2`] runs a branch for
//! each result recipient, starting four ticks apart. Each branch shows a `HASSYA` muzzle flash in
//! front of the acting enemy, sends ten beams that swing around their paths toward the recipient
//! and leave fading blue ribbons, and bursts `JO_C05` hit sprites at the recipient.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Starts the muzzle flash for eight ticks and the ten beams. |
//! | 0..=15 | Each beam leaves a ribbon segment each tick; a segment draws for eight ticks. |
//! | 10 | Reveals the recipient's result. |
//! | 11..=14 | Starts a hit sprite each tick near the recipient. |
//! | 30 | Ends the branch; the root returns after the last branch ends. |
//!
//! The root plays sound `0x6c` at the acting actor on age 0.
//!
//! # Launch point and flash
//!
//! The launch point `L` is the acting actor's attachment 8 plus native
//! `(0, 0, 400)` turned by the heading `h = atan2(dx, dz)` toward the
//! recipient's attachment 0. The flash draws at `L` for eight ticks, cycles
//! its four groups twice at Q12 scale `0x1800` and gray `0x60` of the neutral
//! `0x80`. It is a world sheet turned by native Euler `(0, h - 0x400, 0)`.
//!
//! # Beams
//!
//! Beam `j` in `0..10` starts at `L` with radius 0. Its center moves by
//! `trunc((T - L) / 10)` in X and Z toward the recipient point `T`, and by
//! `trunc((trunc((H - 200) / 10) * j - L.y) / 10)` in Y, where `H` is the native
//! Y of the recipient's attachment 10. Its amplitude is
//! `300 + (sin(0xcc * j) * 900 >> 12)`. Even beams start at angle
//! `random(0x200) - 0x100` and turn by `0x180 * s`; odd beams start at
//! `random(0x200) + 0x700` and turn by `-0x180 * s`. The sign `s` is `+1`
//! and becomes `-1` for the cast once a recipient lies at a lower native Z
//! than the acting actor.
//!
//! On beam age `a` in `0..16` the beam writes a segment from its point
//! `center + (cos(angle) * r >> 12, 0, sin(angle) * r >> 12)` before and
//! after a state change. Ages 0..=9 move the center and set
//! `r = sin(200 * a) * amplitude >> 12`; ages 10..=15 hold the center, turn
//! the angle and remove `trunc(r / 16)` from the radius.
//!
//! A segment draws as an additive untextured quad between its endpoints,
//! 20 native units above and below them. On segment age `k` in `0..8` all
//! corners use RGB `(0, (0x80 - 0x10 k) / 2, 0x80 - 0x10 k) / 255`.
//!
//! # Hit sprites
//!
//! A hit sprite draws the eight `JO_C05` groups at Q12 scale `0x2000` at the
//! recipient model point that the acting actor's attachment selector 0
//! names, plus independent native offsets in `[-500, 499]`. It samples the
//! stage page `seffect3`, as the table has no texture of its own.
//!
//! # Differences
//!
//! - The original keeps the turn sign in a word that no cast resets, so a
//!   reversed recipient also reverses later casts. Lifestream starts each
//!   cast at `+1` (shared-state side effects between casts).
//! - The original keeps all segments in a pool that every branch's renderer
//!   draws and ages, so overlapping branches draw and age each segment more
//!   than once per tick. Four Laser and Sandgun select a single recipient,
//!   so a cast has one branch and this never shows. With several
//!   recipients, which only the inspector produces, Lifestream draws and
//!   ages each branch's segments once per tick.
//! - The callback order of a new beam relative to the segment renderer is
//!   not fixed by the original's pool. The definition draws a segment first
//!   on the tick of its birth (undetermined order).

use crate::native::{native, word, world, wrap};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig};

use lifestream_battle::authoring::asset::EffectBlend;

use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        BasisFrame, EffectAnchor, EffectOperation, ParticleDistribution, ParticleRecipe,
        PointSelection, Polygon, PolygonBlend, PolygonRecipe, PolygonShape, PolygonSpace,
        PolygonVertex, SoundRecipe, SpriteAssetId, SpriteBasis, SpriteChoice, SpriteColor,
        SpriteOrientation, SpritePlayback, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};
use lifestream_render::model::ModelDepth;

use super::super::sprite_euler;
use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F64RoundMasked;

/// Declares REZA2's flash and hit banks and its dispatch entry.
pub(crate) static REZA2: EffectScript = EffectScript {
    name: "reza2",
    assets: &[
        EffectAsset::Sprite(SpriteSource::new(
            FLASH.0,
            "ff7/data/battle/special/reza2/hassya.s",
            SpriteTextures::Single("ff7/data/battle/special/reza2/hassya.tex"),
            SpriteFrames::Range { start: 0, end: 4 },
            EffectBlend::Additive,
        )),
        // Packed palette 0x7cc7 gives row 19 of the stage page: `(0x7cc7 >> 6) - 480`.
        EffectAsset::Sprite(SpriteSource {
            palette: HIT_PALETTE,
            ..SpriteSource::new(
                HIT.0,
                "ff7/data/battle/special/reza2/jo_c05.s",
                SpriteTextures::Single("ff7/data/battle/seffect3.tex"),
                SpriteFrames::Range { start: 0, end: 8 },
                EffectBlend::Additive,
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&Reza2 { sign: 1 }),
};

/// Identifies the `HASSYA` flash bank.
const FLASH: SpriteAssetId = SpriteAssetId(0);
/// Identifies the `JO_C05` hit bank.
const HIT: SpriteAssetId = SpriteAssetId(1);
/// Selects the hit palette row of the stage page.
const HIT_PALETTE: u8 = 19;

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 30;

/// Defines the number of beams of a branch.
const BEAMS: i32 = 10;

/// Defines the number of segments that a beam writes, one per beam age.
const BEAM_TICKS: i32 = 16;

/// Defines the number of beam ages that move the center.
const TRAVEL_TICKS: i32 = 10;

/// Defines the number of ticks that a segment draws.
const SEGMENT_TICKS: i32 = 8;

/// Plays recipient-spaced beam ribbons, flashes and hits.
///
/// Action bindings must supply the acting actor's attachment 8 and each
/// recipient's attachments 0 and 10.
#[derive(Clone, Copy)]
struct Reza2 {
    /// Turn sign of the beams: `+1`, or `-1` once a recipient lies at a lower native Z than the source.
    sign: i32,
}

impl EffectBehavior for Reza2 {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::at(
                    0x6c,
                    EffectAnchor::source(PointSelection::Placement),
                )))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            match age {
                0 => {
                    let operations = self.launch(context, recipient)?;
                    let mut branch = context.branch(Some(recipient), 0);
                    branch.start_all(operations)?;
                }
                10 => context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::RevealRecipient)?,
                11..=14 => context.branch(Some(recipient), 0).start(hit())?,
                _ => {}
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}

impl Reza2 {
    /// Builds the flash and the segment pool of a recipient branch.
    fn launch(
        &mut self,
        context: &mut EffectContext,
        recipient: usize,
    ) -> Result<Vec<EffectOperation>> {
        let source = native(
            context
                .source
                .as_ref()
                .and_then(|source| source.attachments[8])
                .context("reza2 requires the acting actor's attachment 8")?,
        );
        let target = context
            .recipient_points
            .get(recipient)
            .cloned()
            .flatten()
            .context("reza2 requires the recipient's attachments")?;
        let point =
            native(target.attachments[0].context("reza2 requires the recipient's attachment 0")?);
        let height =
            native(target.attachments[10].context("reza2 requires the recipient's attachment 10")?)
                .y;
        if point.z < source.z {
            self.sign = -1;
        }
        let difference = point - source;
        // Native heading in 0x1000 units per turn; `(0, 0, 400)` turned by it points at the recipient.
        let heading = Angle::units_from_radians((difference.x as f32).atan2(difference.z as f32))
            .round() as i32;
        let launch = wrap(
            source
                + IVec3::new(
                    TRIG.sin(Angle(heading)).mul(400),
                    0,
                    TRIG.cos(Angle(heading)).mul(400),
                ),
        );
        let anchor = EffectAnchor::source(PointSelection::Attachment(8)).unshifted();
        let flash = EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                anchor: anchor.clone(),
                assets: SpriteChoice::Fixed(FLASH),
                playback: SpritePlayback::Cycle { ticks: 8 },
                color: SpriteColor::gray(color::modulation(0x60)),
                // Native Q12 scale 0x1800 is 1.5.
                scale: SpriteScale::uniform(1.5),
                orientation: SpriteOrientation::Euler {
                    basis: SpriteBasis::Frame(BasisFrame::Anchor),
                    angles: VectorSpread::Fixed {
                        value: sprite_euler(Vec3::new(0.0, (heading - 0x400) as f32, 0.0)),
                    },
                    rates: VectorSpread::Fixed { value: Vec3::ZERO },
                },
                ..SpriteRecipe::DEFAULT
            },
            distribution: ParticleDistribution::Independent {
                position: VectorSpread::Fixed {
                    value: world(launch - source),
                },
                velocity: VectorSpread::Fixed { value: Vec3::ZERO },
            },
            ..ParticleRecipe::DEFAULT
        });
        let mut polygons = Vec::with_capacity((BEAMS * BEAM_TICKS) as usize);
        for beam in 0..BEAMS {
            let (start, turn) = if beam % 2 == 0 {
                (
                    context.random.random_range(0..0x200) - 0x100,
                    0x180 * self.sign,
                )
            } else {
                (
                    context.random.random_range(0..0x200) + 0x700,
                    -0x180 * self.sign,
                )
            };
            let step = IVec3::new(
                (point.x - launch.x) / 10,
                ((height - 200) / 10 * beam - launch.y) / 10,
                (point.z - launch.z) / 10,
            );
            let amplitude = 300 + TRIG.sin(Angle(0xcc * beam)).mul(900);
            let mut center = launch;
            let mut angle = start;
            let mut radius = 0;
            for age in 0..BEAM_TICKS {
                let from = endpoint(center, angle, radius);
                if age < TRAVEL_TICKS {
                    center = wrap(center + step);
                    radius = word(TRIG.sin(Angle(age * 200)).mul(amplitude));
                } else {
                    angle = word(angle + turn);
                    radius -= radius / 16;
                }
                let to = endpoint(center, angle, radius);
                polygons.push(Polygon {
                    delay: age as u16,
                    frames: (0..SEGMENT_TICKS)
                        .map(|segment| segment_quad(&from, &to, &source, segment))
                        .collect(),
                });
            }
        }
        let ribbons = EffectOperation::Polygons(PolygonRecipe {
            space: PolygonSpace::Anchor {
                anchor,
                follow: false,
            },
            polygons: polygons.into(),
            blend: PolygonBlend::Additive,
            depth: ModelDepth::Automatic,
            distance: None,
        });
        Ok(vec![flash, ribbons])
    }
}

/// Returns a beam's native segment endpoint for its center, angle and radius.
fn endpoint(center: IVec3, angle: i32, radius: i32) -> IVec3 {
    wrap(
        center
            + IVec3::new(
                TRIG.cos(Angle(angle)).mul(radius),
                0,
                TRIG.sin(Angle(angle)).mul(radius),
            ),
    )
}

/// Builds a segment quad at segment age `age`, relative to the native `source` point.
fn segment_quad(from: &IVec3, to: &IVec3, source: &IVec3, age: i32) -> PolygonShape {
    let blue = 0x80 - 0x10 * age;
    let color = color::flat_rgb(IVec3::new(0, blue / 2, blue));
    // Corners 20 native units above and below each endpoint, in strip order.
    let corner = |point: &IVec3, lift: i32| PolygonVertex {
        position: world(*point + IVec3::new(0, lift, 0) - *source),
        offset: Vec2::ZERO,
        color,
    };
    PolygonShape::Quad([
        corner(from, 20),
        corner(to, 20),
        corner(from, -20),
        corner(to, -20),
    ])
}

/// Builds a hit sprite near the recipient.
fn hit() -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::recipient(PointSelection::SourceAttachment(0)).unshifted(),
            assets: SpriteChoice::Fixed(HIT),
            palettes: SpriteChoice::Fixed(HIT_PALETTE),
            // Native Q12 scale 0x2000 is 2.0.
            scale: SpriteScale::uniform(2.0),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            // Native offsets [-500, 499] per axis become world units at 0.01, with Y and Z negated.
            position: VectorSpread::BoxRange {
                min: Vec3::new(-5.0, -4.99, -4.99),
                max: Vec3::new(4.99, 5.0, 5.0),
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}
