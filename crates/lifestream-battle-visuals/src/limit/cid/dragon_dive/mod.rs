//! Defines Dragon Dive's six dives, their explosions and rising sparks.
//!
//! [`DragonDive`] runs a single timeline. It launches a dive for each of the
//! first six result occurrences, 28 frames apart. Each dive places the acting
//! actor in front of the occurrence's actor, reveals the result and starts an
//! explosion on the ground below that actor. The actor stream owns the jump
//! and dive motions.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Samples the acting actor's pose and every occurrence's base position. |
//! | 54 | Plays sound `0x30` at the acting actor. |
//! | 70 + 28 n | Dive n: places the acting actor's base position for 28 frames at the occurrence's extent plus 3500 native units from the occurrence's base position, on the side of the acting actor's start, facing the occurrence's actor. |
//! | 80 + 28 n | Reveals occurrence n, plays common impact `0x23` on its actor and sound `0x15a`. |
//! | 85 + 28 n | Starts the fifteen-frame `EXPLO_1` explosion, which morphs between two vertex tables ([`data`]), and its additive red and blue screen tint ([`tint`]); plays sound `0xfa`; the explosion births a rising `JO_A` spark on each of its first ten frames. |
//! | 240 | Ends the effect. |

use crate::native::velocity;
use lifestream_battle::authoring::asset::{palette_row, EffectBlend, MeshBlend};
use lifestream_battle::authoring::color;
use lifestream_fixed::Angle;

