//! Defines Breath of the Earth's spiral wind ribbons and earth sprites.
//!
//! [`BreathOfTheEarth`] runs a branch for each result recipient, all starting
//! together. Each branch captures the recipient's attachment point and draws two
//! ribbons that spiral in toward it on the ground and then rise. Each ribbon drops
//! a `DAICHI` sprite near its head on every frame.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x1db` at the recipients' center, captures each attachment point and starts both ribbons. |
//! | 0..=44 | Draws each ribbon's quad window and births a `DAICHI` sprite at each ribbon head on each frame. |
//! | 15 | Reveals each recipient's result and ends the branch's timeline. |
//!
//! # Ribbon path
//!
//! A ribbon advances two path steps per frame. Each step adds `0x1f400 / r`
//! (truncated, `0x1000` per turn) to its phase `p`. For the first thirty steps
//! the signed radius `r` then changes by `s` and the point stays on the ground;
//! afterwards `r` stays fixed and the point rises to native Y
//! `-2000 * (step - 30) / 60`. The point is the captured X/Z plus native
//! `(r * cos p, y, -r * sin p)`; captured Y is unused. The two ribbons start at
//! phase zero with `(r, s) = (3000, -83)` and `(-3000, 83)`, so they turn in
//! opposite directions and end at radius `510`. Native `(x, y, z)` converts to
//! Bevy `(x, -y, -z) * 0.01`.
//!
//! # Ribbon quads
//!
//! Each ribbon keeps its start point and every path step. The start point is
//! native `(r, 0, 0)` without the captured X/Z, so the first quads run from near
//! the arena center. On frame `k`, the newest step is `h = 2k + 1` and the
//! ribbon draws `n` quads over the newest `n + 1` points, oldest first:
//! `n = min(2k + 2, 20)` while `h <= 70`, then `n = 90 - h`. The window grows
//! by two quads per frame, holds twenty and shrinks from the tail from frame 35
//! through frame 44; frame 45 ends the ribbon.
//!
//! A quad between an older point `P` and a newer point `Q` has the vertical
//! sides `P` and `Q` from native Y `-100` to `+100`. Each quad draws the
//! `HL_WIND` texture, palette row 0, with additive blending. U runs across the
//! band and V along the path:
//!
//! | Quad | Texels at `P` bottom, `P` top, `Q` bottom, `Q` top |
//! | --- | --- |
//! | Oldest, or the only quad | `(64, 63)`, `(127, 63)`, `(64, 0)`, `(127, 0)` |
//! | Newest | `(64, 0)`, `(127, 0)`, `(64, 63)`, `(127, 63)` |
//! | Other | `(0, 0)`, `(63, 0)`, `(0, 63)`, `(63, 63)` |
//!
//! The end quads use the tapered tip tile, so both ribbon ends fade out. The
//! frame brightness is raw `b = (p * 128) >> 12` with `p = trunc(h * 0x1000 / 30)`
//! while `h < 30`, otherwise `p = trunc(n * 0x1000 / 20)`; the texture multiplies
//! by `min(2b, 255) / 255`.
//!
//! # Sprites
//!
//! Each `DAICHI` sprite starts at the ribbon's newest point plus a random native
//! offset of `-300..=299` on each axis, keeps that position and plays its ten
//! groups once at Q12 scale `0x1000`.

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures, TextureSource},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorRadial, AnchorSlot, AnchorSource, EffectAnchor, EffectOperation,
        ParticleDistribution, ParticleRecipe, PointSelection, QuadTrailBuilder, QuadTrailFrame,
        QuadTrailRecipe, SoundPlacement, SoundRecipe, SpriteRecipe, TextureAssetId, TrailQuad,
        TrailVertex, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use std::{array, sync::Arc};

/// Declares the `DAICHI` sprite bank and the dispatch entry.
pub(crate) static BREATH_OF_THE_EARTH: EffectScript = EffectScript {
    name: "breath-of-the-earth",
    assets: &[
        EffectAsset::Sprite(SpriteSource::new(
            0,
            "ff7/data/battle/daichi.s",
            SpriteTextures::Single("ff7/data/battle/daichi.tex"),
            SpriteFrames::Range { start: 0, end: 10 },
            EffectBlend::Additive,
        )),
        EffectAsset::Texture(TextureSource {
            asset: WIND_TEXTURE,
            texture: "ff7/data/battle/hl_wind.tex",
            // Packed palette 0x7848 >> 6 = 481 selects row 0 above texture origin 481.
            palette: 0,
        }),
    ],
    entries: &EffectScriptEntry::start(&BREATH_OF_THE_EARTH_START),
};

