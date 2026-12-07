//! Defines Bloodfest's ten strikes, Yuffie's strike placement and her trails.
//!
//! [`Bloodfest`] runs a timeline for the whole invocation. Each strike places
//! the acting actor beside the recipient of its result occurrence, draws a trail
//! behind her and later reveals the occurrence with a blood splash. The arena
//! turns dark red during the strikes. The actor stream owns Yuffie's motion and
//! her return to the formation at age 128.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Mixes the arena toward raw RGB `(64, 0, 0)` over ten frames. |
//! | [`STRIKES`] launch | Places the acting actor beside occurrence `n`'s recipient and starts her trail on the next frame. |
//! | [`STRIKES`] result | Reveals occurrence `n`, births a `CHI_1` splash at its recipient and plays sounds `345` and `322` at the acting actor. |
//! | 130 | Returns the arena to its colors over ten frames and ends the effect. |
//!
//! # Placement
//!
//! A strike places the acting actor at native distance `extent + 1500` from the
//! recipient's ground position, where `extent` is the recipient's extent, at a
//! random yaw `a`: native offset `(sin a, 0, cos a)` converts to Bevy
//! `(sin a, 0, -cos a)`. She faces the recipient. Each placement holds until the
//! next launch; the last one holds until age 128, when the actor stream returns
//! her to the formation.
//!
//! # Trail
//!
//! The trail samples the acting actor's attachment point 6 and native local
//! offset `(0, 0, -200)` in that point's frame from the frame after a launch
//! until the frame before the next launch; the last strike samples through age 112.
//! Each sample adds a section; from the third sample on, a section a quarter of
//! the way from the previous sample comes first. A section draws for five
//! frames: its raw RGB starts at packed `0x208020`, lanes `(32, 128, 32)`, and
//! loses a quarter of each lane per frame, and its first edge moves an eighth
//! of the way toward the offset edge per frame. Quads join consecutive live
//! sections; they are untextured, Gouraud and additive.
//!
//! # Splash
//!
//! The splash plays the eight `CHI_1` groups once at Q12 scale `0x2000` without
//! a camera-ray offset.
//!
//! # Differences from the original
//!
//! - The original also samples on the next launch frame, before that launch
//!   moves the acting actor. The placement of the next launch is visible to
//!   that sample in Lifestream, so the trail stops one sample earlier instead
//!   of joining both placements.
//! - The original keeps the trail sections in a shared pool. When a section
//!   reuses an earlier slot, its quad joins a successor that already faded one
//!   step; Lifestream draws every quad from the sections' states on that frame.
//! - The original plays both sounds as a sound group panned at the placed actor.

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::color;
use lifestream_fixed::Angle;

use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, FrameHeading, FrameReach,
        FrameRecipe, FrameSlot, PointSelection, QuadTrailBuilder, QuadTrailFrame, QuadTrailRecipe,
        ScalarCurve, SoundRecipe, SoundVoice, SpriteAssetId, SpriteChoice, SpriteRecipe,
        SpriteScale, StageCoincident, StageFollow, StageHinge, StageOrigin, StagePhase,
        StageRecipe, StageSelection, TrailQuad, TrailVertex,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, f32::consts::PI, slice, sync::Arc};

/// Declares the splash bank and the dispatch entry.
pub(crate) static BLOODFEST: EffectScript = EffectScript {
    name: "bloodfest",
    assets: &[EffectAsset::Sprite(SpriteSource::new(
        0,
        "ff7/data/battle/limit2/matsuri/chi_1.s",
        SpriteTextures::Single("ff7/data/battle/chi.tex"),
        SpriteFrames::Range { start: 0, end: 8 },
        EffectBlend::Additive,
    ))],
    entries: &EffectScriptEntry::start(&Bloodfest),
};

/// Places the acting actor for each strike and reveals each result occurrence.
///
/// Action bindings must supply one result occurrence for each strike.
#[derive(Clone, Copy)]
struct Bloodfest;

/// Times a strike in battle frames from the effect start.
pub(super) struct Strike {
    /// Age that places the acting actor.
    pub launch: u32,
    /// Age of the following launch; the last strike uses the unused next launch.
    pub next: u32,
    /// Age that reveals the strike's result occurrence.
    pub result: u32,
}

/// Lists the strike ages; the result age is one frame before the hit endpoint.
pub(super) const STRIKES: [Strike; 15] = [
    strike(20, 24, 21),
    strike(24, 31, 26),
    strike(31, 39, 35),
    strike(39, 47, 42),
    strike(47, 57, 53),
    strike(57, 64, 59),
    strike(64, 80, 70),
    strike(80, 88, 84),
    strike(88, 96, 92),
    strike(96, 113, 104),
    strike(113, 120, 115),
    strike(120, 136, 126),
    strike(136, 144, 140),
    strike(144, 152, 148),
    strike(152, 169, 160),
];

