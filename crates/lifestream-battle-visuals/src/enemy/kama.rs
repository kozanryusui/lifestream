//! Defines KAMA's spinning sickle that circles from the acting enemy around each recipient.
//!
//! Flying Sickle plays this effect. [`Kama`] runs a branch for each result
//! recipient, starting four ticks apart. Each branch flashes a launch sprite at
//! the source, sends a spinning sickle around a tilted circle through the
//! source and recipient and bursts hit sprites at the recipient.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Saves the source and recipient points; spawns the rising launch sprite and the sickle. |
//! | 0..=34 | The sickle circles the midpoint once and spins a quarter turn per tick. |
//! | 14..=16 | Spawns two hit sprites near the recipient each tick. |
//! | 17 | Plays common impact `0x09` on the recipient and reveals its result. |
//! | 40 | Ends the branch; the root returns after the last branch ends. |
//!
//! # Orbit
//!
//! The circle centers on the midpoint of the source and recipient points; its
//! radius is half their distance. Its plane contains the horizontal
//! source-to-recipient heading and tilts about that heading by a random angle
//! in `0..0x400` of `0x1000` units per turn. The sickle starts on the source
//! side. Native local axes map to Bevy as X to the heading's right, Y to world
//! down and Z to the heading.
//!
//! # Differences
//!
//! - The game places the age-17 impact at the global single-result recipient,
//!   which holds a stale actor when the action has several result rows. The
//!   definition places it at the branch recipient (shared-state side effect).

use crate::native::velocity;
use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        ActorVisual, AnchorSlot, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId,
        MeshRecipe, MeshSample, ParticleDistribution, ParticleRecipe, PointSelection, SoundRecipe,
        SpriteAssetId, SpriteChoice, SpriteColor, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::{f32::consts::TAU, sync::Arc};

/// Declares a hit sprite table on the given texture with palette row zero and six groups.
const fn hit(asset: usize, table: &'static str, texture: &'static str) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource::new(
        asset,
        table,
        SpriteTextures::Single(texture),
        SpriteFrames::Range { start: 0, end: 6 },
        EffectBlend::Additive,
    ))
}

/// Declares KAMA's sickle mesh, sprite banks and its dispatch entry.
///
/// Palette rows are each table's packed palette `>> 6` minus the texture's
/// palette origin 480.
pub(crate) static KAMA: EffectScript = EffectScript {
    name: "kama",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 25 precedes world-unit conversion.
            scale: 25.0,
            ..MeshSource::new(
                0,
                "ff7/data/battle/kama1.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        // Packed palette rows 481 give row 1.
        EffectAsset::Sprite(SpriteSource {
            palette: LAUNCH_PALETTE,
            ..SpriteSource::new(
                LAUNCH.0,
                "ff7/data/battle/special/kama/hassya.s",
                SpriteTextures::Single("ff7/data/battle/special/kama/kama03.tex"),
                SpriteFrames::Range { start: 0, end: 8 },
                EffectBlend::Additive,
            )
        }),
        hit(
            1,
            "ff7/data/battle/special/kama/hit11.s",
            "ff7/data/battle/special/kama/kama00.tex",
        ),
        hit(
            2,
            "ff7/data/battle/special/kama/hit12.s",
            "ff7/data/battle/special/kama/kama00.tex",
        ),
        hit(
            3,
            "ff7/data/battle/special/kama/hit21.s",
            "ff7/data/battle/special/kama/kama00.tex",
        ),
        hit(
            4,
            "ff7/data/battle/special/kama/hit22.s",
            "ff7/data/battle/special/kama/kama00.tex",
        ),
        hit(
            5,
            "ff7/data/battle/special/kama/hit31.s",
            "ff7/data/battle/special/kama/kama01.tex",
        ),
    ],
    entries: &EffectScriptEntry::start(&Kama),
};

/// Plays recipient-spaced sickle orbits, hit sprites and result reveals.
#[derive(Clone, Copy)]
struct Kama;

/// Identifies the launch sprite bank.
const LAUNCH: SpriteAssetId = SpriteAssetId(0);

/// Selects the launch palette row.
const LAUNCH_PALETTE: u8 = 1;

/// Lists the hit sprite banks chosen at random.
const HITS: &[SpriteAssetId] = &[
    SpriteAssetId(1),
    SpriteAssetId(2),
    SpriteAssetId(3),
    SpriteAssetId(4),
    SpriteAssetId(5),
];

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Defines the number of orbit steps; the sickle draws steps `0..35` and skips the closing point.
const ORBIT_TICKS: u16 = 35;

/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 40;

