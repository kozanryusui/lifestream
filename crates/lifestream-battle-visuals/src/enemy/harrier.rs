//! Defines HARRIER's needle barrage: spiralling mesh needles from a muzzle flash into each recipient.
//!
//! Harrier and Harrier Beam play [`HARRIER`](crate::enemy::harrier::HARRIER). [`Harrier`] runs a
//! branch for each result recipient, starting four ticks apart.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Starts the `HASSYA` muzzle flash for 20 ticks. |
//! | 0..=14 | Starts three needles each tick. |
//! | 5..=14 | Starts an `ELEC1` and a `JO_C01` sprite each tick near the recipient. |
//! | 15 | Reveals the recipient's result. |
//! | 16..=18 | Starts two moving `BAKU1` sprites each tick near the recipient. |
//! | 40 | Ends the branch; the root returns after the last branch ends. |
//!
//! The root plays sound `0x65` at the acting actor on age 0.
//!
//! # Muzzle and needles
//!
//! With `S` the acting actor's attachment 6, `T` the recipient's attachment 0
//! and `B` the direction basis of `trunc((T - S) / 8)`, the muzzle point is
//! `P = S + B * (0, 0, 200)`. The flash draws at `P` as a world sheet turned
//! by `B` times native Euler `(0, -0x400, 0)`, at Q12 scale `0x1800`, and
//! cycles its four groups.
//!
//! Needle `i` of branch age `a` starts at
//! `P + B * (cos(c) >> 5, sin(c) >> 5, random(100) - 50)` with
//! `c = 0x200 a + 0x555 i`. It draws the `HARIR1` and `HARIR2` meshes turned
//! by `B` times native Euler X `-0x400` at Q12 scale `0x400`, then moves by
//! `trunc((T - P) / 8)`, for eight ticks.
//!
//! # Sprites
//!
//! | Sprite | Q12 scale | Point |
//! | --- | --- | --- |
//! | `ELEC1` | `0x2000` | The recipient's model point that the acting actor's attachment selector 0 names. |
//! | `JO_C01` | `0x1000` | The recipient's attachment 0. |
//! | `BAKU1` | `0x3000` | The recipient's attachment 0. |
//!
//! Each starts at its point plus independent native offsets in `[-400, 399]`
//! and plays its groups once. A `BAKU1` sprite draws, then moves by
//! `(cos r * 50 >> 12, -random(100), sin r * 50 >> 12)` for a random angle
//! `r`. `JO_C01` has no texture of its own and samples the stage page
//! `seffect3`.
//!
//! # Differences
//!
//! - The original keeps the direction basis in a shared matrix that each
//!   later branch replaces, which turns the flash and needles of earlier
//!   branches. Harrier and Harrier Beam select a single recipient, so a cast
//!   has one branch and this never shows. With several recipients, which
//!   only the inspector produces, Lifestream keeps each branch's basis.

use crate::native::{native, world, wrap};
use lifestream_fixed::{Angle, Trig};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{euler_yxz, from_native_matrix};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        BasisFrame, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId, MeshRecipe,
        MeshSample, ParticleDistribution, ParticleIntegrator, ParticleRecipe, PointSelection,
        SoundRecipe, SpriteAssetId, SpriteBasis, SpriteChoice, SpriteOrientation, SpritePlayback,
        SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use super::super::direction_basis;
use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;
use std::sync::Arc;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F64RoundMasked;

/// Declares HARRIER's needle meshes, sprite banks and dispatch entry.
pub(crate) static HARRIER: EffectScript = EffectScript {
    name: "harrier",
    assets: &[
        // The bundle names `HARIR1`, `HARIR2` and the `HARRIE` pages, which only the battle root holds.
        mesh(NEEDLES[0], "ff7/data/battle/harir1.rsd"),
        mesh(NEEDLES[1], "ff7/data/battle/harir2.rsd"),
        bank(
            BAKU,
            "ff7/data/battle/special/harrier/baku1.s",
            "ff7/data/battle/harrie00.tex",
        ),
        bank(
            ELEC,
            "ff7/data/battle/special/harrier/elec1.s",
            "ff7/data/battle/harrie01.tex",
        ),
        bank(
            SPARK,
            "ff7/data/battle/special/harrier/jo_c01.s",
            "ff7/data/battle/seffect3.tex",
        ),
        bank(
            FLASH,
            "ff7/data/battle/special/harrier/hassya.s",
            "ff7/data/battle/harrie02.tex",
        ),
    ],
    entries: &EffectScriptEntry::start(&Harrier),
};

