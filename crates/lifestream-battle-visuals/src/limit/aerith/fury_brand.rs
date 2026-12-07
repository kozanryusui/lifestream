//! Defines Fury Brand's lightning flashes, rising sparks and brand rings.
//!
//! [`FuryBrand`] runs a branch for each result recipient, all starting together,
//! and an invocation-wide sound and overlay timeline. Each branch captures the
//! recipient's attachment point; its visuals stand on the ground below it.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Captures each recipient's attachment point. |
//! | 55 | Plays sound `0x13a` at the recipients' center, raises the white screen overlay in one frame and plays `THUNDER` group 0 rolled by `-0x100`. |
//! | 57 | Raises the overlay and plays `THUNDER` group 0 rolled by `+0x100`. |
//! | 59 | Raises the overlay and plays `THUNDER` group 1 without roll. |
//! | 56, 58, 60 | Fades the overlay in one frame. |
//! | 65..=69 | Births three rising `DENGEKI1` or `DENGEKI2` sparks at each recipient. |
//! | 75 | Plays sound `0x174` at the recipients' center, starts the ground ring and the first two slices. |
//! | 75..=89 | Births two `IKARI2` slices at each recipient on each frame. |
//! | 85 | Reveals each recipient's result. |
//! | 96 | Ends the effect after the last slice. |
//!
//! Rolls use `0x1000` per turn; the camera-plane roll negates the native sign
//! because Bevy negates the view Y axis. Native `(x, y, z)` converts to Bevy
//! `(x, -y, -z) * 0.01`; native units per battle frame convert to particle
//! velocity by `0.01 * 30`, since particle motion advances `1/30` of the
//! velocity per battle frame.
//!
//! # Visuals
//!
//! | Visual | Placement | Clock |
//! | --- | --- | --- |
//! | `THUNDER` | Ground below the point, moved toward the camera by the recipient's extent, Q12 scale `0x3000`. | Ten frames; raw RGB `128` for five frames, then `128 - (age - 5) * 128 / 5`. |
//! | Sparks | Ground point plus native `(400 sin a, -random(1000), 400 cos a)`, Q12 scale `0x1800`. | Eight groups; rise by `50 + random(50)` native units per frame. |
//! | Slices | Ground point at native Y `-(0x1000 - cos t) * 500 / 0x1000` with Q12 scale `sin t * 0x300 / 0x1000`, where `t = j * 0x800 / 30` for slice `j`. | Eight frames; brightness falls by `1/8` per frame. |
//! | Ring | Ground point, Q12 scale `age * 0x1000 / 15`. | Fifteen frames; brightness falls by `1/10` per frame after age 5. |
//!
//! The original requests darken slice and ring meshes through a color control
//! byte with a black tint; Lifestream mixes their display color toward black by
//! the same fraction. The original overlay is a single shared task that each
//! recipient restarts; Lifestream raises it once per step for all recipients.

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_fixed::Angle;

use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId, MeshKeyframe,
        MeshRecipe, MeshSample, OverlayRamp, ParticleDistribution, ParticleRecipe, PointSelection,
        SoundPlacement, SoundRecipe, SpriteAngle, SpriteAssetId, SpriteChoice, SpriteColor,
        SpritePlayback, SpriteRecipe, SpriteRotation, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};
use lifestream_battle::authoring::{color, BATTLE_RATE, BATTLE_SCALE};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, num::NonZeroU8, sync::Arc};

