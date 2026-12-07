//! Defines MIZU, a water jet from the acting enemy that splashes on each recipient.
//!
//! Water Gun, Stop Web and Seed Shot play [`MIZU`](crate::enemy::mizu::MIZU) (enemy effect `0x06`).
//! [`Mizu`] runs a branch for each result recipient, starting four ticks
//! apart. The invocation owns the jet dimensions that every jet mesh reads and
//! changes.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0xeb` at the source. |
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0..=7 | Draws the `MIZU` jet mesh from attacker selector 8 toward the recipient. |
//! | 6..=9 | Starts two `BAKU1` splashes and a `JO_C04` spark at the recipient's current point. |
//! | 10 | Reveals the recipient's result. |
//! | 15 | Ends the branch; the root returns after the last branch ends. |
//!
//! # Jet
//!
//! The jet saves the source point, the native source-to-recipient difference
//! and its distance scale `s = trunc(length * 0x1000 / 2800)`. Its rotation is
//! the direction basis of the difference times native Euler `(-0x400, 0, 0)`
//! and its Q12 scale is `(x, trunc(s * m / 4), z)`. It draws additively with
//! its full colors, as fade control 0 keeps them.
//!
//! The dimensions `x = z = 0x2000` and `m = 1` start when the effect starts.
//! After each draw, a jet adds 1 to `m` on its ages 0..=3 and subtracts
//! `0x800` from `x` and `z` on its ages 4..=7. Jets run in start order, so the
//! jets of concurrent branches see one another's changes; a later jet can
//! reach zero or negative scales, which collapse or mirror it.
//!
//! # Splashes
//!
//! | Sprite | Native offset per axis | Q12 scale | Texture |
//! | --- | --- | --- | --- |
//! | `BAKU1` | `[-600, 599]` | `0x1800` | `MIZU01` |
//! | `JO_C04` | `[-300, 299]` | `0x2000` | stage page `seffect3` |
//!
//! Both play their groups once at gray 96 of 128.

use crate::native::{native_vec, word, world_float};
use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::rotation::{euler_yxz, from_native_matrix};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot, MeshAnimation,
        MeshAssetId, MeshRecipe, MeshSample, ParticleDistribution, ParticleRecipe, PointSelection,
        SoundRecipe, SpriteAssetId, SpriteChoice, SpriteColor, SpriteRecipe, SpriteScale,
        VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};
use lifestream_fixed::Q12;

use crate::direction_basis;

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::sync::Arc;

/// Declares a sprite table of `groups` groups on `texture` with palette row `palette`.
const fn sprite(
    asset: &SpriteAssetId,
    table: &'static str,
    texture: &'static str,
    groups: usize,
    palette: u8,
) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette,
        ..SpriteSource::new(
            asset.0,
            table,
            SpriteTextures::Single(texture),
            SpriteFrames::Range {
                start: 0,
                end: groups,
            },
            EffectBlend::Additive,
        )
    })
}

/// Declares MIZU's jet mesh, sprite banks and its dispatch entry.
pub(crate) static MIZU: EffectScript = EffectScript {
    name: "mizu",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 25 precedes world-unit conversion.
            scale: 25.0,
            ..MeshSource::new(
                JET.0,
                "ff7/data/battle/special/mizu/mizu.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        // Packed palette rows 481 give row 1 of `MIZU01`.
        sprite(
            &SPLASH,
            "ff7/data/battle/special/mizu/baku1.s",
            "ff7/data/battle/mizu01.tex",
            12,
            SPLASH_PALETTE,
        ),
        // Packed palette rows 500 give row 20 of the stage page `seffect3`.
        sprite(
            &SPARK,
            "ff7/data/battle/special/mizu/jo_c04.s",
            "ff7/data/battle/seffect3.tex",
            6,
            SPARK_PALETTE,
        ),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Selects the jet mesh.
const JET: MeshAssetId = MeshAssetId(0);
/// Selects the `BAKU1` splash bank.
const SPLASH: SpriteAssetId = SpriteAssetId(0);
/// Selects the `JO_C04` spark bank.
const SPARK: SpriteAssetId = SpriteAssetId(1);
/// Defines the `BAKU1` palette row.
const SPLASH_PALETTE: u8 = 1;
/// Defines the `JO_C04` palette row.
const SPARK_PALETTE: u8 = 20;

/// Identifies the branch frame at the source point with world axes.
const SOURCE: usize = 0;
/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);
/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 15;
/// Defines the number of jet draws.
const JET_TICKS: u32 = 8;

/// Holds a jet of a recipient branch.
#[derive(Clone)]
struct Jet {
    /// Branch recipient index.
    recipient: usize,
    /// Invocation age of the jet's first draw.
    birth: u32,
    /// Native source-to-recipient direction basis.
    basis: Mat3,
    /// Q12 distance scale `trunc(length * 0x1000 / 2800)`.
    distance: i32,
}

/// Plays the jets, recipient splashes, shared jet dimensions and result reveals.
#[derive(Clone)]
struct Mizu {
    /// Shared Q12 X/Z jet scale.
    width: i32,
    /// Shared jet length multiplier.
    multiplier: i32,
    /// Jets in start order.
    jets: Vec<Jet>,
}

/// Supplies the start dimensions cloned at each start.
static TEMPLATE: Mizu = Mizu {
    width: 0x2000,
    multiplier: 1,
    jets: Vec::new(),
};

/// Builds a splash sprite of `bank` at the recipient's current point plus a native offset in `[-half, half - 1]` per axis.
///
/// `scale` is the Q12 scale over `0x1000`.
fn splash(
    context: &mut EffectContext,
    bank: SpriteAssetId,
    palette: u8,
    half: i32,
    scale: f32,
) -> EffectOperation {
    let offset = IVec3::new(
        context.random.random_range(-half..half),
        context.random.random_range(-half..half),
        context.random.random_range(-half..half),
    );
    let offset = world_float(offset);
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::recipient(PointSelection::Attachment(0)).unshifted(),
            assets: SpriteChoice::Fixed(bank),
            palettes: SpriteChoice::Fixed(palette),
            scale: SpriteScale::uniform(scale),
            color: SpriteColor::gray(color::modulation(96)),
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: offset },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}

