//! Defines ???? (`blue/hatena`), a question mark that drops onto the recipient and scatters sparks.
//!
//! [`Hatena`] plays on the first recipient. The question mark is a compiled
//! mesh ([`data`]) at the recipient's first attachment X/Z on the ground.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x85` at the recipients. |
//! | 0..=24 | Draws the question mark at native height `-3500 + 583 * min(age, 6)`: it lands at -2 on age 6. |
//! | 6 | Plays sound `0xa6` at the question mark. |
//! | 6..=9 | Starts 20 `HATENA1` sprites per frame on the ground. |
//! | 18 | Reveals every result. |
//! | 25 | Returns. |
//!
//! The mesh keeps native yaw `0xabe` and the Q12 scale `0xdb6`. Its textured
//! quads draw additive with `HATENA_2`; its vertex-colored faces draw opaque.
//!
//! A sprite starts at native `radius = 600 + random % 400` along a random
//! horizontal direction with components in `[-900, 899]`, normalized to Q12,
//! and moves outward by `(100 + (random & 31)) * direction >> 12` per frame.
//! It draws groups 0..=11 at Q12 scale `0x1b6d`.

mod data;

use crate::native::world_float;
use lifestream_fixed::{Q12Vec3, Q12};

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, LmdGeometry, LmdSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample,
        ParticleDistribution, ParticleIntegrator, ParticleRecipe, PointSelection, SoundPlacement,
        SoundRecipe, SpriteAssetId, SpriteChoice, SpritePlayback, SpriteRecipe, SpriteScale,
        VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};
use lifestream_render::model::ModelDepth;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;

/// Declares the question-mark meshes, the spark bank and the dispatch entry.
pub(crate) static HATENA: EffectScript = EffectScript {
    name: "hatena",
    assets: &[
        EffectAsset::Lmd(LmdSource {
            asset: MeshAssetId(TEXTURED),
            mesh: LmdGeometry::Table(&data::TEXTURED),
            uv_size: None,
            held_quads: 0,
            texture: Some("ff7/data/battle/blue/hatena/hatena_2.tex"),
            shape: None,
            scale: 1.0,
            // Descriptor flags 0x3839 draw additively.
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            palette: 0,
        }),
        EffectAsset::Lmd(LmdSource {
            asset: MeshAssetId(COLORED),
            mesh: LmdGeometry::Table(&data::COLORED),
            uv_size: None,
            held_quads: 0,
            texture: None,
            shape: None,
            scale: 1.0,
            blend: EffectBlend::Opaque,
            depth: ModelDepth::Automatic,
            palette: 0,
        }),
        EffectAsset::Sprite(SpriteSource::new(
            SPARK.0,
            "ff7/data/battle/blue/hatena/hatena1.s",
            SpriteTextures::Single("ff7/data/battle/blue/hatena/hatena_1.tex"),
            SpriteFrames::Range {
                start: 0,
                end: SPARK_TICKS,
            },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&Hatena),
};

/// Plays the question mark and the sparks and reveals every result on age 18.
///
/// Action bindings must supply the first recipient's first attachment.
#[derive(Clone, Copy)]
struct Hatena;

/// Identifies the textured mesh.
const TEXTURED: usize = 0;

/// Identifies the vertex-colored mesh.
const COLORED: usize = 1;

/// Identifies the spark bank.
const SPARK: SpriteAssetId = SpriteAssetId(0);

/// Defines the mesh display duration in battle frames: ages 0..=24.
const MESH_TICKS: i32 = 25;

/// Defines the spark display duration in battle frames: groups 0..=11.
const SPARK_TICKS: usize = 12;

/// Defines the age that lands the question mark.
const LAND_AGE: u32 = 6;

/// Defines the age that reveals the results.
const REVEAL_AGE: u32 = 18;

/// Defines the age on which the root returns.
const RETURN_AGE: u32 = 25;

/// Builds the question-mark clip for mesh `asset`.
fn mesh(asset: usize) -> MeshRecipe {
    let samples = (0..MESH_TICKS)
        .map(|age| MeshSample {
            transform: Transform {
                translation: world_float(IVec3::new(0, -3500 + 583 * age.min(6), 0)),
                rotation: euler_yxz(IVec3::new(0, 0xabe, 0)),
                scale: Vec3::splat(Q12(0xdb6).to_f32()),
            },
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: MeshAssetId(asset),
        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)).ground(),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds a spark that moves outward from the question mark.
fn spark(context: &mut EffectContext) -> EffectOperation {
    let raw = Vec3::new(
        (context.random.random_range(0..0x708) - 900) as f32,
        0.0,
        (context.random.random_range(0..0x708) - 900) as f32,
    );
    // The Q12 direction truncates toward zero.
    let direction = raw
        .try_normalize()
        .map_or(IVec3::ZERO, |unit| Q12Vec3::from_vec3_trunc(unit).0);
    let radius = context.random.random_range(0..400) + 600;
    let start = Q12Vec3(direction).scale(radius);
    let speed = context.random.random_range(0..32) + 100;
    let velocity = Q12Vec3(direction).scale(speed);
    let path: Vec<Vec3> = (0..SPARK_TICKS as i32)
        .map(|age| world_float(start + velocity * age))
        .collect();
    let origin = path.first().cloned().unwrap_or(Vec3::ZERO);
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(SPARK),
            playback: SpritePlayback::Bank,
            anchor: EffectAnchor::recipient(PointSelection::Attachment(0))
                .ground()
                .unshifted(),
            // Q12 scale 0x1b6d.
            scale: SpriteScale::uniform(Q12(0x1b6d).to_f32()),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: origin },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::Path(path.into()),
        ..ParticleRecipe::DEFAULT
    })
}

impl EffectBehavior for Hatena {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        if age == 0 {
            context
                .recipient_points
                .first()
                .cloned()
                .flatten()
                .context("hatena requires the first recipient's attachment")?;
            operations.push(EffectOperation::sound(SoundRecipe {
                sound: 0x85,
                placement: SoundPlacement::Recipients,
            }));
            operations.push(EffectOperation::Mesh(mesh(COLORED)));
            operations.push(EffectOperation::Mesh(mesh(TEXTURED)));
        }
        if age == LAND_AGE {
            operations.push(EffectOperation::sound(SoundRecipe::at(
                0xa6,
                EffectAnchor::recipient(PointSelection::Attachment(0)).ground(),
            )));
        }
        if (LAND_AGE..=9).contains(&age) {
            for _ in 0..20 {
                operations.push(spark(context));
            }
        }
        let mut branch = context.branch(Some(0), 0);
        branch.start_all(operations)?;
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
