//! Defines Thundara, which Bolt2 and enemy attacks share.
//!
//! [`Thundara`] runs a branch per result recipient; branches start two frames
//! apart. A branch saves the recipient's first attachment, strikes it and
//! scatters expanding ground meshes, electric sprites and sparks around it.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Saves the point. |
//! | 0..=15 | Starts a `SPARK_2` or `SPARK_3` sprite within native XYZ `[-500, 499]` of the point on each age. |
//! | 0, 2, .., 20 | Starts a `THUND_4` ground mesh within native X/Z `[-1000, 999]` of the point for eight frames. |
//! | 1 | Starts the `KAMI_2` strike on the ground below the point; reveals the recipient's result. |
//! | 8 | Starts the `ELEC_1` sprite at the point for 16 frames. |
//! | 28 | Ends the branch after the last mesh draws its last frame on age 27. |
//!
//! Sound `0x0c` plays at the recipients on the first tick. The strike, the
//! electric sprite and the sparks sit the recipient's extent toward the camera.

use crate::native::world;
use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, EffectAnchor, EffectOperation, MeshAnimation, MeshRecipe, MeshSample,
        ParticleDistribution, ParticleRecipe, PointSelection, SoundPlacement, SoundRecipe,
        SpriteAssetId, SpriteChoice, SpriteColor, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};
use lifestream_fixed::Q12;

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::f32::consts::FRAC_PI_2;