/// Declares a mesh with the native descriptor multiplier 25.
const fn mesh(asset: usize, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        // Native descriptor multiplier 25 precedes world-unit conversion.
        scale: 25.0,
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares a sprite bank with its texture, palette row and group count.
const fn bank(asset: SpriteAssetId, table: &'static str, texture: &'static str) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette: PALETTES[asset.0],
        ..SpriteSource::new(
            asset.0,
            table,
            SpriteTextures::Single(texture),
            SpriteFrames::Range {
                start: 0,
                end: GROUPS[asset.0],
            },
            EffectBlend::Additive,
        )
    })
}

/// Lists the mesh identities of `HARIR1` and `HARIR2`.
const NEEDLES: [usize; 2] = [0, 1];
/// Identifies the `BAKU1` bank.
const BAKU: SpriteAssetId = SpriteAssetId(0);
/// Identifies the `ELEC1` bank.
const ELEC: SpriteAssetId = SpriteAssetId(1);
/// Identifies the `JO_C01` bank.
const SPARK: SpriteAssetId = SpriteAssetId(2);
/// Identifies the `HASSYA` flash bank.
const FLASH: SpriteAssetId = SpriteAssetId(3);

/// Lists the palette rows of the banks in identity order: packed palettes
/// `0x7808`, `0x7848`, `0x7e07` and `0x7888`, each `>> 6` minus 480.
const PALETTES: [u8; 4] = [0, 1, 24, 2];

/// Lists the group counts of the banks in identity order.
const GROUPS: [usize; 4] = [16, 8, 8, 4];

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 40;

/// Defines the number of ticks that a needle draws.
const NEEDLE_TICKS: i32 = 8;

/// Plays recipient-spaced needle barrages.
///
/// Action bindings must supply the acting actor's attachment 6 and each
/// recipient's attachment 0.
#[derive(Clone, Copy)]
struct Harrier;

impl EffectBehavior for Harrier {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::at(
                    0x65,
                    EffectAnchor::source(PointSelection::Placement),
                )))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let mut operations = Vec::new();
            if age < 15 {
                operations.extend(muzzle(context, recipient, age)?);
            }
            if (5..15).contains(&age) {
                operations.push(sprite(
                    ELEC,
                    PointSelection::SourceAttachment(0),
                    2.0,
                    Vec3::ZERO,
                ));
                operations.push(sprite(
                    SPARK,
                    PointSelection::Attachment(0),
                    1.0,
                    Vec3::ZERO,
                ));
            }
            if age == 15 {
                operations.push(EffectOperation::RevealRecipient);
            }
            if (16..19).contains(&age) {
                for _ in 0..2 {
                    let angle = context.random.random_range(0..0x1000);
                    let velocity = IVec3::new(
                        TRIG.cos(Angle(angle)).mul(50),
                        -context.random.random_range(0..100),
                        TRIG.sin(Angle(angle)).mul(50),
                    );
                    operations.push(sprite(
                        BAKU,
                        PointSelection::Attachment(0),
                        3.0,
                        world(velocity),
                    ));
                }
            }
            let mut branch = context.branch(Some(recipient), 0);
            branch.start_all(operations)?;
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}

