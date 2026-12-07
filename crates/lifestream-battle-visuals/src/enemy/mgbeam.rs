//! Defines MGBEAM's bolt volley from the acting enemy to each recipient.
//!
//! Beam Gun plays this effect. [`Mgbeam`] runs a branch for each result
//! recipient, starting four ticks apart. Each branch fires three bolts per tick
//! from a muzzle in front of the source and bursts hit sprites at the recipient.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Captures the muzzle frame; spawns the muzzle flash. |
//! | 0..=14 | Fires three bolts on a rotating circle around the muzzle; each flies seven eighths of the way in seven ticks. |
//! | 9..=27 | Spawns a hit sprite near the recipient each tick. |
//! | 15 | Reveals the recipient's result. |
//! | 40 | Ends the branch; the root returns after the last branch ends. |
//!
//! # Direction basis
//!
//! The volley starts at the acting enemy's attachment selector 6. Its direction
//! basis has the direction `trunc((target - source) / 8)` as Z, a horizontal X
//! `(d.z, 0, -d.x)` and Y as `Z x X`, so the bolt circle tilts with the height
//! difference. The muzzle lies 500 native units along the direction. A bolt
//! starts at local `(cos a >> 5, sin a >> 5, z)` with Q12 sines, radius 128 and
//! `z` random in `-50..50`. It draws `GAN1` at Q12 scale `0x500` with the
//! basis turned by Euler X `-0x400`, and moves by `trunc((target - muzzle) / 8)`
//! after each of its seven draws. The `HASSYA` flash is a sheet in the basis
//! turned by Euler Y `-0x400`.
//!
//! # Differences
//!
//! - The game reads the hit points of the recipient model through the selector
//!   byte of the battle's current result actor, which is a stale actor when the
//!   action has several result rows. The definition uses the recipient's own
//!   first attachment. Category: shared-buffer side effects.

use crate::native::{native_vec, world_vec};
use lifestream_fixed::Angle;

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::from_native_matrix;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        BasisFrame, EffectAnchor, EffectOperation, FrameHeading, FrameRecipe, FrameSlot,
        MeshAnimation, MeshAssetId, MeshRecipe, MeshSample, ParticleDistribution, ParticleRecipe,
        PointSelection, SoundRecipe, SpriteAssetId, SpriteBasis, SpriteChoice, SpriteOrientation,
        SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use crate::direction_basis;

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::{f32::consts::FRAC_PI_2, sync::Arc};

const MUZZLE_SOUND: u16 = 0x65;

/// Declares MGBEAM's bolt mesh, sprite banks and its dispatch entry.
pub(crate) static MGBEAM: EffectScript = EffectScript {
    name: "mgbeam",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 25 precedes world-unit conversion.
            scale: 25.0,
            ..MeshSource::new(
                0,
                "ff7/data/battle/special/mgbeam/gan1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Sprite(SpriteSource::new(
            HIT.0,
            "ff7/data/battle/special/mgbeam/hit1.s",
            SpriteTextures::Single("ff7/data/battle/special/mgbeam/hit1.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            FLASH.0,
            "ff7/data/battle/special/mgbeam/hassya.s",
            SpriteTextures::Single("ff7/data/battle/special/mgbeam/hassya.tex"),
            SpriteFrames::Range { start: 0, end: 4 },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Mgbeam = Mgbeam {
    volleys: Vec::new(),
};

/// Plays recipient-spaced bolt volleys, hit sprites and result reveals.
#[derive(Clone)]
struct Mgbeam {
    /// Volleys of the started branches, keyed by recipient index.
    volleys: Vec<(usize, Volley)>,
}

/// Identifies the recipient hit bank.
const HIT: SpriteAssetId = SpriteAssetId(0);
/// Identifies the muzzle flash bank.
const FLASH: SpriteAssetId = SpriteAssetId(1);

/// Selects the acting enemy's attachment selector that the volley starts from.
const SOURCE_SELECTOR: usize = 6;

/// Identifies the muzzle frame, whose local +Z points along the source-to-recipient line.
const MUZZLE: usize = 0;

/// Defines the number of bolts fired on each volley tick.
const ARMS: usize = 3;

/// Defines the number of volley ticks from branch age zero.
const VOLLEYS: u32 = 15;

/// Defines a bolt's display duration in battle frames.
const BOLT_TICKS: u16 = 7;

/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 40;

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

impl EffectBehavior for Mgbeam {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::at(
                    MUZZLE_SOUND,
                    source(),
                )))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age == 0 {
                let source = context
                    .source
                    .as_ref()
                    .and_then(|source| source.attachments.get(SOURCE_SELECTOR).cloned().flatten());
                let target = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .map(|point| point.position);
                if let Some(volley) = source.zip(target).and_then(|(source, target)| {
                    Volley::new(native_vec(source), native_vec(target))
                }) {
                    self.volleys.push((recipient, volley));
                }
            }
            let volley = self
                .volleys
                .iter()
                .find(|(owner, _)| *owner == recipient)
                .map(|(_, volley)| volley.clone());
            let mut operations = Vec::new();
            if let Some(volley) = volley {
                if age == 0 {
                    // Native local (0, 0, 500) along the direction is 5 world units along the
                    // line frame's +Z.
                    operations.push(EffectOperation::CaptureFrame(FrameRecipe {
                        slot: FrameSlot(MUZZLE),
                        origin: source(),
                        axes: Vec3::ONE,
                        heading: FrameHeading::Line(
                            EffectAnchor::recipient(PointSelection::Attachment(0)).unshifted(),
                        ),
                        offset: Vec3::new(0.0, 0.0, 5.0),
                        reach: None,
                        floor: false,
                    }));
                    operations.push(EffectOperation::Sprite(SpriteRecipe {
                        anchor: EffectAnchor::frame(MUZZLE, Vec3::ZERO).unshifted(),
                        // Native Q12 scale 0x2000 is 2.0.
                        scale: SpriteScale::uniform(2.0),
                        assets: SpriteChoice::Fixed(FLASH),
                        // The native sheet turns by Euler (0, -0x400, 0) in the direction basis,
                        // which converts to Bevy Ry(PI / 2). The line frame is the converted
                        // basis turned by Ry(PI), so the turn in the line frame is
                        // Ry(PI) * Ry(PI / 2) = Ry(-PI / 2).
                        orientation: SpriteOrientation::Euler {
                            basis: SpriteBasis::Frame(BasisFrame::Anchor),
                            angles: VectorSpread::Fixed {
                                value: Vec3::new(0.0, -FRAC_PI_2, 0.0),
                            },
                            rates: VectorSpread::Fixed { value: Vec3::ZERO },
                        },
                        ..SpriteRecipe::DEFAULT
                    }));
                }
                if age < VOLLEYS {
                    for arm in 0..ARMS {
                        // Native angle age * 0x200 + arm * 0x555; a Q12 sine `>> 5` gives radius 128.
                        let angle =
                            (age as f32 * 512.0 + arm as f32 * 1365.0) * Angle::RADIANS_PER_UNIT;
                        let local = Vec3::new(
                            (angle.cos() * 128.0).floor(),
                            (angle.sin() * 128.0).floor(),
                            context.random.random_range(-50..50) as f32,
                        );
                        operations.push(volley.bolt(local));
                    }
                }
            }
            if (9..28).contains(&age) {
                operations.push(EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        // The recipient anchor keeps the actor's negative extent as its camera-ray offset.
                        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                        assets: SpriteChoice::Fixed(HIT),
                        ..SpriteRecipe::DEFAULT
                    },
                    count: 1,
                    distribution: ParticleDistribution::Independent {
                        // Native offsets [-400, 399] per axis become world units at 0.01, with Y and Z negated.
                        position: VectorSpread::BoxRange {
                            min: Vec3::new(-4.0, -3.99, -3.99),
                            max: Vec3::new(3.99, 4.0, 4.0),
                        },
                        velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                    },
                    ..ParticleRecipe::DEFAULT
                }));
            }
            if age == 15 {
                operations.push(EffectOperation::RevealRecipient);
            }
            let mut branch = context.branch(Some(recipient), 0);
            branch.start_all(operations)?;
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}