use lifestream_battle::authoring::{
    asset::{
        EffectAsset, MeshMorph, MeshSource, QuadSource, SpriteFrames, SpriteSource, SpriteTextures,
    },
    behavior::{EffectBehavior, EffectContext, EffectSource, Flow},
    recipe::{
        ActorVisual, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId, MeshMotion,
        MeshRecipe, MeshSample, ParticleDistribution, ParticleRecipe, PointSelection, ScreenOrigin,
        SoundRecipe, SpriteAssetId, SpriteChoice, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;

/// Declares the explosion mesh, the spark bank and the dispatch entry.
pub(crate) static DRAGON_DIVE: EffectScript = EffectScript {
    name: "dragon_dive",
    assets: &[
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 400 precedes world-unit conversion.
            scale: 400.0,
            morph: Some(MeshMorph::Cycle(&TABLES)),
            ..MeshSource::new(
                0,
                "ff7/data/battle/limit3/d_dive/explo_1.rsd",
                MeshBlend::Source,
            )
        }),
        EffectAsset::Sprite(SpriteSource {
            palette: SPARK_PALETTE,
            ..SpriteSource::new(
                0,
                "ff7/data/battle/limit3/d_dive/jo_a.s",
                SpriteTextures::Single("ff7/data/battle/seffect1.tex"),
                SpriteFrames::Range { start: 0, end: 8 },
                EffectBlend::Additive,
            )
        }),
        EffectAsset::Quad(QuadSource::viewport(
            MeshAssetId(OVERLAY),
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&DRAGON_DIVE_START),
};

mod data;

/// Lists the explosion's base and raised vertex tables; shape weight one shows the raised table.
static TABLES: [&[[i16; 3]]; 2] = [&data::SHAPES[0], &data::SHAPES[1]];

/// Supplies the state cloned at each Dragon Dive invocation.
static DRAGON_DIVE_START: DragonDive = DragonDive {
    origin: None,
    recipients: Vec::new(),
};

/// Launches the dives and plays their explosions.
///
/// Action bindings must supply at least one result occurrence with a checked attachment.
#[derive(Clone)]
struct DragonDive {
    /// Acting actor's pose at age 0.
    origin: Option<EffectSource>,
    /// Occurrence actors' base placements and extents at age 0, in occurrence order.
    recipients: Vec<(Vec3, f32)>,
}

/// Identifies the screen tint quad.
const OVERLAY: usize = 1;

/// Defines the `JO_A` spark palette row of stage page `seffect1`.
const SPARK_PALETTE: u8 = palette_row(0x79c7);

/// Lists the dive start ages.
const DIVES: [u32; 6] = [70, 98, 126, 154, 182, 210];

/// Defines the dive duration in battle frames.
const DIVE_TICKS: u16 = 28;

/// Defines the dive age that reveals the occurrence.
const REVEAL_AGE: u32 = 10;

/// Defines the dive age that starts the explosion.
const EXPLOSION_AGE: u32 = 15;

/// Defines the explosion duration in battle frames.
const EXPLOSION_TICKS: u32 = 15;

/// Defines the age that ends the effect.
const END_AGE: u32 = 240;

/// Defines the dive distance beyond the occurrence's extent: native 3500 units are 35 world units.
const DIVE_DISTANCE: f32 = 3500.0 * BATTLE_SCALE;

/// Returns the explosion's native Q12 X/Z and Y scales at explosion age `age`.
///
/// Both start at 2000. Ages 5..=9 add 400 to Y after their draw; ages
/// 10..=14 subtract 400 from X/Z and add 200 to Y after their draw.
fn explosion_scale(age: u32) -> Vec3 {
    let width = 2000.0 - 400.0 * age.saturating_sub(10) as f32;
    let height =
        2000.0 + 400.0 * (age.clamp(5, 10) - 5) as f32 + 200.0 * age.saturating_sub(10) as f32;
    Vec3::new(width, height, width) / 4096.0
}

/// Returns the explosion's screen tint at explosion age `age`: raw red and blue bytes over 255.
///
/// Both channels draw before they change: they rise by 24 per frame on ages
/// 0..=4, red falls by 24 on ages 5..=9 and blue on ages 10..=14.
fn tint(age: u32) -> Vec4 {
    let rise = 24 * age.min(5);
    let red = rise - 24 * age.saturating_sub(5).min(5);
    let blue = rise - 24 * age.saturating_sub(10).min(5);
    Vec4::new(color::flat(red as i32), 0.0, color::flat(blue as i32), 1.0)
}

impl EffectBehavior for DragonDive {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            self.origin = context.source.clone();
            self.recipients = context
                .recipient_points
                .iter()
                .map(|recipient| {
                    recipient
                        .as_ref()
                        .map(|recipient| (recipient.placement, recipient.extent))
                        .context("dragon dive requires each occurrence's attachment")
                })
                .collect::<Result<_>>()?;
        }
        let source = EffectAnchor::source(PointSelection::Attachment(0));
        if age == 54 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::at(
                    0x30,
                    source.clone(),
                )))?;
        }
        for (dive, start) in DIVES.iter().enumerate() {
            let Some(local) = age.checked_sub(*start) else {
                continue;
            };
            let Some((target, extent)) = self.recipients.get(dive).cloned() else {
                continue;
            };
            let mut branch = context.branch(Some(dive), 0);
            if local == 0 {
                let origin = self
                    .origin
                    .clone()
                    .context("dragon dive requires the acting actor's attachment")?;
                // The dive position lies on the ground at the occurrence's extent plus
                // 3500 native units from its base position, toward the acting actor's
                // base position at age 0.
                let away = Vec3::new(
                    origin.placement.x - target.x,
                    0.0,
                    origin.placement.z - target.z,
                )
                .try_normalize()
                .unwrap_or(Vec3::Z);
                let position = Vec3::new(target.x, 0.0, target.z) + away * (extent + DIVE_DISTANCE);
                let offset = position - origin.placement * Vec3::new(1.0, 0.0, 1.0);
                let facing = super::super::turn_toward(&origin.rotation, -away);
                if let Some(recipe) = super::super::place_source(offset, facing, DIVE_TICKS) {
                    branch.start(EffectOperation::StageActors(recipe))?;
                }
            }
            if local == REVEAL_AGE {
                branch.start(EffectOperation::RevealRecipient)?;
                branch.start(EffectOperation::ActorVisual(ActorVisual::recipient_impact(
                    0x23, 0x1000,
                )))?;
                branch.start(EffectOperation::sound(SoundRecipe::at(
                    0x15a,
                    source.clone(),
                )))?;
            }
            let ground = EffectAnchor::recipient(PointSelection::Attachment(0)).ground();
            if local == EXPLOSION_AGE {
                branch.start(EffectOperation::sound(SoundRecipe::at(
                    0xfa,
                    source.clone(),
                )))?;
                let samples: Vec<_> = (0..EXPLOSION_TICKS)
                    .map(|age| MeshSample {
                        transform: Transform::from_scale(explosion_scale(age)),
                        // Each draw on ages 0..=4 shows the shape phase of the following frame.
                        shape: (age + 1).min(5) as f32 / 5.0,
                        ..MeshSample::IDENTITY
                    })
                    .collect();
                branch.start(EffectOperation::Mesh(MeshRecipe {
                    mesh: MeshAssetId(0),
                    anchor: ground.clone(),
                    animation: MeshAnimation::Samples(samples.into()),
                    ..MeshRecipe::DEFAULT
                }))?;
                branch.start(EffectOperation::Mesh(MeshRecipe {
                    mesh: MeshAssetId(OVERLAY),
                    motion: Some(MeshMotion::Screen(ScreenOrigin::CENTER)),
                    animation: MeshAnimation::Samples(
                        (0..EXPLOSION_TICKS)
                            .map(|age| MeshSample {
                                display_mix: tint(age),
                                ..MeshSample::IDENTITY
                            })
                            .collect(),
                    ),
                    ..MeshRecipe::DEFAULT
                }))?;
            }
            if (EXPLOSION_AGE..EXPLOSION_AGE + 10).contains(&local) {
                let angle = context.random.random_range(0..0x1000) as f32 * Angle::RADIANS_PER_UNIT;
                let height = context.random.random_range(0..1000) as f32;
                // Native offset (1500 sin, -(random % 1000), 1500 cos) converts to
                // Bevy (15 sin, (random % 1000) * 0.01, -15 cos).
                let offset = Vec3::new(
                    15.0 * angle.sin(),
                    height * BATTLE_SCALE,
                    -15.0 * angle.cos(),
                );
                context
                    .branch(Some(dive), 0)
                    .start(EffectOperation::ParticleBurst(ParticleRecipe {
                        sprite: SpriteRecipe {
                            assets: SpriteChoice::Fixed(SpriteAssetId(0)),
                            palettes: SpriteChoice::Fixed(SPARK_PALETTE),
                            anchor: ground.unshifted(),
                            // Native Q12 scale 0x4000 is 4.0.
                            scale: SpriteScale::uniform(4.0),
                            ..SpriteRecipe::DEFAULT
                        },
                        distribution: ParticleDistribution::Independent {
                            position: VectorSpread::Fixed { value: offset },
                            // The native rise of -400 per frame points up.
                            velocity: VectorSpread::Fixed {
                                value: velocity(IVec3::new(0, -400, 0)),
                            },
                        },
                        ..ParticleRecipe::DEFAULT
                    }))?;
            }
        }
        Ok(Flow::until(age >= END_AGE))
    }
}
