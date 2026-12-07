//! Defines KAMA2, six spinning sickles that circle between the acting enemy and each recipient.
//!
//! Sham Seal plays [`KAMA2`](crate::enemy::kama2::KAMA2) (enemy effect `0x38`). [`Kama2`] runs a
//! branch for each result recipient, starting four ticks apart. Each branch flashes six launch
//! sprites at the source, sends six sickles around tilted circles through the source and recipient
//! and bursts hit sprites at the recipient.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Saves the attacker's attachment selector 6 and the recipient's first attachment; starts six rising `HASSYA1` sprites and six sickles. |
//! | 0..=34 | The sickles circle the midpoint and spin a quarter turn per tick. |
//! | 14..=16 | Starts two hit sprites near the recipient each tick. |
//! | 17 | Plays common impact `0x09` at Q12 scale `0x1800` on the recipient and reveals its result. |
//! | 40 | Ends the branch; the root returns after the last branch ends. |
//!
//! Invocation age 0 plays sound `0x83` at the acting enemy.
//!
//! # Sickles
//!
//! Each circle centers on the midpoint of the saved points; its radius is
//! half their 3D distance. Its plane contains the horizontal
//! source-to-recipient heading and tilts about that heading by its own random
//! angle in `0..0x400` of `0x1000` units per turn. Each sickle starts on the
//! source side; sickles 0, 2 and 4 circle forward and sickles 1, 3 and 5
//! backward, by `0x1000 / 35` per tick. The sickle rotation is native
//! `Ry(heading) * Rz(tilt) * Ry(age * 0x400)` at Q12 scale `0x1000` with full
//! colors.
//!
//! # Sprites
//!
//! | Sprite | Placement | Q12 scale | Gray | Motion |
//! | --- | --- | --- | --- | --- |
//! | `HASSYA1` | Saved attacker point plus `[-400, 399]` per axis | `0x1600` | 64 | Native Y `-50` per tick |
//! | `HIT11`, `HIT12`, `HIT21`, `HIT22` or `HIT31` at random | Recipient's current first attachment plus `[-500, 499]` per axis | `0x3000` | 128 | None |
//!
//! Each plays its groups once.
//!
//! # Differences
//!
//! - The original reads the hit point selector and places the age-17 impact
//!   through the global single-result actor, which holds a stale actor when
//!   the action has several result rows. Lifestream uses the branch recipient
//!   (shared-state side effect).

use crate::native::velocity;
use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    color,
    recipe::{
        ActorVisual, AnchorSlot, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId,
        MeshRecipe, MeshSample, ParticleDistribution, ParticleRecipe, PointSelection, SoundRecipe,
        SpriteAssetId, SpriteChoice, SpriteColor, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::{f32::consts::TAU, sync::Arc};

/// Declares a hit sprite table of six groups on `texture` with palette row zero.
const fn hit(asset: usize, table: &'static str, texture: &'static str) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource::new(
        asset,
        table,
        SpriteTextures::Single(texture),
        SpriteFrames::Range { start: 0, end: 6 },
        EffectBlend::Additive,
    ))
}

/// Declares KAMA2's sickle mesh, sprite banks and its dispatch entry.
///
/// The sickle loads from the battle directory. Palette rows are each table's
/// packed palette `>> 6` minus the palette origin 480: `0x7988` gives row 6
/// for `HASSYA1` and `0x7808` gives row 0 for the hits.
pub(crate) static KAMA2: EffectScript = EffectScript {
    name: "kama2",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 25 precedes world-unit conversion.
            scale: 25.0,
            ..MeshSource::new(
                SICKLE.0,
                "ff7/data/battle/kama2.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        EffectAsset::Sprite(SpriteSource {
            palette: LAUNCH_PALETTE,
            ..SpriteSource::new(
                LAUNCH.0,
                "ff7/data/battle/special/kama2/hassya1.s",
                SpriteTextures::Single("ff7/data/battle/special/kama2/kama03.tex"),
                SpriteFrames::Range { start: 0, end: 8 },
                EffectBlend::Additive,
            )
        }),
        hit(
            1,
            "ff7/data/battle/special/kama2/hit11.s",
            "ff7/data/battle/special/kama2/kama00.tex",
        ),
        hit(
            2,
            "ff7/data/battle/special/kama2/hit12.s",
            "ff7/data/battle/special/kama2/kama00.tex",
        ),
        hit(
            3,
            "ff7/data/battle/special/kama2/hit21.s",
            "ff7/data/battle/special/kama2/kama00.tex",
        ),
        hit(
            4,
            "ff7/data/battle/special/kama2/hit22.s",
            "ff7/data/battle/special/kama2/kama00.tex",
        ),
        hit(
            5,
            "ff7/data/battle/special/kama2/hit31.s",
            "ff7/data/battle/special/kama2/kama01.tex",
        ),
    ],
    entries: &EffectScriptEntry::start(&Kama2),
};