/// Supplies the state cloned at each Breath of the Earth invocation.
static BREATH_OF_THE_EARTH_START: BreathOfTheEarth = BreathOfTheEarth { paths: Vec::new() };

/// Draws the spiral ribbons and sprites at each recipient and reveals its result.
#[derive(Clone)]
struct BreathOfTheEarth {
    /// Ribbon paths: every native path step as a Bevy offset from the captured ground point.
    paths: Vec<WindPath>,
}

/// Starts every recipient branch on the same tick.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(0);

/// Defines the frames that advance each ribbon path.
const PATH_TICKS: u32 = 45;

/// Defines the branch age that reveals the recipient's result.
const REVEAL_AGE: u32 = 15;

/// Defines the ribbon lifetime in battle frames: frame 45 ends the ribbon without drawing.
const RIBBON_FRAMES: u16 = 45;

/// Defines the path slot holding the head of the current frame for sprite births.
const HEAD_SLOT: usize = 4;

/// Lists the signed native start radius and radius step of both ribbons.
const STRIPS: [(i32, i32); 2] = [(3000, -83), (-3000, 83)];

/// Identifies the `HL_WIND` ribbon texture.
const WIND_TEXTURE: TextureAssetId = TextureAssetId(0);

/// Defines the number of path steps: steps 0..=89, two per frame.
const PATH_STEPS: usize = 90;

/// Defines the ribbon half height: native Y `100` converts to 1.0 world units.
const HALF_HEIGHT: f32 = 1.0;

/// Lists the quad texels at the older bottom, older top, newer bottom and newer top corners.
const TEXELS: [[Vec2; 4]; 3] = [
    // The oldest quad, or the only quad, shows the tip tile pointing toward the tail.
    [
        Vec2::new(64.0, 63.0),
        Vec2::new(127.0, 63.0),
        Vec2::new(64.0, 0.0),
        Vec2::new(127.0, 0.0),
    ],
    // The newest quad shows the tip tile pointing toward the head.
    [
        Vec2::new(64.0, 0.0),
        Vec2::new(127.0, 0.0),
        Vec2::new(64.0, 63.0),
        Vec2::new(127.0, 63.0),
    ],
    // Interior quads show the constant glow tile.
    [
        Vec2::new(0.0, 0.0),
        Vec2::new(63.0, 0.0),
        Vec2::new(0.0, 63.0),
        Vec2::new(63.0, 63.0),
    ],
];

/// Stores a ribbon's start point and path steps.
#[derive(Clone, Debug)]
struct WindPath {
    /// World position of the start point: native `(r, 0, 0)` without the captured X/Z.
    start: Vec3,
    /// Offsets of path steps `0..90` from the captured ground point, in Bevy world units.
    steps: Arc<[Vec3]>,
}

/// Builds a ribbon's start point and path steps from its native start radius and step.
fn path(radius: i32, step: i32) -> WindPath {
    // Native (r, 0, 0) at phase zero converts to Bevy (r, 0, 0) * 0.01.
    let start = Vec3::new(radius as f32 * BATTLE_SCALE, 0.0, 0.0);
    let mut radius = radius;
    let mut phase = 0_i32;
    let mut steps = Vec::with_capacity(PATH_STEPS);
    for geometry in 0..PATH_STEPS as i32 {
        // The radius stays at least 510 in magnitude, so the division is always defined.
        phase = (phase + 0x1f400_i32.checked_div(radius).unwrap_or(0)) & 0xfff;
        let height = if geometry < 30 {
            radius += step;
            0
        } else {
            Q12::ratio(geometry - 30, 60).mul(-2000)
        };
        let angle = Angle(phase).radians();
        // Native (r cos p, y, -r sin p) with negated Y and Z, times 0.01.
        steps.push(
            Vec3::new(
                radius as f32 * angle.cos(),
                -(height as f32),
                radius as f32 * angle.sin(),
            ) * BATTLE_SCALE,
        );
    }
    WindPath {
        start,
        steps: steps.into(),
    }
}

/// Draws a ribbon's window of textured quads around the captured ground point.
#[derive(Debug)]
struct WindRibbon {
    /// Birth-computed start point and path steps.
    path: WindPath,
}