/// Declares the ring and slice meshes, the lightning and spark banks and the dispatch entry.
pub(crate) static FURY_BRAND: EffectScript = EffectScript {
    name: "fury-brand",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 200 precedes world-unit conversion.
            scale: 200.0,
            ..MeshSource::new(
                0,
                "ff7/data/battle/ikari1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                1,
                "ff7/data/battle/ikari2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Sprite(SpriteSource::new(
            2,
            "ff7/data/battle/thunder.s",
            SpriteTextures::Single("ff7/data/battle/plazma.tex"),
            SpriteFrames::Range { start: 0, end: 2 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            3,
            "ff7/data/battle/dengeki1.s",
            SpriteTextures::Single("ff7/data/battle/plazma.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            4,
            "ff7/data/battle/dengeki2.s",
            SpriteTextures::Single("ff7/data/battle/plazma.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&FuryBrand),
};

/// Flashes lightning at each recipient, raises sparks and brands the ground.
#[derive(Clone, Copy)]
struct FuryBrand;

/// Starts every recipient branch on the same tick.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(0);

/// Lists the lightning ages with their source group and native roll in units of `0x1000` per turn.
const FLASHES: [(u32, usize, i32); 3] = [(55, 0, -0x100), (57, 0, 0x100), (59, 1, 0)];

/// Defines the first and last ages that birth sparks.
const SPARK_AGES: (u32, u32) = (65, 69);

/// Defines the age that starts the ring, the slices and the second sound.
const BRAND_AGE: u32 = 75;

/// Defines the number of slice emission frames.
const SLICE_TICKS: u32 = 15;

/// Defines the branch age that reveals the recipient's result.
const REVEAL_AGE: u32 = 85;

/// Defines the branch age after the last slice's final frame.
const BRANCH_TICKS: u32 = 97;

/// Defines the slice lifetime in battle frames.
const SLICE_LIFETIME: u16 = 8;

/// Lists the spark banks chosen at random.
const SPARK_BANKS: [SpriteAssetId; 2] = [SpriteAssetId(3), SpriteAssetId(4)];

/// Builds a ring sample: Q12 scale `age * 0x1000 / 15`, darkened by `(age - 5) / 10` after age 5.
const fn ring(tick: u16, scale: f32, dark: f32) -> MeshKeyframe {
    MeshKeyframe {
        tick,
        sample: MeshSample {
            display_mix: Vec4::new(0.0, 0.0, 0.0, dark),
            ..MeshSample::scaled(scale)
        },
    }
}

/// Defines the ground ring: scale rises linearly while brightness holds, then falls over ten frames.
const RING: MeshRecipe = MeshRecipe {
    mesh: MeshAssetId(0),
    anchor: EffectAnchor::saved(0).ground(),
    animation: MeshAnimation::Keyframes {
        ticks: 15,
        frames: Cow::Borrowed(&[
            ring(0, 0.0, 0.0),
            ring(5, 5.0 / 15.0, 0.0),
            ring(14, 14.0 / 15.0, 0.9),
        ]),
    },
    ..MeshRecipe::DEFAULT
};

impl FuryBrand {
    /// Builds a lightning sprite at the ground below the captured point.
    fn flash(group: usize, roll: i32) -> EffectOperation {
        EffectOperation::Sprite(SpriteRecipe {
            assets: SpriteChoice::Fixed(SpriteAssetId(2)),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(group),
                ticks: 10,
            },
            // Raw RGB 128 holds through age 4, then falls by 128 / 5 per frame to 25.6 at age 9.
            color: SpriteColor::Fade {
                from: Vec4::ONE,
                to: Vec4::new(0.2, 0.2, 0.2, 1.0),
                start: 5,
                end: 9,
            },
            // The saved point keeps the recipient's extent as its camera-ray offset.
            anchor: EffectAnchor::saved(0).ground(),
            // Native Q12 scale 0x3000 is 3.0.
            scale: SpriteScale::uniform(3.0),
            rotation: SpriteRotation {
                phase: SpriteAngle::Fixed {
                    angle: -Angle(roll).radians(),
                },
                speed: 0.0,
            },
            ..SpriteRecipe::DEFAULT
        })
    }

    /// Builds a rising spark with random bank, angle, height and speed.
    fn spark(context: &mut EffectContext) -> EffectOperation {
        let angle = context.random.random_range(0..0x1000) as f32 * Angle::RADIANS_PER_UNIT;
        let height = context.random.random_range(0..1000) as f32;
        let speed = 50.0 + context.random.random_range(0..50) as f32;
        EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                assets: SpriteChoice::Random(&SPARK_BANKS),
                anchor: EffectAnchor::saved(0).ground().unshifted(),
                // Native Q12 scale 0x1800 is 1.5.
                scale: SpriteScale::uniform(1.5),
                ..SpriteRecipe::DEFAULT
            },
            distribution: ParticleDistribution::Independent {
                // Native (400 sin a, -height, 400 cos a) with negated Y and Z, times 0.01.
                position: VectorSpread::Fixed {
                    value: Vec3::new(4.0 * angle.sin(), height * BATTLE_SCALE, -4.0 * angle.cos()),
                },
                // Native upward speed per battle frame converts by 0.01 * 30.
                velocity: VectorSpread::Fixed {
                    value: Vec3::new(0.0, speed * BATTLE_SCALE * BATTLE_RATE, 0.0),
                },
            },
            ..ParticleRecipe::DEFAULT
        })
    }

    /// Builds slice `j` of the brand cone.
    fn slice(j: u32) -> EffectOperation {
        // t = j * 0x800 / 30 in units of 0x1000 per turn.
        let angle = (j * 0x800 / 30) as f32 * Angle::RADIANS_PER_UNIT;
        // Native Y -(1 - cos t) * 500 is up; Bevy negates Y and scales by 0.01.
        let height = (1.0 - angle.cos()) * 5.0;
        // Native Q12 scale sin t * 0x300 is sin t * 0.1875.
        let scale = angle.sin() * 0.1875;
        let samples = (0..SLICE_LIFETIME)
            .map(|age| MeshSample {
                transform: Transform::from_translation(Vec3::new(0.0, height, 0.0))
                    .with_scale(Vec3::splat(scale)),
                // The Q12 inverse control word rises by 0x1000 / 8 per frame.
                display_mix: color::keep(color::inverse_level(i32::from(age) * 0x200)),
                ..MeshSample::IDENTITY
            })
            .collect::<Vec<_>>();
        EffectOperation::Mesh(MeshRecipe {
            mesh: MeshAssetId(1),
            anchor: EffectAnchor::saved(0).ground(),
            animation: MeshAnimation::Samples(Arc::from(samples)),
            ..MeshRecipe::DEFAULT
        })
    }
}