impl EffectBehavior for Kama {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::at(
                    0x83,
                    EffectAnchor::source(PointSelection::Attachment(0)),
                )))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let orbit = if age == 0 {
                let source = context.source.as_ref().map(|source| source.position);
                let target = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .map(|point| point.position);
                // Native tilt random % 0x400 uses 0x1000 units per turn.
                let tilt = context.random.random_range(0.0..TAU / 4.0);
                source
                    .zip(target)
                    .and_then(|(source, target)| orbit(source, target, tilt))
            } else {
                None
            };
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                // Both ends use the actors' target selectors.
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(0),
                    anchor: EffectAnchor::source(PointSelection::Attachment(0)),
                })?;
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(1),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                })?;
                branch.start(EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        anchor: EffectAnchor::saved(0),
                        // Native Q12 scale 0x1600 is 1.375.
                        scale: SpriteScale::uniform(1.375),
                        color: SpriteColor::gray(color::modulation(64)),
                        assets: SpriteChoice::Fixed(LAUNCH),
                        palettes: SpriteChoice::Fixed(LAUNCH_PALETTE),
                        ..SpriteRecipe::DEFAULT
                    },
                    count: 1,
                    distribution: ParticleDistribution::Independent {
                        // Native offsets [-400, 399] per axis become world units at 0.01, with Y and Z negated.
                        position: VectorSpread::BoxRange {
                            min: Vec3::new(-4.0, -3.99, -3.99),
                            max: Vec3::new(3.99, 4.0, 4.0),
                        },
                        // Native Y -50 per tick rises.
                        velocity: VectorSpread::Fixed {
                            value: velocity(IVec3::new(0, -50, 0)),
                        },
                    },
                    ..ParticleRecipe::DEFAULT
                }))?;
                if let Some(samples) = orbit {
                    // The midpoint anchor carries the orbit offsets in world axes.
                    branch.start(EffectOperation::Mesh(MeshRecipe {
                        anchor: EffectAnchor::between(0, 1, 0.5),
                        mesh: MeshAssetId(0),
                        animation: MeshAnimation::Samples(samples),
                        ..MeshRecipe::DEFAULT
                    }))?;
                }
            }
            if (14..17).contains(&age) {
                branch.start(EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        anchor: EffectAnchor::saved(1),
                        // Native Q12 scale 0x3000 is 3.0.
                        scale: SpriteScale::uniform(3.0),
                        assets: SpriteChoice::Random(HITS),
                        ..SpriteRecipe::DEFAULT
                    },
                    count: 2,
                    distribution: ParticleDistribution::Independent {
                        // Native offsets [-500, 499] per axis become world units at 0.01, with Y and Z negated.
                        position: VectorSpread::BoxRange {
                            min: Vec3::new(-5.0, -4.99, -4.99),
                            max: Vec3::new(4.99, 5.0, 5.0),
                        },
                        velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                    },
                    ..ParticleRecipe::DEFAULT
                }))?;
            }
            if age == 17 {
                branch.start(EffectOperation::ActorVisual(ActorVisual::recipient_impact(
                    0x09, 0x1000,
                )))?;
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}

/// Samples the sickle's orbit poses relative to the midpoint of `source` and `target`.
///
/// Positions use Bevy world units; `tilt` is in radians. Returns `None` when
/// the points share world X and Z, which leaves the heading undefined.
fn orbit(source: Vec3, target: Vec3, tilt: f32) -> Option<Arc<[MeshSample]>> {
    let forward = Vec3::new(target.x - source.x, 0.0, target.z - source.z).try_normalize()?;
    // Native local X, Y and Z map to the heading's right, world down and the heading.
    let right = Vec3::new(-forward.z, 0.0, forward.x);
    let basis = Mat3::from_cols(right, Vec3::NEG_Y, forward);
    let tilted = basis * Mat3::from_rotation_z(tilt);
    let radius = source.distance(target) / 2.0;
    Some(
        (0..ORBIT_TICKS)
            .map(|step| {
                // Native phase trunc(step * 0x1000 / 35) + 0x800 uses 0x1000 units per turn.
                let phase = (Q12::ratio(u32::from(step) as i32, 35).0 as f32 + 2048.0)
                    * Angle::RADIANS_PER_UNIT;
                let local = Vec3::new(phase.sin() * radius, 0.0, phase.cos() * radius);
                // The sickle spins 0x400 per tick about its local Y within the orbit plane.
                let spin = Mat3::from_rotation_y(f32::from(step) * TAU / 4.0);
                // Geometry converts native local (x, y, z) to Bevy (x, -y, -z), a half turn about X.
                let rotation = tilted * spin * Mat3::from_rotation_x(TAU / 2.0);
                MeshSample {
                    transform: Transform {
                        translation: tilted * local,
                        rotation: Quat::from_mat3(&rotation),
                        scale: Vec3::ONE,
                    },
                    ..MeshSample::IDENTITY
                }
            })
            .collect(),
    )
}