impl EffectBehavior for Mizu {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let now = context.age;
        if now == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::at(
                    0xeb,
                    EffectAnchor::source(PointSelection::Attachment(8)),
                )))?;
        }
        let mut operations: Vec<(usize, EffectOperation)> = Vec::new();
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age == 0 {
                operations.push((
                    recipient,
                    EffectOperation::CaptureFrame(FrameRecipe {
                        slot: FrameSlot(SOURCE),
                        origin: EffectAnchor::source(PointSelection::Attachment(8)).unshifted(),
                        axes: Vec3::ONE,
                        heading: FrameHeading::Direction(Vec3::Z),
                        offset: Vec3::ZERO,
                        reach: None,
                        floor: false,
                    }),
                ));
                let source = context
                    .source
                    .as_ref()
                    .and_then(|source| source.attachments.get(8).cloned().flatten());
                let target = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .map(|point| point.position);
                if let Some((source, target)) = source.zip(target) {
                    // The native difference truncates to integers.
                    let difference = native_vec(target - source).trunc();
                    let length = difference.length() as i32;
                    // A vertical or zero direction collapses the jet, as the original's zero basis does.
                    let basis = direction_basis(difference).unwrap_or(Mat3::ZERO);
                    self.jets.push(Jet {
                        recipient,
                        birth: now,
                        basis,
                        distance: word(Q12::ratio(length, 2800).0),
                    });
                }
            }
            if (6..10).contains(&age) {
                for _ in 0..2 {
                    // Native Q12 scale 0x1800 is 1.5.
                    let operation = splash(context, SPLASH, SPLASH_PALETTE, 600, 1.5);
                    operations.push((recipient, operation));
                }
                // Native Q12 scale 0x2000 is 2.0.
                let operation = splash(context, SPARK, SPARK_PALETTE, 300, 2.0);
                operations.push((recipient, operation));
            }
            if age == 10 {
                operations.push((recipient, EffectOperation::RevealRecipient));
            }
        }
        // Jets draw in start order and change the shared dimensions after each draw.
        for jet in &self.jets {
            let Some(age) = now.checked_sub(jet.birth).filter(|age| *age < JET_TICKS) else {
                continue;
            };
            let width = Q12(self.width).to_f32();
            let length = Q12(jet.distance * self.multiplier / 4).to_f32();
            let sample = MeshSample {
                transform: Transform {
                    rotation: from_native_matrix(&jet.basis) * euler_yxz(IVec3::new(-0x400, 0, 0)),
                    scale: Vec3::new(width, length, width),
                    ..Transform::IDENTITY
                },
                ..MeshSample::IDENTITY
            };
            // A zero scale collapses the jet to nothing visible.
            if width != 0.0 && length != 0.0 {
                operations.push((
                    jet.recipient,
                    EffectOperation::Mesh(MeshRecipe {
                        anchor: EffectAnchor::frame(SOURCE, Vec3::ZERO).unshifted(),
                        mesh: JET,
                        animation: MeshAnimation::Samples(Arc::from([sample])),
                        ..MeshRecipe::DEFAULT
                    }),
                ));
            }
            if age < 4 {
                self.multiplier += 1;
            } else {
                self.width -= 0x800;
            }
        }
        self.jets
            .retain(|jet| now.saturating_sub(jet.birth) + 1 < JET_TICKS);
        for (recipient, operation) in operations {
            context.branch(Some(recipient), 0).start(operation)?;
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}