/// Plays recipient-spaced sickle orbits, launch and hit sprites and result reveals.
#[derive(Clone, Copy)]
struct Kama2;

/// Selects the sickle mesh.
const SICKLE: MeshAssetId = MeshAssetId(0);
/// Selects the launch sprite bank.
const LAUNCH: SpriteAssetId = SpriteAssetId(0);
/// Defines the launch palette row.
const LAUNCH_PALETTE: u8 = 6;
/// Lists the hit sprite banks chosen at random.
const HITS: &[SpriteAssetId] = &[
    SpriteAssetId(1),
    SpriteAssetId(2),
    SpriteAssetId(3),
    SpriteAssetId(4),
    SpriteAssetId(5),
];
/// Identifies the branch slot of the saved attacker point.
const SOURCE: usize = 0;
/// Identifies the branch slot of the saved recipient point.
const TARGET: usize = 1;
/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);
/// Defines the number of sickle draws.
const ORBIT_TICKS: u16 = 35;
/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 40;

impl EffectBehavior for Kama2 {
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
            let mut operations = Vec::new();
            if age == 0 {
                operations.push(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(SOURCE),
                    anchor: EffectAnchor::source(PointSelection::Attachment(6)),
                });
                operations.push(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(TARGET),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                });
                let source = context
                    .source
                    .as_ref()
                    .and_then(|source| source.attachments.get(6).cloned().flatten());
                let target = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .map(|point| point.position);
                for index in 0..6 {
                    // Native tilt random & 0x3ff uses 0x1000 units per turn.
                    let tilt =
                        context.random.random_range(0..0x400) as f32 * Angle::RADIANS_PER_UNIT;
                    let direction = if index % 2 == 0 { 1.0 } else { -1.0 };
                    let samples = source
                        .zip(target)
                        .and_then(|(source, target)| orbit(source, target, tilt, direction));
                    if let Some(samples) = samples {
                        // The midpoint anchor carries the orbit offsets in world axes.
                        operations.push(EffectOperation::Mesh(MeshRecipe {
                            anchor: EffectAnchor::between(SOURCE, TARGET, 0.5),
                            mesh: SICKLE,
                            animation: MeshAnimation::Samples(samples),
                            ..MeshRecipe::DEFAULT
                        }));
                    }
                }
                operations.push(EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        anchor: EffectAnchor::saved(SOURCE).unshifted(),
                        // Native Q12 scale 0x1600 is 1.375.
                        scale: SpriteScale::uniform(1.375),
                        color: SpriteColor::gray(color::modulation(64)),
                        assets: SpriteChoice::Fixed(LAUNCH),
                        palettes: SpriteChoice::Fixed(LAUNCH_PALETTE),
                        ..SpriteRecipe::DEFAULT
                    },
                    count: 6,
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
                }));
            }
            if (14..17).contains(&age) {
                operations.push(EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)).unshifted(),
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
                }));
            }
            if age == 17 {
                operations.push(EffectOperation::ActorVisual(ActorVisual::recipient_impact(
                    0x09, 0x1800,
                )));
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

/// Samples a sickle's orbit poses relative to the midpoint of `source` and `target`.
///
/// Positions use Bevy world units; `tilt` is in radians and `direction` is 1
/// or -1. Returns `None` when the points share world X and Z, which leaves the
/// heading undefined.
fn orbit(source: Vec3, target: Vec3, tilt: f32, direction: f32) -> Option<Arc<[MeshSample]>> {
    let forward = Vec3::new(target.x - source.x, 0.0, target.z - source.z).try_normalize()?;
    // Native local X, Y and Z map to the heading's right, world down and the heading.
    let right = Vec3::new(-forward.z, 0.0, forward.x);
    let basis = Mat3::from_cols(right, Vec3::NEG_Y, forward);
    let tilted = basis * Mat3::from_rotation_z(tilt);
    // The radius is half the truncated native 3D distance, in world units.
    let distance = (source.distance(target) / BATTLE_SCALE).floor() as i32;
    let radius = (distance >> 1) as f32 * BATTLE_SCALE;
    Some(
        (0..ORBIT_TICKS)
            .map(|step| {
                // Native phase trunc(p * 0x1000 / 35) + 0x800, with p = ±step, uses 0x1000 units per turn.
                let phase = i32::from(step) * direction as i32;
                let angle = (Q12::ratio(phase, 35).0 as f32 + 2048.0) * Angle::RADIANS_PER_UNIT;
                let local = Vec3::new(angle.sin() * radius, 0.0, angle.cos() * radius);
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