/// Declares the strike, spark and electric sprite banks, the ground mesh and the dispatch entry.
pub(crate) static THUNDARA: EffectScript = EffectScript {
    name: "thundera",
    assets: &[
        EffectAsset::Sprite(SpriteSource::new(
            STRIKE.0,
            "ff7/data/battle/kami_2.s",
            SpriteTextures::Single("ff7/data/battle/magic/thundera/thunde00.tex"),
            // The strike draws its only group on each of its four ages.
            SpriteFrames::Indices(&[0, 0, 0, 0]),
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            SPARKS[0].0,
            "ff7/data/battle/spark_2.s",
            SpriteTextures::Single("ff7/data/battle/magic/thundera/thunde01.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            SPARKS[1].0,
            "ff7/data/battle/spark_3.s",
            SpriteTextures::Single("ff7/data/battle/magic/thundera/thunde02.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            ELECTRIC.0,
            "ff7/data/battle/magic/thundera/elec_1.s",
            SpriteTextures::Single("ff7/data/battle/magic/thundera/thunde01.tex"),
            // The electric sprite selects group age >> 1.
            SpriteFrames::Indices(&[0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7]),
            EffectBlend::Additive,
        )),
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 0x0019 precedes world-unit conversion.
            scale: 25.0,
            ..MeshSource::new(
                0,
                "ff7/data/battle/thund_4.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&Thundara),
};

/// Plays the strike, ground meshes and sparks at each recipient and reveals its result at branch age 1.
#[derive(Clone, Copy)]
struct Thundara;

/// Defines the strike sprite bank.
const STRIKE: SpriteAssetId = SpriteAssetId(0);

/// Lists the two spark sprite banks.
const SPARKS: [SpriteAssetId; 2] = [SpriteAssetId(1), SpriteAssetId(2)];

/// Defines the electric sprite bank.
const ELECTRIC: SpriteAssetId = SpriteAssetId(3);

/// Starts each recipient branch two frames after the previous one.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(2);

/// Identifies the saved recipient point.
const POINT: usize = 0;

/// Defines the ground mesh display duration in battle frames: it draws ages 0..=7.
const MESH_TICKS: usize = 8;

/// Defines the branch age that starts the last ground mesh.
const LAST_MESH: u32 = 20;

/// Lists the strike colors: raw RGB `0xff`, `0xbf`, `0x7f` and `0x3f` on ages 0..=3.
static STRIKE_COLORS: [Vec4; 4] = [
    Vec4::ONE,
    Vec4::new(191.0 / 255.0, 191.0 / 255.0, 191.0 / 255.0, 1.0),
    Vec4::new(127.0 / 255.0, 127.0 / 255.0, 127.0 / 255.0, 1.0),
    Vec4::new(63.0 / 255.0, 63.0 / 255.0, 63.0 / 255.0, 1.0),
];

/// Builds a ground mesh at native X/Z offset `offset` from the point.
///
/// The native matrix rows are `(s, 0, 0)`, `(0, 0, -s)` and `(0, s, 0)`: a
/// quarter turn about X that stands the tube's local +Z axis up from the
/// ground, scaled by `s`. `s` starts at Q12 `0x1000` and grows by `v` after
/// each age while `v` starts at `0x800` and loses `v >> 2`. The matrix keeps
/// its form in Bevy axes, where it is a +90 degree turn about X. The raw
/// control `0x80 - age * 16` multiplies the mesh colors by
/// `2 * control / 255` below `0x80`.
fn ground_mesh(offset: IVec2) -> EffectOperation {
    let mut scale = 0x1000;
    let mut step = 0x800;
    let mut samples = Vec::with_capacity(MESH_TICKS);
    for age in 0..MESH_TICKS as i32 {
        let control = 0x80 - age * 16;
        let size = Q12(scale).to_f32();
        samples.push(MeshSample {
            transform: Transform {
                // Native (x, 0, z) converts to Bevy (x, 0, -z) at the battle scale.
                translation: world(IVec3::new(offset.x, 0, offset.y)),
                rotation: Quat::from_rotation_x(FRAC_PI_2),
                scale: Vec3::splat(size),
            },
            display_mix: color::keep(color::modulation(control)),
            ..MeshSample::IDENTITY
        });
        scale += step;
        step -= step >> 2;
    }
    EffectOperation::Mesh(MeshRecipe {
        anchor: EffectAnchor::saved(POINT).ground(),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds a spark near the point with random bank and axis reflections at Q12 scale `0x2000`.
fn spark() -> EffectOperation {
    // Native [-500, 499] converts to world axes (x, -y, -z) at scale 0.01.
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Random(&SPARKS),
            anchor: EffectAnchor::saved(POINT),
            scale: SpriteScale::RandomReflection {
                scale: Vec2::splat(2.0),
            },
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::BoxRange {
                min: Vec3::new(-5.0, -4.99, -4.99),
                max: Vec3::new(4.99, 5.0, 5.0),
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}

impl EffectBehavior for Thundara {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe {
                    sound: 0x0c,
                    placement: SoundPlacement::Recipients,
                }))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let mesh = (age <= LAST_MESH && age % 2 == 0).then(|| {
                IVec2::new(
                    context.random.random_range(-1000..1000),
                    context.random.random_range(-1000..1000),
                )
            });
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(POINT),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                })?;
            }
            if age == 1 {
                branch.start(EffectOperation::Sprite(SpriteRecipe {
                    assets: SpriteChoice::Fixed(STRIKE),
                    color: SpriteColor::Steps(&STRIKE_COLORS),
                    anchor: EffectAnchor::saved(POINT).ground(),
                    scale: SpriteScale::uniform(2.0),
                    ..SpriteRecipe::DEFAULT
                }))?;
                branch.start(EffectOperation::RevealRecipient)?;
            }
            if let Some(offset) = mesh {
                branch.start(ground_mesh(offset))?;
            }
            if age == 8 {
                branch.start(EffectOperation::Sprite(SpriteRecipe {
                    assets: SpriteChoice::Fixed(ELECTRIC),
                    anchor: EffectAnchor::saved(POINT),
                    scale: SpriteScale::uniform(3.0),
                    ..SpriteRecipe::DEFAULT
                }))?;
            }
            if age < 16 {
                branch.start(spark())?;
            }
        }
        Ok(Flow::until(context.recipients_done(
            &SPACING,
            LAST_MESH + MESH_TICKS as u32,
        )?))
    }
}