/// Holds a recipient branch's direction basis and bolt motion in native units.
#[derive(Clone)]
struct Volley {
    /// Native source point, the acting enemy's attachment selector 6.
    source: Vec3,
    /// Native muzzle point: the source moved 500 units along the direction.
    muzzle: Vec3,
    /// Native direction basis: columns are the horizontal X, `Z x X` and the direction Z.
    basis: Mat3,
    /// Native bolt step per tick: `trunc((target - muzzle) / 8)` per axis.
    step: Vec3,
    /// Bolt rotation in Bevy world axes: the basis, then Euler X `-0x400`.
    rotation: Quat,
}

impl Volley {
    /// Builds the volley from native source and target points; absent when the points share X and Z.
    fn new(source: Vec3, target: Vec3) -> Option<Self> {
        // The direction is trunc((target - source) / 8) per axis before normalization.
        let basis = direction_basis(((target - source) / 8.0).trunc())?;
        // Q12 products shift right by 12, which rounds toward negative infinity.
        let muzzle = source + (basis * Vec3::new(0.0, 0.0, 500.0)).floor();
        let step = ((target - muzzle) / 8.0).trunc();
        // The Euler X turn keeps its sign in Bevy axes because the axis conversion
        // commutes with turns about X.
        let rotation = from_native_matrix(&basis) * Quat::from_rotation_x(-FRAC_PI_2);
        Some(Self {
            source,
            muzzle,
            basis,
            step,
            rotation,
        })
    }

    /// Builds a bolt that starts at native local `local` in the basis around the muzzle.
    ///
    /// The bolt draws [`BOLT_TICKS`] ticks and moves by [`Volley::step`] after each draw.
    fn bolt(&self, local: Vec3) -> EffectOperation {
        let start = self.muzzle + (self.basis * local).floor();
        let samples: Arc<[MeshSample]> = (0..BOLT_TICKS)
            .map(|tick| MeshSample {
                transform: Transform {
                    translation: world_vec(start + self.step * f32::from(tick) - self.source),
                    rotation: self.rotation,
                    // Native Q12 scale 0x500 is 0.3125.
                    scale: Vec3::splat(0.3125),
                },
                ..MeshSample::IDENTITY
            })
            .collect();
        EffectOperation::Mesh(MeshRecipe {
            anchor: source(),
            mesh: MeshAssetId(0),
            animation: MeshAnimation::Samples(samples),
            ..MeshRecipe::DEFAULT
        })
    }
}

/// Selects the acting enemy's attachment selector 6 without the camera-ray offset.
fn source() -> EffectAnchor {
    EffectAnchor::source(PointSelection::Attachment(SOURCE_SELECTOR)).unshifted()
}