/// Builds a strike from its launch, next launch and result ages.
const fn strike(launch: u32, next: u32, result: u32) -> Strike {
    Strike {
        launch,
        next,
        result,
    }
}

/// Defines the number of Bloodfest strikes.
const STRIKE_COUNT: usize = 10;

/// Defines the age at which the actor stream returns the acting actor to the formation.
const FORMATION_AGE: u32 = 128;

/// Defines the age that ends the effect and starts the arena's return.
const RETURN_AGE: u32 = 130;

/// Defines the dark red arena tint: raw RGB `(64, 0, 0)`.
const TINT: Vec3 = color::flat_rgb(IVec3::new(64, 0, 0));

/// Returns the arena tint weight for a frame: stage fade `0x1000` over ten frames, then back from `end`.
pub(super) fn tint(age: u32, end: u32) -> f32 {
    if age < end {
        ((age + 1) as f32 / 10.0).min(1.0)
    } else {
        (1.0 - (age + 1 - end) as f32 / 10.0).max(0.0)
    }
}

/// Places the acting actor beside occurrence `index`'s recipient for `ticks` battle frames, at most 32.
///
/// The frame faces away from the recipient along a random native yaw; the
/// half turn makes the actor face the recipient.
pub(super) fn place(context: &mut EffectContext, index: usize, ticks: u16) -> Result<()> {
    let yaw = context.random.random_range(0..0x1000_u16) as f32 * Angle::RADIANS_PER_UNIT;
    let mut branch = context.branch(Some(index), 0);
    branch.start(EffectOperation::CaptureFrame(FrameRecipe {
        slot: FrameSlot(0),
        origin: EffectAnchor::recipient(PointSelection::Index(0)).ground(),
        axes: Vec3::ONE,
        // Native (sin a, 0, cos a) converts to Bevy (sin a, 0, -cos a).
        heading: FrameHeading::Direction(Vec3::new(yaw.sin(), 0.0, -yaw.cos())),
        offset: Vec3::ZERO,
        // Native distance extent + 1500 converts to extent + 15 world units.
        reach: Some(FrameReach {
            padding: 15.0,
            limit: f32::MAX,
        }),
        floor: false,
    }))?;
    branch.start(EffectOperation::StageActors(StageRecipe {
        selection: StageSelection::Source,
        coincident: StageCoincident::Exclude,
        follow: StageFollow::Off,
        anchor: EffectAnchor::frame(0, Vec3::ZERO),
        origin: StageOrigin::Anchor,
        rotation: Quat::from_rotation_y(PI),
        hinge: StageHinge::DEFAULT,
        phases: Cow::Borrowed(slice::from_ref(
            HOLDS
                .get(usize::from(ticks))
                .context("strike placement exceeds the hold table")?,
        )),
    }))
}

/// Defines the longest strike placement in battle frames.
const MAX_HOLD: usize = 32;

/// Lists placement holds indexed by their duration in battle frames; index zero holds one frame.
static HOLDS: [StagePhase; MAX_HOLD + 1] = holds();

/// Builds the placement hold list.
const fn holds() -> [StagePhase; MAX_HOLD + 1] {
    let mut holds = [const { hold(1) }; MAX_HOLD + 1];
    let mut ticks = 1;
    while ticks <= MAX_HOLD {
        holds[ticks] = hold(ticks as u16);
        ticks += 1;
    }
    holds
}

/// Builds a placement hold without hinge rotation or slide.
const fn hold(ticks: u16) -> StagePhase {
    StagePhase {
        ticks,
        angle: ScalarCurve::ZERO,
        slide: ScalarCurve::ZERO,
        ..StagePhase::HOLD
    }
}

/// Defines the trail's raw RGB on its first frame: packed `0x208020` holds lanes 32, 128 and 32.
const TRAIL_COLOR: [u8; 3] = [32, 128, 32];

/// Defines the frames that a trail section draws after its birth frame.
const SECTION_FRAMES: u16 = 4;

/// Draws the strike trail from two sampled edges.
#[derive(Debug)]
struct StrikeTrail;

/// Stores a trail section's birth frame and birth edges.
struct StrikeSection {
    /// Trail frame on which the section starts.
    birth: u16,
    /// Edge that contracts toward the offset edge, in Bevy world units.
    inner: Vec3,
    /// Offset edge, in Bevy world units.
    outer: Vec3,
}

impl StrikeSection {
    /// Returns the section's two vertices after `steps` frames of fading and contraction.
    fn vertices(&self, steps: u16) -> [TrailVertex; 2] {
        // Each frame subtracts a quarter of each lane and moves the inner edge an eighth toward the outer edge.
        let rgb = TRAIL_COLOR
            .map(|lane| lane.saturating_sub((lane / 4).saturating_mul(steps.min(4) as u8)));
        let inner = self.outer + (self.inner - self.outer) * 0.875_f32.powi(i32::from(steps));
        [
            TrailVertex::raw(inner, rgb),
            TrailVertex::raw(self.outer, rgb),
        ]
    }
}

