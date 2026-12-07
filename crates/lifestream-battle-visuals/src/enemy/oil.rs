//! Defines OIL, an oil jet from the acting enemy that splashes on each recipient and bursts from the ground.
//!
//! Oil plays [`OIL`](crate::enemy::oil::OIL) (enemy effect `0x0f`). [`Oil`] runs a branch for each
//! result recipient, starting four ticks apart. The invocation owns the jet
//! dimensions and the burst intensity that every jet and burst reads and
//! changes. Positions are native absolute points; native `(x, y, z)` converts
//! to Bevy `(x, -y, -z) * 0.01`.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0xd5` at the source. |
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Captures the source `S` (attachment selector 0) and the recipient point `T`. |
//! | 0..=7 | Draws the `MIZU` jet from `S` toward `T`. |
//! | 5..=8 | Starts two `BAKU1` splashes and a `HIT1` hit at the recipient's current point. |
//! | 15 | Starts the burst on the ground below `T` and plays sound `0x0a` at the recipient. |
//! | 40 | Reveals the recipient's result. |
//! | 50 | Ends the branch; the root returns after the last branch ends. |
//!
//! # Jet
//!
//! The jet's rotation is the direction basis of `T - S` times native Euler
//! `(-0x400, 0, 0)` and its Q12 scale is `(x, trunc(s * m / 4), z)` with the
//! distance scale `s = trunc(length * 0x1000 / 2800)`. It keeps its full colors.
//! The dimensions `x = z = 0x2000` and `m = 1` start when the effect starts.
//! After each draw, a jet adds 1 to `m` on its ages 0..=3 and subtracts
//! `0x800` from `x` and `z` on its ages 4..=7. Jets run in start order, so the
//! jets of concurrent branches see one another's changes.
//!
//! # Splashes
//!
//! | Sprite | Native offset per axis | Q12 scale |
//! | --- | --- | --- |
//! | `BAKU1` | `[-600, 599]` | `0x1800` |
//! | `HIT1` | `[-300, 299]` | `0x2000` |
//!
//! Both play their groups once at gray 96 of 128.
//!
//! # Burst
//!
//! The burst draws 20 ticks at native `(T.x, 0, T.z)`. Its mesh is `1..8`
//! at index `age & 7`, turned by native Euler `(0x400, 0, 0)` at Q12 scale
//! `0x2800`. It keeps `min(24 * I, 255)` of 255 of its colors toward black,
//! where the intensity `I` starts at 0 when the effect starts, rises by one
//! after the draws 0..=7 and falls by one after the draws 13..=19.
//!
//! # Packed color
//!
//! The jet sets a black [packed color](crate#packed-color) before it draws, so
//! the burst mixes toward black.
//!
//! # Differences
//!
//! - (a) The original keeps the jet dimensions and the burst intensity
//!   across casts; they start fresh at each cast here.

use crate::native::{native, word, world, wrap};
use lifestream_battle::authoring::color;
use lifestream_fixed::Q12;

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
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

use crate::direction_basis;

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::sync::Arc;

/// Declares a mesh at the native descriptor multiplier 25.
const fn mesh(asset: usize, path: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        ..MeshSource::new(asset, path, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares a sprite table of `groups` groups on `OIL03` with palette row `palette`.
///
/// Rows are the table's packed palette `>> 6` minus the texture's palette origin 480.
const fn sprite(
    asset: &SpriteAssetId,
    table: &'static str,
    groups: usize,
    palette: u8,
) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette,
        ..SpriteSource::new(
            asset.0,
            table,
            SpriteTextures::Single("ff7/data/battle/oil03.tex"),
            SpriteFrames::Range {
                start: 0,
                end: groups,
            },
            EffectBlend::Additive,
        )
    })
}

