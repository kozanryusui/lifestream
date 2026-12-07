//! Defines BIO4, the grouped Bioga tree that the Bio item variant also plays.
//!
//! [`Bio4`] tints the arena green and grows the deforming `01` cloud on the
//! ground at the recipients' center. `BIO_A` smoke rises around the center and
//! `BUBBLE_C` bubbles burst at each recipient.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Saves the ground center; the arena takes stage color `(0, 0x50, 0)` with stage fade `0x800` over ages 1..=5. |
//! | 5 | Plays sound `0x52` at the recipients; starts the cloud. |
//! | 5, 7, .., 19 | Starts a `BIO_A` smoke sprite within native X/Z `[-2000, 1999]` of the center on the ground; it rises `50..=99` native units per age for 25 frames. |
//! | 5, 7, .., 29 | Starts a `BUBBLE_C` bubble within native XYZ `[-500, 499]` of each recipient's first attachment for six frames. |
//! | 5..=34 | Draws the cloud; it takes vertex shape `(age - 5) % 15` before each draw. |
//! | 25 | Reveals every result. |
//! | 35 | Returns; the stage fade returns to zero over ages 36..=40 and the smoke continues. |
//!
//! # Cloud
//!
//! At cloud age `a` the Q12 X/Z scale is `0xb00 + trunc(a * 0x2500 / 30)` and the
//! Y scale `0xb00 + trunc(a * 0x1a00 / 30)`. Its control word is
//! `0x60 + ((sin(trunc((a % 5) * 0x1000 / 5)) + 0x1000) * 0x9f >> 13)`,
//! multiplied by `(10 - (a - 20)) / 10` from age 20; controls below 128 scale
//! the source colors by `2 * c` out of 255.
//!
//! # Colors
//!
//! The smoke holds raw RGB 128 on ages 0..=9, then
//! `128 + trunc(-128 * (a - 10) / 15)`; rendering doubles raw channels.
//! Bubbles keep their sprite colors.

mod data;

use crate::native::world;
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshMorph, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorSlot, ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, MeshAnimation,
        MeshAssetId, MeshRecipe, MeshSample, ParticleDistribution, ParticleIntegrator,
        ParticleRecipe, PointSelection, SoundPlacement, SoundRecipe, SpriteAssetId, SpriteChoice,
        SpriteColor, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, sync::Arc};

/// Declares the cloud, the smoke bank and the bubble bank.
///
/// The cloud uses descriptor flags `0xb1`, which select additive blending,
/// with native geometry multiplier 100.
pub(crate) static BIO4: EffectScript = EffectScript {
    name: "bio4",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            morph: Some(MeshMorph::Cycle(&SHAPES)),
            texture_directory: Some("ff7/data/battle"),
            ..MeshSource::new(
                CLOUD,
                "ff7/data/battle/magic/bio4/01.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Sprite(SpriteSource::new(
            SMOKE.0,
            "ff7/data/battle/magic/bio4/bio_a.s",
            SpriteTextures::Single("ff7/data/battle/bioga2.tex"),
            SpriteFrames::Indices(&SMOKE_GROUPS),
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            BUBBLE.0,
            "ff7/data/battle/bubble_c.s",
            SpriteTextures::Single("ff7/data/battle/bioga2.tex"),
            SpriteFrames::Range { start: 0, end: 6 },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&Bio4),
};

/// Lists the cloud shapes in shape-weight order.
static SHAPES: [&[[i16; 3]]; 15] = {
    let mut shapes: [&[[i16; 3]]; 15] = [&[]; 15];
    let mut index = 0;
    while index < 15 {
        shapes[index] = &data::BIO4_SHAPES[index];
        index += 1;
    }
    shapes
};

/// Identifies the `01` cloud mesh.
const CLOUD: usize = 0;

/// Defines the `BIO_A` smoke bank.
const SMOKE: SpriteAssetId = SpriteAssetId(0);

/// Defines the `BUBBLE_C` bubble bank.
const BUBBLE: SpriteAssetId = SpriteAssetId(1);

/// Plays the cloud, smoke and bubbles and reveals every result at age 25.
#[derive(Clone, Copy)]
struct Bio4;

/// Identifies the saved ground center.
const CENTER: usize = 0;

/// Defines the age that starts the cloud and the first smoke and bubbles.
const START: u32 = 5;

/// Defines the number of cloud draws.
const CLOUD_TICKS: i32 = 30;

/// Defines the number of smoke draws.
const SMOKE_TICKS: usize = 25;

