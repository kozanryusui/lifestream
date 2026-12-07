//! Defines Healing Wind's aura, wind ribbons and recipient helices.
//!
//! [`HealingWind`] runs a timeline for the whole invocation. The actor stream
//! owns Aerith's motion; the effect samples her model points and root while the
//! motion runs. Each recipient branch draws its own sprite helix and reveals its
//! result after the last helix birth.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x22` at the acting actor. |
//! | 11..=60 | Draws the aura between the acting actor's model points 12 and 17. |
//! | 11, 15, ..., 87 | Starts a wind ribbon that spirals in around the acting actor; twenty in total. |
//! | 52..=81 | Births a helix sprite at each recipient on each frame; even births use `IYASHI2`, odd births use `IYASHI`. |
//! | 81 | Reveals each recipient's result after its thirtieth helix birth. |
//! | 91 | Ends the effect; ribbons and sprites finish their lifetimes. |
//!
//! # Aura
//!
//! The aura is `aura.rsd` at descriptor multiplier `25`, placed in the camera
//! basis at the midpoint of native local `(0, 0, -150)` in the frames of model
//! points 12 and 17, which it resamples on each frame. Its Q12 scale rises from
//! `0` to `0x800` over ten frames, holds through frame 39 and falls by
//! `0x800 / 10` per frame. The original request carries color control zero
//! without a graphics tint, so the half-alpha material draws its source
//! geometry black.
//!
//! # Wind ribbons
//!
//! Each ribbon starts at birth age `u` after age 11 with a native offset
//! `(x, y, 0)` around the acting actor's position, where
//! `x = A + random(A)`, `A = 1000 + 25u`, and `y = -B - random(B)`,
//! `B = 500 + 6u`. Every frame it records the offset turned by its yaw, then adds
//! a random step of `0x80..=0xbf` (of `0x1000` per turn) to the yaw, removes a
//! quarter of `x` and an eighth of `y`. Native `(x, y, z)` converts to Bevy
//! `(x, -y, -z) * 0.01`.
//!
//! Each ribbon records twenty points. Point `t` is the offset of frame `t`
//! added to the acting actor's position on that frame. After the frame-`t`
//! point, with `a = t + 1`, the ribbon draws its newest `n` points as `n - 1`
//! quads, oldest first: `n = a` up to 8, `n = 8` for `a` in `9..=12` and
//! `n = 20 - a` for `a` in `13..=19`. Frame 19 ends the ribbon.
//!
//! The quad between window points `j` and `j + 1` (`j = 0` is the oldest) has
//! vertical sides of native half-height `20 * (n - j)` and `20 * (n - j - 1)`,
//! so the tail is wide and the head narrow. A quad draws only when the mean
//! native view depth of its corners, shifted right by two, is positive. With
//! `k` quads drawn before it, its raw grey is `16 * k` on the older side and
//! `16 * (k + 1)` on the newer side. The quads are untextured and additive.
//!
//! # Helices
//!
//! Recipient branch birth `i` places a sprite at the recipient's ground position
//! plus native offset `(e, -1000 + 33i, 0)` turned by yaw `y0 + 0x200 * i`, where
//! `e` is the recipient's unscaled extent and `y0` is random. Sprites keep their
//! birth position and play their bank once at Q12 scale `0x1000`.
//!
//! The helix asset bundle stops submitting sprites at age 87, five frames
//! after the last birth, so the last `IYASHI2` and `IYASHI` sprites do not show
//! their final group.

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorSlot, ContinuityKey, EffectAnchor, EffectOperation, FrameHeading, FrameReach,
        FrameRecipe, FrameSlot, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample,
        PointSelection, QuadTrailBuilder, QuadTrailFrame, QuadTrailRecipe, SoundRecipe,
        SpriteAssetId, SpriteChoice, SpritePlayback, SpriteRecipe, TrailQuad, TrailVertex,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::sync::Arc;

