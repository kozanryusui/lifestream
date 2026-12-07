//! Defines Biora, which the matching item shares.
//!
//! [`Biora`] runs a branch per result recipient; branches start four frames
//! apart. A branch saves the recipient's first attachment and draws four
//! wobbling camera-facing bubbles, small bubble bursts and rising smoke around it.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Saves the point; plays sound `0x5a` at the stereo center. |
//! | 0, 2, 4, 6 | Starts bubble variant `age / 2` within native XYZ `[-800, 799]` of the point for 30 frames. |
//! | 0, 2, .., 18 | Starts a `BUBBLE_B` burst within native XYZ `[-600, 599]` of the point at a random Q12 scale `0x1000..=0x1fff`. |
//! | 0, 4, .., 16 | Starts rising smoke within native X/Z `[-1000, 999]` of the point on the ground; it rises `50..=99` native units per age. |
//! | 20 | Reveals the recipient's result. |
//! | 36 | Ends the branch after the last bubble and smoke draw on age 35. |
//!
//! # Bubble size
//!
//! A bubble of variant `v` at age `a` has the native camera-space X and Y scales
//! `0x1000 + (sin((a + 3 v) * f) * 0x50 >> 12)` with `f = 0x111` for X and
//! `0x199` for Y. They grow by `a / 5` over ages 0..=4 and shrink by
//! `(30 - a) / 5` over ages 25..=29. The Z scale stays `0x1000`.

use super::{
    bio::{smoke, SMOKE_GROUPS},
    bubble::bubble,
};
use crate::native::world;

use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorRadial, AnchorSlot, AnchorSource, EffectAnchor, EffectOperation, MeshAnimation,
        MeshAssetId, MeshMotion, MeshRecipe, MeshSample, ParticleDistribution, ParticleRecipe,
        PointSelection, SoundRecipe, SpriteAssetId, SpriteChoice, SpriteRecipe, SpriteScale,
        VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::sync::Arc;

const BUBBLE_SOUND: u16 = 0x5a;

/// Declares the burst and smoke sprite banks, the four bubbles and the dispatch entry.
pub(crate) static BIORA: EffectScript = EffectScript {
    name: "bio2",
    assets: &[
        EffectAsset::Sprite(SpriteSource::new(
            BURST.0,
            "ff7/data/battle/bubble_b.s",
            SpriteTextures::Single("ff7/data/battle/biora01.tex"),
            SpriteFrames::Range { start: 0, end: 6 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            SMOKE.0,
            "ff7/data/battle/magic/bio2/bio_a.s",
            SpriteTextures::Single("ff7/data/battle/biora02.tex"),
            SpriteFrames::Indices(&SMOKE_GROUPS),
            EffectBlend::Additive,
        )),
        bubble(0, 0, "ff7/data/battle/biora00.tex"),
        bubble(1, 1, "ff7/data/battle/biora00.tex"),
        bubble(2, 2, "ff7/data/battle/biora01.tex"),
        bubble(3, 3, "ff7/data/battle/biora02.tex"),
    ],
    entries: &EffectScriptEntry::start(&Biora),
};

/// Plays the bubbles, bursts and smoke at each recipient and reveals its result at branch age 20.
#[derive(Clone, Copy)]
struct Biora;

/// Defines the burst sprite bank.
const BURST: SpriteAssetId = SpriteAssetId(0);

/// Defines the smoke sprite bank.
const SMOKE: SpriteAssetId = SpriteAssetId(1);

/// Starts each recipient branch four frames after the previous one.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Identifies the saved recipient point; bubble `v` places its path in slot `1 + v`.
const POINT: usize = 0;

/// Defines the bubble display duration in battle frames: they draw ages 0..=29.
const BUBBLE_TICKS: i32 = 30;

/// Defines the branch age that reveals the recipient's result.
const REVEAL: u32 = 20;

/// Defines the branch age at which the last bubble and smoke have drawn their last frame.
const DURATION: u32 = 36;

/// Returns a bubble's envelope-scaled Q12 value on `age`.
///
/// The value grows by `age / 5` over ages 0..=4 and shrinks by `(ticks - age) / 5`
/// over the last five ages of `ticks`.
pub(super) fn envelope(value: i32, age: i32, ticks: i32) -> i32 {
    if age < 5 {
        value * age / 5
    } else if age >= ticks - 5 {
        value * (ticks - age) / 5
    } else {
        value
    }
}

/// Builds the camera-facing bubble of `variant` along the path in its slot.
fn bubble_clip(variant: i32) -> EffectOperation {
    let samples = (0..BUBBLE_TICKS)
        .map(|age| {
            let phase = age + variant * 3;
            let x = envelope(
                0x1000 + Trig::F32RoundMasked.sin(Angle(phase * 0x111)).mul(0x50),
                age,
                BUBBLE_TICKS,
            );
            let y = envelope(
                0x1000 + Trig::F32RoundMasked.sin(Angle(phase * 0x199)).mul(0x50),
                age,
                BUBBLE_TICKS,
            );
            MeshSample {
                transform: Transform::from_scale(Vec3::new(Q12(x).to_f32(), Q12(y).to_f32(), 1.0)),
                shape: age as f32,
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(variant as usize),
        anchor: EffectAnchor {
            source: AnchorSource::Path(AnchorSlot(1 + variant as usize)),
            ground: false,
            radial: AnchorRadial::Fixed { distance: 0.0 },
        },
        animation: MeshAnimation::Samples(samples.into()),
        motion: Some(MeshMotion::Camera),
        ..MeshRecipe::DEFAULT
    })
}

impl EffectBehavior for Biora {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let mut operations = Vec::new();
            if age == 0 {
                operations.push(EffectOperation::sound(SoundRecipe::center(BUBBLE_SOUND)));
                operations.push(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(POINT),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                });
            }
            if age <= 6 && age % 2 == 0 {
                let variant = (age / 2) as i32;
                let random = &mut context.random;
                let offset = IVec3::new(
                    random.random_range(-800..800),
                    random.random_range(-800..800),
                    random.random_range(-800..800),
                );
                operations.push(EffectOperation::CapturePath {
                    slot: AnchorSlot(1 + variant as usize),
                    origin: EffectAnchor::saved(POINT),
                    offsets: Arc::from(vec![world(offset); BUBBLE_TICKS as usize]),
                });
                operations.push(bubble_clip(variant));
            }
            if age <= 18 && age % 2 == 0 {
                // Native [-600, 599] converts to world axes (x, -y, -z) at scale 0.01.
                let near = 600.0 * BATTLE_SCALE;
                let far = 599.0 * BATTLE_SCALE;
                operations.push(EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        assets: SpriteChoice::Fixed(BURST),
                        anchor: EffectAnchor::saved(POINT).unshifted(),
                        scale: SpriteScale::UniformRange {
                            min: 1.0,
                            max: Q12(8191).to_f32(),
                        },
                        ..SpriteRecipe::DEFAULT
                    },
                    distribution: ParticleDistribution::Independent {
                        position: VectorSpread::BoxRange {
                            min: Vec3::new(-near, -far, -far),
                            max: Vec3::new(far, near, near),
                        },
                        velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                    },
                    ..ParticleRecipe::DEFAULT
                }));
            }
            if age <= 16 && age % 4 == 0 {
                operations.push(smoke(
                    context,
                    SMOKE,
                    POINT,
                    1000,
                    50..100,
                    0x1000..0x1500,
                    0x1000,
                ));
            }
            let mut branch = context.branch(Some(recipient), 0);
            branch.start_all(operations)?;
            if age == REVEAL {
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(context.recipients_done(&SPACING, DURATION)?))
    }
}