impl EffectBehavior for FuryBrand {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        for (recipient, branch_age) in context.recipient_ages(&SPACING)? {
            if branch_age == 0 {
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::CaptureAnchor {
                        slot: AnchorSlot(0),
                        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                    })?;
            }
            for (flash_age, group, roll) in FLASHES {
                if branch_age == flash_age {
                    context
                        .branch(Some(recipient), 0)
                        .start(Self::flash(group, roll))?;
                }
            }
            if (SPARK_AGES.0..=SPARK_AGES.1).contains(&branch_age) {
                for birth in 0..3 {
                    let operation = Self::spark(context);
                    context.branch(Some(recipient), birth).start(operation)?;
                }
            }
            let mut branch = context.branch(Some(recipient), 0);
            if branch_age == BRAND_AGE {
                branch.start(EffectOperation::Mesh(RING))?;
            }
            if let Some(emitter) = branch_age.checked_sub(BRAND_AGE) {
                if emitter < SLICE_TICKS {
                    for index in 0..2 {
                        branch.start(Self::slice(2 * emitter + index))?;
                    }
                }
            }
            if branch_age == REVEAL_AGE {
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        let mut effect = context.branch(None, 0);
        match age {
            55 | 57 | 59 => effect.start(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                updates: NonZeroU8::MIN,
            }))?,
            56 | 58 | 60 => effect.start(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                updates: NonZeroU8::MIN,
            }))?,
            _ => {}
        }
        for (sound_age, sound) in [(55, 0x13a), (BRAND_AGE, 0x174)] {
            if age == sound_age {
                effect.start(EffectOperation::sound(SoundRecipe {
                    sound,
                    placement: SoundPlacement::Recipients,
                }))?;
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}