/// Declares the aura mesh, both helix sprite banks and the dispatch entry.
pub(crate) static HEALING_WIND: EffectScript = EffectScript {
    name: "healing-wind",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 0x0019 precedes world-unit conversion.
            scale: 25.0,
            // The aura's material blends half transparent. Descriptor
            // flags 0xb1 name additive blending, under which the black aura
            // would not show; which of the two applies is unconfirmed.
            ..MeshSource::new(
                0,
                "ff7/data/battle/aura.rsd",
                MeshBlend::Fixed(EffectBlend::Half),
            )
        }),
        EffectAsset::Sprite(SpriteSource::new(
            1,
            "ff7/data/battle/iyashi.s",
            SpriteTextures::Single("ff7/data/battle/iyashi00.tex"),
            SpriteFrames::Range { start: 0, end: 7 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            2,
            "ff7/data/battle/iyashi2.s",
            SpriteTextures::Single("ff7/data/battle/iyashi01.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&HEALING_WIND_START),
};

/// Supplies the state cloned at each Healing Wind invocation.
static HEALING_WIND_START: HealingWind = HealingWind { yaws: Vec::new() };

/// Plays the aura, wind ribbons and helices, then reveals each result.
#[derive(Clone)]
struct HealingWind {
    /// Random start yaw of each recipient's helix in native units of `0x1000` per turn.
    yaws: Vec<u16>,
}

/// Defines the age that starts the aura and the first ribbon.
const AURA_AGE: u32 = 11;

/// Defines the interval between ribbon births in battle frames.
const RIBBON_INTERVAL: u32 = 4;

/// Defines the number of ribbon births.
const RIBBON_COUNT: u32 = 20;

/// Defines the age of the first helix birth.
const HELIX_AGE: u32 = 52;

/// Defines the number of helix births for each recipient.
const HELIX_COUNT: u32 = 30;

/// Defines the age that ends the effect.
const RETURN_AGE: u32 = 91;

/// Defines the first age on which the helix asset bundle no longer submits sprites.
///
/// The last helix sprite asset access is at age 81; the bundle stays active for
/// five more frames and stops at age 87.
const BUNDLE_END: u32 = 87;

/// Defines the ribbon lifetime: twenty recorded points; frame 19 ends the ribbon.
const RIBBON_TICKS: u16 = 20;

/// Defines the window length that the ribbon holds.
const RIBBON_WINDOW: usize = 8;

/// Defines the native half-height step: 20 native units convert to 0.2 world units.
const HALF_HEIGHT_STEP: f32 = 0.2;

/// Draws a wind ribbon's window of vertical quads around the acting actor.
#[derive(Debug)]
struct WindRibbon {
    /// Birth-computed point offsets from the actor's position, one per frame, in Bevy world units.
    offsets: Vec<Vec3>,
}

impl QuadTrailBuilder for WindRibbon {
    fn build(&self, frame: &QuadTrailFrame, quads: &mut Vec<TrailQuad>) -> Result<bool> {
        let age = usize::from(frame.age) + 1;
        if age >= usize::from(RIBBON_TICKS) {
            return Ok(false);
        }
        let count = if age <= RIBBON_WINDOW {
            age
        } else if age <= 12 {
            RIBBON_WINDOW
        } else {
            20 - age
        };
        let points: Vec<_> = frame
            .samples
            .iter()
            .zip(&self.offsets)
            .filter_map(|(sample, offset)| sample.first().map(|point| point.position + *offset))
            .collect();
        let window = points
            .get(points.len().saturating_sub(count)..)
            .unwrap_or(&[]);
        let section = |index: usize, grey: usize, point: &Vec3| {
            // Native half-height 20 * (n - j); native -Y is up, so the first vertex is the top.
            let half = Vec3::Y * HALF_HEIGHT_STEP * (count - index) as f32;
            // Raw grey 16 * k stays at most 16 * 7 = 112.
            let grey = (16 * grey).min(255) as u8;
            [
                TrailVertex::raw(*point + half, [grey; 3]),
                TrailVertex::raw(*point - half, [grey; 3]),
            ]
        };
        // The grey rises only for quads in front of the camera.
        let mut accepted = 0;
        for (index, pair) in window.windows(2).enumerate() {
            let [older, newer] = pair else {
                continue;
            };
            let from = section(index, accepted, older);
            let to = section(index + 1, accepted + 1, newer);
            if let Some(view) = &frame.view {
                let forward = view.rotation * Vec3::NEG_Z;
                // The mean native view depth of the four corners, truncated and shifted
                // right by two, must stay positive: a world depth of at least 0.04.
                let depth = from
                    .iter()
                    .chain(&to)
                    .map(|vertex| (vertex.position - view.translation).dot(forward))
                    .sum::<f32>()
                    / 4.0
                    / BATTLE_SCALE;
                if (depth.trunc() as i32) >> 2 <= 0 {
                    continue;
                }
            }
            TrailQuad::strip(&from, &to, false, quads);
            accepted += 1;
        }
        Ok(true)
    }
}

/// Defines the number of aura frames.
const AURA_TICKS: u32 = 50;

/// Defines the aura frame at local age `age`, a one-frame clip at the midpoint saved on that frame.
///
/// The clip continues the aura's draw of the previous frame, so it follows the
/// moving midpoint smoothly.
///
/// The Q12 scale is `age * 0x800 / 10` through age 9, `0x800` through age 39
/// and `0x800 - trunc((age - 40) * 0x800 / 10)` after that.
fn aura(age: u32) -> MeshRecipe {
    let scale = match age {
        0..10 => age * 0x800 / 10,
        10..40 => 0x800,
        _ => 0x800 - (age - 40) * 0x800 / 10,
    };
    MeshRecipe {
        mesh: MeshAssetId(0),
        anchor: EffectAnchor::between(0, 1, 0.5),
        motion: Some(MeshMotion::Camera),
        animation: MeshAnimation::Samples(Arc::from([MeshSample {
            // Color control zero without a tint replaces the source color with black.
            display_mix: Vec4::new(0.0, 0.0, 0.0, 1.0),
            ..MeshSample::scaled(Q12(scale as i32).to_f32())
        }])),
        continuity: Some(ContinuityKey(0)),
        ..MeshRecipe::DEFAULT
    }
}

impl HealingWind {
    /// Builds a ribbon with random native radii, yaw and yaw step for birth age `u` after age 11.
    fn ribbon(context: &mut EffectContext, u: i32) -> EffectOperation {
        let radius = 1000 + 25 * u;
        let height = 500 + 6 * u;
        let mut x = radius + context.random.random_range(0..radius);
        let mut y = -height - context.random.random_range(0..height);
        let mut yaw = context.random.random_range(0..0x1000_i32);
        let step = 0x80 + context.random.random_range(0..0x40_i32);
        let offsets = (0..RIBBON_TICKS)
            .map(|_| {
                let angle = Angle(yaw).radians();
                // Native yaw turns (x, y, 0) to (x cos, y, -x sin); Bevy negates Y and Z.
                let offset = Vec3::new(x as f32 * angle.cos(), -(y as f32), x as f32 * angle.sin())
                    * BATTLE_SCALE;
                yaw = (yaw + step) & 0xfff;
                // Arithmetic shifts reproduce the integer decay of both radii.
                x -= x >> 2;
                y -= y >> 3;
                offset
            })
            .collect::<Vec<_>>();
        EffectOperation::QuadTrail(QuadTrailRecipe::new(
            // The original adds the acting actor's position on each frame.
            vec![EffectAnchor::source(PointSelection::Placement)],
            RIBBON_TICKS,
            RIBBON_TICKS,
            Arc::new(WindRibbon { offsets }),
        ))
    }
}

impl EffectBehavior for HealingWind {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::at(
                    0x22,
                    EffectAnchor::source(PointSelection::Index(0)),
                )))?;
        }
        // The aura resamples both points on every frame and draws once at their midpoint.
        if (AURA_AGE..AURA_AGE + AURA_TICKS).contains(&age) {
            let mut effect = context.branch(None, 0);
            for (slot, point) in [(0, 12), (1, 17)] {
                effect.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(slot),
                    // Native local (0, 0, -150) is (0, 0, 1.5) in the Bevy-converted joint frame.
                    anchor: EffectAnchor::source_local(
                        PointSelection::Index(point),
                        Vec3::new(0.0, 0.0, 1.5),
                    ),
                })?;
            }
            effect.start(EffectOperation::Mesh(aura(age - AURA_AGE)))?;
        }
        let ribbon = age.wrapping_sub(AURA_AGE);
        if age >= AURA_AGE
            && ribbon.is_multiple_of(RIBBON_INTERVAL)
            && ribbon / RIBBON_INTERVAL < RIBBON_COUNT
        {
            // Ribbon ages stay below 100, so the conversion is exact.
            let operation = Self::ribbon(context, ribbon as i32);
            context.branch(None, 0).start(operation)?;
        }
        if age == HELIX_AGE {
            self.yaws = (0..context.recipients)
                .map(|_| context.random.random_range(0..0x1000_u16))
                .collect();
        }
        let birth = age.wrapping_sub(HELIX_AGE);
        if age >= HELIX_AGE && birth < HELIX_COUNT {
            for (recipient, yaw) in self.yaws.iter().enumerate() {
                // Each birth turns the helix by 0x200 of 0x1000 per turn.
                let yaw = (u32::from(*yaw) + 0x200 * birth) & 0xfff;
                let angle = yaw as f32 * Angle::RADIANS_PER_UNIT;
                // Native height -1000 rises by 33 per birth; Bevy negates Y and scales by 0.01.
                let height = (1000.0 - 33.0 * birth as f32) * BATTLE_SCALE;
                let mut branch = context.branch(Some(recipient), birth);
                branch.start(EffectOperation::CaptureFrame(FrameRecipe {
                    slot: FrameSlot(0),
                    origin: EffectAnchor::recipient(PointSelection::Index(0)).ground(),
                    axes: Vec3::ONE,
                    // Native yaw turns local X to (cos, 0, -sin); Bevy negates Z.
                    heading: FrameHeading::Direction(Vec3::new(angle.cos(), 0.0, angle.sin())),
                    offset: Vec3::new(0.0, height, 0.0),
                    // The helix radius is the recipient's unscaled extent.
                    reach: Some(FrameReach {
                        padding: 0.0,
                        limit: f32::MAX,
                    }),
                    floor: false,
                }))?;
                // IYASHI2 holds eight groups and IYASHI seven. The asset bundle stops
                // submitting at age 87, so groups that would draw from then on stay hidden.
                let (bank, groups) = if birth.is_multiple_of(2) {
                    (2, 8)
                } else {
                    (1, 7)
                };
                let shown = BUNDLE_END.saturating_sub(age).min(groups);
                branch.start(EffectOperation::Sprite(SpriteRecipe {
                    anchor: EffectAnchor::frame(0, Vec3::ZERO),
                    assets: SpriteChoice::Fixed(SpriteAssetId(bank)),
                    playback: if shown < groups {
                        SpritePlayback::Cycle {
                            ticks: shown as u16,
                        }
                    } else {
                        SpritePlayback::Bank
                    },
                    ..SpriteRecipe::DEFAULT
                }))?;
                if birth == HELIX_COUNT - 1 {
                    branch.start(EffectOperation::RevealRecipient)?;
                }
            }
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