impl QuadTrailBuilder for StrikeTrail {
    fn build(&self, frame: &QuadTrailFrame, quads: &mut Vec<TrailQuad>) -> Result<bool> {
        let mut sections = Vec::new();
        let mut last: Option<[Vec3; 2]> = None;
        for (birth, sample) in frame.samples.iter().enumerate() {
            let [inner, outer, ..] = sample.as_slice() else {
                return Ok(false);
            };
            let birth = birth as u16;
            let current = [inner.position, outer.position];
            // From the third sample on, a section a quarter of the way from the previous sample comes first.
            if let (Some(previous), true) = (&last, birth > 1) {
                sections.push(StrikeSection {
                    birth,
                    inner: previous[0] + (current[0] - previous[0]) * 0.25,
                    outer: previous[1] + (current[1] - previous[1]) * 0.25,
                });
            }
            sections.push(StrikeSection {
                birth,
                inner: current[0],
                outer: current[1],
            });
            last = Some(current);
        }
        let alive =
            |section: &StrikeSection| frame.age.saturating_sub(section.birth) <= SECTION_FRAMES;
        for pair in sections.windows(2) {
            let [older, newer] = pair else {
                continue;
            };
            if !alive(older) || !alive(newer) {
                continue;
            }
            let from = older.vertices(frame.age - older.birth);
            let to = newer.vertices(frame.age - newer.birth);
            quads.push(TrailQuad([
                from[0].clone(),
                from[1].clone(),
                to[0].clone(),
                to[1].clone(),
            ]));
        }
        Ok(true)
    }
}

/// Starts the acting actor's trail, which samples `samples` battle frames.
pub(super) fn trail(context: &mut EffectContext, samples: u16) -> Result<()> {
    let point = PointSelection::Attachment(6);
    edge_trail(
        context,
        [
            EffectAnchor::source(point.clone()),
            // Native local (0, 0, -200) is (0, 0, 2) in the Bevy-converted joint frame.
            EffectAnchor::source_local(point, Vec3::new(0.0, 0.0, 2.0)),
        ],
        samples,
    )
}

/// Starts a strike trail between two sampled edges, which samples `samples` battle frames.
///
/// The second edge is the offset edge toward which the first edge contracts.
/// The sections draw with the strike trail's color steps and contraction.
pub(crate) fn edge_trail(
    context: &mut EffectContext,
    edges: [EffectAnchor; 2],
    samples: u16,
) -> Result<()> {
    context
        .branch(None, 0)
        .start(EffectOperation::QuadTrail(QuadTrailRecipe::new(
            edges.into(),
            samples,
            samples + SECTION_FRAMES,
            Arc::new(StrikeTrail),
        )))
}

/// Builds a splash sprite at the recipient's attachment point with a Q12 scale.
pub(super) fn splash(asset: SpriteChoice<SpriteAssetId>, scale: f32) -> SpriteRecipe {
    SpriteRecipe {
        assets: asset,
        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)).unshifted(),
        scale: SpriteScale::uniform(scale / 4096.0),
        ..SpriteRecipe::DEFAULT
    }
}

/// Plays the strike sound group at the acting actor.
pub(super) fn strike_sounds(context: &mut EffectContext, sounds: [u16; 2]) -> Result<()> {
    let mut effect = context.branch(None, 0);
    for sound in sounds {
        effect.start(EffectOperation::Sound {
            voice: SoundVoice::Group,
            recipe: SoundRecipe::at(sound, EffectAnchor::source(PointSelection::Attachment(0))),
        })?;
    }
    Ok(())
}

impl EffectBehavior for Bloodfest {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            context.branch(None, 0).start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(
                        (0..RETURN_AGE + 10)
                            .map(|age| tint(age, RETURN_AGE))
                            .collect(),
                    ),
                    color: TINT,
                },
                target: ArenaTarget::Mix,
            })?;
        }
        for (index, strike) in STRIKES.iter().take(STRIKE_COUNT).enumerate() {
            if index >= context.recipients {
                break;
            }
            let last = index + 1 == STRIKE_COUNT;
            if age == strike.launch {
                let until = if last { FORMATION_AGE } else { strike.next };
                // Strike gaps stay below 40 frames, so the conversion is exact.
                place(context, index, (until - strike.launch) as u16)?;
            }
            // The trail samples from the frame after the launch until the frame before the next launch.
            if age == strike.launch + 1 {
                trail(context, (strike.next - strike.launch - 1) as u16)?;
            }
            if age == strike.result {
                let mut branch = context.branch(Some(index), 0);
                branch.start(EffectOperation::RevealRecipient)?;
                branch.start(EffectOperation::Sprite(splash(
                    SpriteChoice::Fixed(SpriteAssetId(0)),
                    // Native Q12 scale 0x2000.
                    8192.0,
                )))?;
                strike_sounds(context, [345, 322])?;
            }
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