/// Builds the flash on branch age 0 and the three needles of branch age `age`.
fn muzzle(context: &mut EffectContext, recipient: usize, age: u32) -> Result<Vec<EffectOperation>> {
    let source = native(
        context
            .source
            .as_ref()
            .and_then(|source| source.attachments[6])
            .context("harrier requires the acting actor's attachment 6")?,
    );
    let target = native(
        context
            .recipient_points
            .get(recipient)
            .cloned()
            .flatten()
            .and_then(|target| target.attachments[0])
            .context("harrier requires the recipient's attachment 0")?,
    );
    let basis = direction_basis(((target - source) / 8).as_vec3())
        .context("harrier requires a non-vertical source-to-recipient direction")?;
    // Native basis columns turn a native local offset; components truncate to words.
    let turn = |local: IVec3| (basis * local.as_vec3()).trunc().as_ivec3();
    let muzzle = wrap(source + turn(IVec3::new(0, 0, 200)));
    let anchor = EffectAnchor::source(PointSelection::Attachment(6)).unshifted();
    let mut operations = Vec::new();
    if age == 0 {
        let rotation = from_native_matrix(&basis) * euler_yxz(IVec3::new(0, -0x400, 0));
        // Sprite Euler angles compose `Ry * Rx * Rz` around Bevy axes.
        let (yaw, pitch, roll) = rotation.to_euler(EulerRot::YXZ);
        operations.push(EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                anchor: anchor.clone(),
                assets: SpriteChoice::Fixed(FLASH),
                palettes: SpriteChoice::Fixed(PALETTES[FLASH.0]),
                playback: SpritePlayback::Cycle { ticks: 20 },
                // Native Q12 scale 0x1800 is 1.5.
                scale: SpriteScale::uniform(1.5),
                orientation: SpriteOrientation::Euler {
                    basis: SpriteBasis::Frame(BasisFrame::Anchor),
                    angles: VectorSpread::Fixed {
                        value: Vec3::new(pitch, yaw, roll),
                    },
                    rates: VectorSpread::Fixed { value: Vec3::ZERO },
                },
                ..SpriteRecipe::DEFAULT
            },
            distribution: ParticleDistribution::Independent {
                position: VectorSpread::Fixed {
                    value: world(muzzle - source),
                },
                velocity: VectorSpread::Fixed { value: Vec3::ZERO },
            },
            ..ParticleRecipe::DEFAULT
        }));
    }
    // Division truncates toward zero on each native axis.
    let step = (target - muzzle) / 8;
    let rotation = from_native_matrix(&basis) * euler_yxz(IVec3::new(-0x400, 0, 0));
    for needle in 0..3 {
        let angle = age as i32 * 0x200 + needle * 0x555;
        let local = IVec3::new(
            TRIG.cos(Angle(angle)).0 >> 5,
            TRIG.sin(Angle(angle)).0 >> 5,
            context.random.random_range(0..100) - 50,
        );
        let start = wrap(muzzle + turn(local));
        let samples: Vec<MeshSample> = (0..NEEDLE_TICKS)
            .map(|tick| MeshSample {
                transform: Transform {
                    translation: world(start + step * tick - source),
                    rotation,
                    // Native Q12 scale 0x400 is 0.25.
                    scale: Vec3::splat(0.25),
                },
                ..MeshSample::IDENTITY
            })
            .collect::<Vec<_>>();
        let samples: Arc<[MeshSample]> = samples.into();
        for mesh in NEEDLES {
            operations.push(EffectOperation::Mesh(MeshRecipe {
                anchor: anchor.clone(),
                mesh: MeshAssetId(mesh),
                animation: MeshAnimation::Samples(samples.clone()),
                ..MeshRecipe::DEFAULT
            }));
        }
    }
    Ok(operations)
}

/// Builds a sprite of `asset` at Q12-derived `scale` near the recipient's `point`, moving by `velocity` per tick.
fn sprite(
    asset: SpriteAssetId,
    point: PointSelection,
    scale: f32,
    velocity: Vec3,
) -> EffectOperation {
    let frames = GROUPS[asset.0];
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::recipient(point).unshifted(),
            palettes: SpriteChoice::Fixed(PALETTES[asset.0]),
            assets: SpriteChoice::Fixed(asset),
            scale: SpriteScale::uniform(scale),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            // Native offsets [-400, 399] per axis become world units at 0.01, with Y and Z negated.
            position: VectorSpread::BoxRange {
                min: Vec3::new(-400.0, -399.0, -399.0) * BATTLE_SCALE,
                max: Vec3::new(399.0, 400.0, 400.0) * BATTLE_SCALE,
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::AnchorPath(
            (0..frames).map(|tick| velocity * tick as f32).collect(),
        ),
        ..ParticleRecipe::DEFAULT
    })
}