/// Lists the smoke groups: `age % 7` for each of the 25 draws.
static SMOKE_GROUPS: [usize; SMOKE_TICKS] = {
    let mut groups = [0; SMOKE_TICKS];
    let mut age = 0;
    while age < SMOKE_TICKS {
        groups[age] = age % 7;
        age += 1;
    }
    groups
};

/// Returns the arena weight at `age`.
///
/// Stage fade rises to `0x800` in five equal steps from age 1, holds and
/// falls in five steps from age 36.
fn tint(age: i32) -> f32 {
    color::stage_weight(match age {
        0..=35 => age.min(5) * 0x800 / 5,
        _ => 0x800 - (age - 35).min(5) * 0x800 / 5,
    })
}

/// Builds the cloud clip at the ground center over its 30 draws.
///
/// The shape weight is the age; the shape cycle takes shape `age % 15`.
fn cloud() -> EffectOperation {
    let samples = (0..CLOUD_TICKS)
        .map(|age| {
            let mut control = 0x60
                + (((Trig::F32RoundMasked.sin(Angle((age % 5 * 0x1000) / 5)).0 + 0x1000) * 0x9f)
                    >> 13);
            if age >= 20 {
                control = control * (10 - (age - 20)) / 10;
            }
            let width = Q12(0xb00 + age * 0x2500 / 30).to_f32();
            let height = Q12(0xb00 + age * 0x1a00 / 30).to_f32();
            MeshSample {
                transform: Transform::from_scale(Vec3::new(width, height, width)),
                display_mix: color::keep(color::modulation(control)),
                shape: age as f32,
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(CLOUD),
        anchor: EffectAnchor::saved(CENTER),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds a rising smoke sprite near the ground center.
fn smoke(context: &mut EffectContext) -> EffectOperation {
    let random = &mut context.random;
    let start = IVec3::new(
        random.random_range(0..4000) - 2000,
        0,
        random.random_range(0..4000) - 2000,
    );
    let scale = random.random_range(0..0x1b00) + 0x1500;
    let speed = random.random_range(0..50) + 50;
    let path = (0..SMOKE_TICKS as i32)
        .map(|age| world(start - IVec3::new(0, speed * age, 0)))
        .collect::<Vec<_>>();
    // Rendering doubles raw RGB 128, so the start shows the sprite's own colors.
    let colors = (0..SMOKE_TICKS as i32)
        .map(|age| {
            let raw = if age < 10 {
                128
            } else {
                128 + (age - 10) * -128 / 15
            };
            Vec3::splat(color::modulation(raw)).extend(1.0)
        })
        .collect::<Vec<_>>();
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(SMOKE),
            color: SpriteColor::Track(Arc::from(colors)),
            anchor: EffectAnchor::saved(CENTER).unshifted(),
            scale: SpriteScale::uniform(Q12(scale).to_f32()),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed {
                value: world(start),
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::Path(path.into()),
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds a bubble within native XYZ `[-500, 499]` of the recipient's first attachment.
///
/// The native Q12 scale is `0x1000..=0x1fff`.
fn bubble(context: &mut EffectContext) -> EffectOperation {
    let random = &mut context.random;
    let offset = IVec3::new(
        random.random_range(0..1000) - 500,
        random.random_range(0..1000) - 500,
        random.random_range(0..1000) - 500,
    );
    let scale = random.random_range(0..0x1000) + 0x1000;
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(BUBBLE),
            anchor: EffectAnchor::recipient(PointSelection::Attachment(0)).unshifted(),
            scale: SpriteScale::uniform(Q12(scale).to_f32()),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed {
                value: world(offset),
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}

impl EffectBehavior for Bio4 {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        if age == 0 {
            operations.push(EffectOperation::CaptureAnchor {
                slot: AnchorSlot(CENTER),
                anchor: EffectAnchor::INVOCATION.ground(),
            });
            operations.push(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned((0..=40).map(tint).collect()),
                    color: color::flat_rgb(IVec3::new(0, 0x50, 0)),
                },
                target: ArenaTarget::Modulate,
            });
        }
        if age == START {
            operations.push(EffectOperation::sound(SoundRecipe {
                sound: 0x52,
                placement: SoundPlacement::Recipients,
            }));
            operations.push(cloud());
        }
        if (START..=19).contains(&age) && (age - START).is_multiple_of(2) {
            operations.push(smoke(context));
        }
        let mut branch = context.branch(None, 0);
        branch.start_all(operations)?;
        if (START..=29).contains(&age) && (age - START).is_multiple_of(2) {
            for recipient in 0..context.recipients {
                let operation = bubble(context);
                context.branch(Some(recipient), 0).start(operation)?;
            }
        }
        if age == 25 {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= 35))
    }
}