/// Declares OIL's jet, burst meshes, sprite banks and its dispatch entry.
pub(crate) static OIL: EffectScript = EffectScript {
    name: "oil",
    assets: &[
        mesh(JET.0, "ff7/data/battle/special/oil/mizu.rsd"),
        mesh(1, "ff7/data/battle/special/oil/1.rsd"),
        mesh(2, "ff7/data/battle/special/oil/2.rsd"),
        mesh(3, "ff7/data/battle/special/oil/3.rsd"),
        mesh(4, "ff7/data/battle/special/oil/4.rsd"),
        mesh(5, "ff7/data/battle/special/oil/5.rsd"),
        mesh(6, "ff7/data/battle/special/oil/6.rsd"),
        mesh(7, "ff7/data/battle/special/oil/7.rsd"),
        mesh(8, "ff7/data/battle/special/oil/8.rsd"),
        sprite(&SPLASH, "ff7/data/battle/special/oil/baku1.s", 12, 2),
        sprite(&HIT, "ff7/data/battle/special/oil/hit1.s", 5, 3),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Selects the jet mesh; the burst meshes follow it.
const JET: MeshAssetId = MeshAssetId(0);
/// Selects the `BAKU1` splash bank.
const SPLASH: SpriteAssetId = SpriteAssetId(0);
/// Selects the `HIT1` hit bank.
const HIT: SpriteAssetId = SpriteAssetId(1);

/// Selects the frame whose origin is the world origin.
const WORLD: usize = 0;
/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);
/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 50;
/// Defines the number of jet draws.
const JET_TICKS: u32 = 8;
/// Defines the branch age that starts the burst.
const BURST_AGE: u32 = 15;
/// Defines the number of burst draws.
const BURST_TICKS: u32 = 20;

/// Holds a jet or burst of a recipient branch.
#[derive(Clone)]
struct Part {
    /// Branch recipient index.
    recipient: usize,
    /// Invocation age of the first draw.
    birth: u32,
    /// Native start point: the source for a jet, the ground point for a burst.
    point: IVec3,
    /// Native source-to-recipient direction basis; jets only.
    basis: Mat3,
    /// Q12 distance scale `trunc(length * 0x1000 / 2800)`; jets only.
    distance: i32,
}

/// Plays the jets, recipient splashes, bursts, shared dimensions and result reveals.
#[derive(Clone)]
struct Oil {
    /// Shared Q12 X/Z jet scale.
    width: i32,
    /// Shared jet length multiplier.
    multiplier: i32,
    /// Shared burst intensity.
    intensity: i32,
    /// Jets in start order.
    jets: Vec<Part>,
    /// Bursts in start order.
    bursts: Vec<Part>,
    /// Native recipient points captured on branch age 0, keyed by recipient index.
    targets: Vec<(usize, IVec3)>,
}

/// Supplies the start state cloned at each start.
static TEMPLATE: Oil = Oil {
    width: 0x2000,
    multiplier: 1,
    intensity: 0,
    jets: Vec::new(),
    bursts: Vec::new(),
    targets: Vec::new(),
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
            position: VectorSpread::Fixed {
                value: world(offset),
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds a one-tick mesh at native `point` with Bevy `rotation`, `scale` and display mix `mix`.
fn draw(
    mesh: MeshAssetId,
    point: IVec3,
    rotation: Quat,
    scale: Vec3,
    mix: Vec4,
) -> EffectOperation {
    EffectOperation::Mesh(MeshRecipe {
        anchor: EffectAnchor::frame(WORLD, world(point)).unshifted(),
        mesh,
        animation: MeshAnimation::Samples(Arc::new([MeshSample {
            transform: Transform {
                rotation,
                scale,
                ..Transform::IDENTITY
            },
            display_mix: mix,
            ..MeshSample::IDENTITY
        }])),
        ..MeshRecipe::DEFAULT
    })
}

impl EffectBehavior for Oil {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let now = context.age;
        if now == 0 {
            let mut root = context.branch(None, 0);
            root.start(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(WORLD),
                origin: EffectAnchor::INVOCATION,
                // A zero axis mask places the frame at the world origin; heading +Z keeps world axes.
                axes: Vec3::ZERO,
                heading: FrameHeading::Direction(Vec3::Z),
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }))?;
            root.start(EffectOperation::sound(SoundRecipe::at(
                0xd5,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )))?;
        }
        let mut operations: Vec<(usize, EffectOperation)> = Vec::new();
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age == 0 {
                let source = context
                    .source
                    .as_ref()
                    .map(|source| native(source.position));
                let target = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .map(|point| native(point.position));
                if let Some((source, target)) = source.zip(target) {
                    // The difference and its length narrow to signed words.
                    let difference = wrap(target - source);
                    let length = i32::from(difference.as_vec3().length() as i16);
                    // A vertical or zero direction collapses the jet, as the original's zero basis does.
                    let basis = direction_basis(difference.as_vec3()).unwrap_or(Mat3::ZERO);
                    self.jets.push(Part {
                        recipient,
                        birth: now,
                        point: source,
                        basis,
                        distance: word(Q12::ratio(length, 2800).0),
                    });
                    self.targets.push((recipient, target));
                }
            }
            if (5..9).contains(&age) {
                for _ in 0..2 {
                    // Native Q12 scale 0x1800 is 1.5.
                    let operation = splash(context, SPLASH, 2, 600, 1.5);
                    operations.push((recipient, operation));
                }
                // Native Q12 scale 0x2000 is 2.0.
                let operation = splash(context, HIT, 3, 300, 2.0);
                operations.push((recipient, operation));
            }
            if age == BURST_AGE {
                let target = self
                    .targets
                    .iter()
                    .find(|(owner, _)| *owner == recipient)
                    .map(|(_, target)| *target);
                if let Some(target) = target {
                    self.bursts.push(Part {
                        recipient,
                        birth: now,
                        point: IVec3::new(target.x, 0, target.z),
                        basis: Mat3::IDENTITY,
                        distance: 0,
                    });
                }
                operations.push((
                    recipient,
                    EffectOperation::sound(SoundRecipe::at(
                        0x0a,
                        EffectAnchor::recipient(PointSelection::Attachment(0)),
                    )),
                ));
            }
            if age == 40 {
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
            // A zero scale collapses the jet to nothing visible.
            if width != 0.0 && length != 0.0 {
                operations.push((
                    jet.recipient,
                    draw(
                        JET,
                        jet.point,
                        from_native_matrix(&jet.basis) * euler_yxz(IVec3::new(-0x400, 0, 0)),
                        Vec3::new(width, length, width),
                        Vec4::ZERO,
                    ),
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
        // Bursts draw in start order and change the shared intensity after each draw.
        for burst in &self.bursts {
            let Some(age) = now
                .checked_sub(burst.birth)
                .filter(|age| *age < BURST_TICKS)
            else {
                continue;
            };
            // The direct control is 12 * I.
            let kept = color::modulation(12 * self.intensity);
            operations.push((
                burst.recipient,
                draw(
                    MeshAssetId(1 + (age & 7) as usize),
                    burst.point,
                    euler_yxz(IVec3::new(0x400, 0, 0)),
                    // Native Q12 scale 0x2800 is 2.5.
                    Vec3::splat(2.5),
                    color::keep(kept),
                ),
            ));
            if age < 8 {
                self.intensity += 1;
            } else if age >= 13 {
                self.intensity -= 1;
            }
        }
        self.bursts
            .retain(|burst| now.saturating_sub(burst.birth) + 1 < BURST_TICKS);
        for (recipient, operation) in operations {
            context.branch(Some(recipient), 0).start(operation)?;
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}