impl QuadTrailBuilder for WindRibbon {
    fn build(&self, frame: &QuadTrailFrame, quads: &mut Vec<TrailQuad>) -> Result<bool> {
        let Some(center) = frame.samples.first().and_then(|sample| sample.first()) else {
            return Ok(false);
        };
        let head = 2 * usize::from(frame.age) + 1;
        if head >= PATH_STEPS {
            return Ok(false);
        }
        let count = if head <= 70 {
            (head + 1).min(20)
        } else {
            90 - head
        };
        let progress = if head < 30 {
            Q12::ratio(head as i32, 30).0
        } else {
            Q12::ratio(count as i32, 20).0
        };
        // The packet brightness is (p * 128) >> 12.
        let brightness = color::modulation(Q12(progress).mul(128));
        let color = Vec4::new(brightness, brightness, brightness, 1.0);
        // Point 0 is the start point; point g + 1 is path step g.
        let point = |index: usize| -> Option<Vec3> {
            match index {
                0 => Some(self.path.start),
                _ => self
                    .path
                    .steps
                    .get(index - 1)
                    .map(|offset| center.position + *offset),
            }
        };
        let first = head + 1 - count;
        for quad in 0..count {
            let (Some(older), Some(newer)) = (point(first + quad), point(first + quad + 1)) else {
                continue;
            };
            let texels = if quad == 0 {
                &TEXELS[0]
            } else if quad + 1 == count {
                &TEXELS[1]
            } else {
                &TEXELS[2]
            };
            // Native Y -100 is 1.0 world units above the point; +100 is below it.
            let corners = [
                older + Vec3::Y * HALF_HEIGHT,
                older - Vec3::Y * HALF_HEIGHT,
                newer + Vec3::Y * HALF_HEIGHT,
                newer - Vec3::Y * HALF_HEIGHT,
            ];
            quads.push(TrailQuad(array::from_fn(|corner| TrailVertex {
                position: corners[corner],
                color,
                texel: texels[corner],
            })));
        }
        Ok(true)
    }
}

/// Selects a path captured in a slot of the current recipient branch.
const fn path_anchor(slot: usize) -> EffectAnchor {
    EffectAnchor {
        source: AnchorSource::Path(AnchorSlot(slot)),
        ground: false,
        radial: AnchorRadial::Source,
    }
}

impl EffectBehavior for BreathOfTheEarth {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            self.paths = STRIPS
                .iter()
                .map(|(radius, step)| path(*radius, *step))
                .collect();
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe {
                    sound: 0x1db,
                    placement: SoundPlacement::Recipients,
                }))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(0),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)).ground(),
                })?;
                for path in &self.paths {
                    branch.start(EffectOperation::QuadTrail(QuadTrailRecipe {
                        texture: Some(WIND_TEXTURE),
                        ..QuadTrailRecipe::new(
                            vec![EffectAnchor::saved(0)],
                            1,
                            RIBBON_FRAMES,
                            Arc::new(WindRibbon { path: path.clone() }),
                        )
                    }))?;
                }
            }
            if age < PATH_TICKS {
                for path in &self.paths {
                    // The sprite births after the frame's second step, 2 * age + 1.
                    let Some(point) = path.steps.get(2 * age as usize + 1) else {
                        continue;
                    };
                    // The sprite captures the head of this frame at its birth.
                    branch.start(EffectOperation::CapturePath {
                        slot: AnchorSlot(HEAD_SLOT),
                        origin: EffectAnchor::saved(0),
                        offsets: Arc::new([*point]),
                    })?;
                    branch.start(EffectOperation::ParticleBurst(ParticleRecipe {
                        sprite: SpriteRecipe {
                            anchor: path_anchor(HEAD_SLOT),
                            ..SpriteRecipe::DEFAULT
                        },
                        // Native jitter -300..=299 converts to -3.0..=2.99 world units; Y and Z flip.
                        distribution: ParticleDistribution::Independent {
                            position: VectorSpread::BoxRange {
                                min: Vec3::new(-3.0, -2.99, -2.99),
                                max: Vec3::new(2.99, 3.0, 3.0),
                            },
                            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                        },
                        ..ParticleRecipe::DEFAULT
                    }))?;
                }
            }
            if age == REVEAL_AGE {
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(context.recipients_done(&SPACING, PATH_TICKS)?))
    }
}
