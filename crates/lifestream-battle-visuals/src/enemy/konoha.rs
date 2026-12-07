//! Defines KONOHA, a swirl of leaves that drifts from the acting enemy over the recipients.
//!
//! Effect `0x23` (Autumn Leaves, Dance) plays it. [`Konoha`] runs one
//! timeline for every recipient.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x68` at the acting enemy and starts 60 leaves. |
//! | 40 | Reveals every result and plays common impact row `0x27` at Q12 scale `0x1800` at each recipient. |
//! | 50 | Returns; the leaves end on age 44. |
//!
//! # Leaves
//!
//! Leaf `i` in `0..60` starts at the acting enemy's X/Z (attachment selector
//! 0) at native Y `-40i` above the ground. It draws a random `KONOHA1..3`
//! shape for 45 ticks at Q12 scale `0x1000` and native Euler `(s, 2s, 0)`,
//! offset by the native radial offset
//! `(sin(p) * r >> 12, 0, cos(p) * r >> 12)`. The phases `p` and `s`
//! start random in `0..4096` and grow by `0x100` and `0x80` after each draw.
//! The radius `r` starts at `random % (3000 - (sin(25i + 500) * 2500 >> 12))`.
//!
//! After the draw of leaf age `a`:
//!
//! | Leaf age | Motion |
//! | --- | --- |
//! | 10..=24 | Moves X/Z by `trunc((center - attacker) / 15)`, with the recipients' center. |
//! | 25..=34 | Moves Y by `trunc((-1600 - y) / 8)` and loses `trunc(r / 6)` of the radius. |
//! | 35 | Takes the velocity native `(0, 0, 400)` turned by random native X and Y angles. |
//! | 35..=44 | Adds 200 to the radius and moves by the velocity. |
//!
//! The leaves share an intensity `n` that rises by one on ages `0..=7` and
//! falls by one on ages `43..=49`; a leaf of age `a` draws at
//! `n = min(a + 1, 8)` until age 42, then 7 and 6. At `n = 8` a leaf draws
//! its opaque shape (descriptor flags `0xb4`); at other values it draws the
//! additive copy (flags `0xb1`) at control `16n`, which keeps `32n / 255` of
//! the color.

use crate::native::world;
use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ActorVisual, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId, MeshRecipe,
        MeshSample, PointSelection, SoundRecipe,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_fixed::{Angle, Trig};

use anyhow::Result;
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::sync::Arc;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F32Round;

/// Declares the KONOHA leaves.
pub(crate) static KONOHA: EffectScript = EffectScript {
    name: "konoha",
    assets: &ASSETS,
    entries: &EffectScriptEntry::start(&Konoha),
};

/// Lists each leaf shape twice with native geometry multiplier 25: opaque
/// copies (descriptor flags `0xb4`) at 0..=2 and additive copies (`0xb1`) at 3..=5.
static ASSETS: [EffectAsset; 6] = [
    opaque(0, "ff7/data/battle/konoha1.rsd"),
    opaque(1, "ff7/data/battle/konoha2.rsd"),
    opaque(2, "ff7/data/battle/konoha3.rsd"),
    additive(3, "ff7/data/battle/konoha1.rsd"),
    additive(4, "ff7/data/battle/konoha2.rsd"),
    additive(5, "ff7/data/battle/konoha3.rsd"),
];

/// Declares an opaque leaf shape with native geometry multiplier 25.
const fn opaque(asset: usize, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        texture_directory: Some("ff7/data/battle/special/konoha"),
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Opaque))
    })
}

/// Declares an additive leaf shape with native geometry multiplier 25.
const fn additive(asset: usize, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        texture_directory: Some("ff7/data/battle/special/konoha"),
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Defines the number of leaves.
const LEAVES: i32 = 60;

/// Defines the leaf lifetime in ticks.
const LEAF_TICKS: i32 = 45;

/// Defines the age that reveals the results.
const REVEAL_AGE: u32 = 40;

/// Defines the return age.
const RETURN_AGE: u32 = 50;

/// Plays the leaves and the result reveals.
#[derive(Clone, Copy)]
struct Konoha;

impl EffectBehavior for Konoha {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        if age == 0 {
            operations.push(EffectOperation::sound(SoundRecipe::at(
                0x68,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )));
            let source = context.source.as_ref().map(|source| source.position);
            if let Some(source) = source {
                // Bevy world (x, z) converts to native (x, -z) / 0.01; division truncates per axis.
                let difference = (context.origin - source) / BATTLE_SCALE;
                let step = IVec2::new(
                    difference.x.round() as i32 / 15,
                    -difference.z.round() as i32 / 15,
                );
                for index in 0..LEAVES {
                    operations.extend(leaf(&mut context.random, index, step));
                }
            }
        }
        let mut root = context.branch(None, 0);
        root.start_all(operations)?;
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
            for recipient in 0..context.recipients {
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::ActorVisual(ActorVisual::recipient_impact(
                        0x27, 0x1800,
                    )))?;
            }
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}

/// Returns the shared intensity that a leaf of `age` draws with.
fn intensity(age: i32) -> i32 {
    if age < 43 {
        (age + 1).min(8)
    } else {
        50 - age
    }
}

/// Builds the opaque and additive meshes of leaf `index` with the native X/Z step `step`.
///
/// Each mesh collapses on the ticks that draw the other copy.
fn leaf(random: &mut SmallRng, index: i32, step: IVec2) -> [EffectOperation; 2] {
    let mut radial = random.random_range(0..4096);
    let variant = random.random_range(0..3_usize);
    let mut spin = random.random_range(0..4096);
    let limit = 3000 - TRIG.sin(Angle(index * 25 + 500)).mul(2500);
    let mut radius = random.random_range(0..limit.max(1));
    let pitch = random.random_range(0..4096) as f32 * Angle::RADIANS_PER_UNIT;
    let yaw = random.random_range(0..4096) as f32 * Angle::RADIANS_PER_UNIT;
    // The `Rx * Ry * Rz` builder turns the native departure vector (0, 0, 400), so the
    // yaw applies first; the result truncates to whole units.
    let departure =
        (Quat::from_rotation_x(pitch) * Quat::from_rotation_y(yaw) * Vec3::new(0.0, 0.0, 400.0))
            .trunc()
            .as_ivec3();
    let mut position = IVec3::new(0, -40 * index, 0);
    let mut velocity = IVec3::new(step.x, 0, step.y);
    let mut opaque = Vec::with_capacity(LEAF_TICKS as usize);
    let mut additive = Vec::with_capacity(LEAF_TICKS as usize);
    for age in 0..LEAF_TICKS {
        let offset = IVec3::new(
            TRIG.sin(Angle(radial)).mul(radius),
            0,
            TRIG.cos(Angle(radial)).mul(radius),
        );
        let point = position + offset;
        let level = intensity(age);
        let sample = MeshSample {
            transform: Transform {
                translation: world(point),
                rotation: euler_yxz(IVec3::new(spin, spin * 2, 0)),
                scale: Vec3::ONE,
            },
            ..MeshSample::IDENTITY
        };
        // A zero linear map collapses the copy that does not draw on this tick.
        let hidden = MeshSample {
            linear: Mat3::ZERO,
            ..sample.clone()
        };
        if level == 8 {
            opaque.push(sample);
            additive.push(hidden);
        } else {
            opaque.push(hidden);
            additive.push(MeshSample {
                display_mix: color::keep(color::modulation(16 * level)),
                ..sample
            });
        }
        match age {
            10..=24 => position += velocity,
            25..=34 => {
                position.y += (-1600 - position.y) / 8;
                radius -= radius / 6;
            }
            35..=44 => {
                if age == 35 {
                    velocity = departure;
                }
                radius += 200;
                position += velocity;
            }
            _ => {}
        }
        radial += 256;
        spin += 128;
    }
    let anchor = EffectAnchor::source(PointSelection::Attachment(0)).ground();
    [(variant, opaque), (variant + 3, additive)].map(|(mesh, samples)| {
        EffectOperation::Mesh(MeshRecipe {
            mesh: MeshAssetId(mesh),
            anchor: anchor.clone(),
            animation: MeshAnimation::Samples(Arc::from(samples)),
            ..MeshRecipe::DEFAULT
        })
    })
}
