//! Defines HARI's needle volley from the acting enemy to each recipient.
//!
//! 1000 Needles, 100 Needles and Spiky Hell play this effect. [`Hari`] runs a
//! branch for each result recipient, starting four ticks apart. Each branch
//! fires thirty needles that strike the recipient, bounce off it, tumble and
//! fade.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Saves the source and recipient points and fires the needles. |
//! | 0..=8 | The needles fly an eighth of the way to the recipient per tick. |
//! | 8 | Reveals the recipient's result. |
//! | 9..=11 | Spawns a hit sprite near the recipient each tick. |
//! | 9..=25 | The needles fly off on random upward paths, tumble and fall. |
//! | 18..=25 | The needles fade. |
//! | 40 | Ends the branch; the root returns after the last branch ends. |
//!
//! # Needle motion
//!
//! Needle paths integrate in native integer units per tick from the source and
//! recipient points sampled at branch age 0, then convert to Bevy axes at the
//! battle scale. Needle `i` in `0..30` starts at a local offset with Q12 sines
//! and a random angle `r`, turned toward the recipient about Y:
//!
//! - X: `(trunc(cos(r) * i / 30) * 320) >> 12`
//! - Y: `(trunc(sin(r) * i / 30) * 320) >> 12`
//! - Z: `±(random % trunc(cos(trunc(i * 0x400 / 30)) / 6))`
//!
//! It flies with the velocity `trunc((target - source) / 8)` per axis. Each
//! needle turns by the native `Ry(yaw) * Rx(pitch)` Euler builder at Q12 scale
//! `0x600`.

use crate::native::{native_vec, world_vec};
use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::color;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId, MeshRecipe,
        MeshSample, ParticleDistribution, ParticleRecipe, PointSelection, SoundRecipe,
        SpriteAssetId, SpriteChoice, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::sync::Arc;

/// Declares HARI's needle meshes, hit sprite bank and its dispatch entry.
pub(crate) static HARI: EffectScript = EffectScript {
    name: "hari",
    assets: &[
        // Native descriptor multiplier 25 precedes world-unit conversion.
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                0,
                "ff7/data/battle/hari1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                1,
                "ff7/data/battle/hari1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        // Packed palette rows 482 match the texture's palette origin 482, giving row 0.
        EffectAsset::Sprite(SpriteSource::new(
            HIT.0,
            "ff7/data/battle/iro.s",
            SpriteTextures::Single("ff7/data/battle/iro.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&TEMPLATE),
};

/// Supplies the empty invocation state cloned at each start.
static TEMPLATE: Hari = Hari { fading: Vec::new() };

/// Plays recipient-spaced needle volleys, hit sprites and result reveals.
#[derive(Clone)]
struct Hari {
    /// Fading needle poses of each started recipient branch, keyed by recipient index.
    fading: Vec<(usize, Vec<Arc<[MeshSample]>>)>,
}

/// Identifies the recipient hit bank.
const HIT: SpriteAssetId = SpriteAssetId(0);

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Defines the number of needles of a branch.
const NEEDLES: usize = 30;

/// Defines the age of the needle draw that precedes the bounce.
const BOUNCE_AGE: u32 = 8;

/// Defines the age at which needles switch to the fading mesh.
const FADE_AGE: usize = 18;

/// Defines a needle's display duration in battle frames.
const NEEDLE_TICKS: usize = 26;

/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 40;

impl EffectBehavior for Hari {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::at(
                    0x63,
                    EffectAnchor::source(PointSelection::Attachment(0)),
                )))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            let needles = if age == 0 {
                let source = context.source.as_ref().map(|source| source.position);
                let target = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .map(|point| point.position);
                match source.zip(target) {
                    Some((source, target)) => (0..NEEDLES)
                        .map(|index| needle(index, source, target, &mut context.random))
                        .collect(),
                    None => Vec::new(),
                }
            } else {
                Vec::new()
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
                for samples in &needles {
                    branch.start(EffectOperation::Mesh(MeshRecipe {
                        anchor: EffectAnchor::saved(0),
                        mesh: MeshAssetId(0),
                        animation: MeshAnimation::Samples(samples.solid.clone()),
                        ..MeshRecipe::DEFAULT
                    }))?;
                }
                self.fading.push((
                    recipient,
                    needles.into_iter().map(|needle| needle.fading).collect(),
                ));
            }
            if age == FADE_AGE as u32 {
                let fading = self
                    .fading
                    .iter()
                    .filter(|(owner, _)| *owner == recipient)
                    .flat_map(|(_, needles)| needles);
                for samples in fading {
                    branch.start(EffectOperation::Mesh(MeshRecipe {
                        anchor: EffectAnchor::saved(0),
                        mesh: MeshAssetId(1),
                        animation: MeshAnimation::Samples(samples.clone()),
                        ..MeshRecipe::DEFAULT
                    }))?;
                }
            }
            if age == BOUNCE_AGE {
                branch.start(EffectOperation::RevealRecipient)?;
            }
            if (9..12).contains(&age) {
                branch.start(EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        // The recipient anchor keeps the actor's negative extent as its camera-ray offset.
                        anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                        // Native Q12 scale 0x3000 is 3.0.
                        scale: SpriteScale::uniform(3.0),
                        assets: SpriteChoice::Fixed(HIT),
                        ..SpriteRecipe::DEFAULT
                    },
                    count: 1,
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
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}

/// Holds a needle's sampled poses for its two meshes.
struct Needle {
    /// Poses of ages `0..18`, relative to the source point in Bevy world axes.
    solid: Arc<[MeshSample]>,
    /// Poses of ages `18..26` with the fade, relative to the source point.
    fading: Arc<[MeshSample]>,
}

/// Simulates needle `index` from `source` to `target` in Bevy world units.
fn needle(index: usize, source: Vec3, target: Vec3, random: &mut SmallRng) -> Needle {
    let (source, target) = (native_vec(source), native_vec(target));
    let difference = target - source;
    let heading = difference.x.atan2(difference.z);
    let index = index as i32;
    let angle = random.random_range(0..4096);
    // Q12 products shift right by 12, which rounds toward negative infinity.
    let radius = |sine: i32| Q12(sine * index / NEEDLES as i32).mul(320);
    let bound = q12(cos(index * 1024 / NEEDLES as i32)) / 6;
    let depth = random.random_range(0..bound.max(1)) * if random.random_bool(0.5) { 1 } else { -1 };
    let local = Vec3::new(
        radius(q12(cos(angle))) as f32,
        radius(q12(sin(angle))) as f32,
        depth as f32,
    );
    let mut position = (Quat::from_rotation_y(heading) * local).floor();
    let mut velocity = (difference / 8.0).trunc();
    let mut pitch = -1024.0 * Angle::RADIANS_PER_UNIT;
    let mut yaw = heading;
    let mut samples = Vec::with_capacity(NEEDLE_TICKS);
    for age in 0..NEEDLE_TICKS {
        // The fade control (26 - age) * 16 is a modulation byte.
        let intensity = if age < FADE_AGE {
            1.0
        } else {
            color::modulation(16 * (NEEDLE_TICKS - age) as i32)
        };
        // The native builder composes Ry(yaw) * Rx(pitch) * Rz(0). Native axes
        // convert to Bevy by a half turn about X on both sides, which keeps the X
        // turn and reverses the Y turn.
        let rotation = Quat::from_euler(EulerRot::YXZ, -yaw, pitch, 0.0);
        samples.push(MeshSample {
            transform: Transform {
                translation: world_vec(position),
                rotation,
                // Native Q12 scale 0x600 is 0.375.
                scale: Vec3::splat(0.375),
            },
            display_mix: color::keep(intensity),
            ..MeshSample::IDENTITY
        });
        if age == BOUNCE_AGE as usize {
            // The bounce replaces the velocity with magnitude 208..=306 tilted by up to 50 angle units.
            let magnitude = 208.0 + 2.0 * random.random_range(0..50) as f32;
            let tilt = Quat::from_rotation_x(
                random.random_range(-50..50) as f32 * Angle::RADIANS_PER_UNIT,
            ) * Quat::from_rotation_z(
                random.random_range(-50..50) as f32 * Angle::RADIANS_PER_UNIT,
            );
            velocity = (tilt * Vec3::new(0.0, -magnitude, 0.0)).floor();
            pitch = random.random_range(0..4096) as f32 * Angle::RADIANS_PER_UNIT;
            yaw = random.random_range(0..4096) as f32 * Angle::RADIANS_PER_UNIT;
        } else if age > BOUNCE_AGE as usize {
            pitch += 128.0 * Angle::RADIANS_PER_UNIT;
            velocity.y += 32.0;
        }
        position += velocity;
    }
    let fading = samples.split_off(FADE_AGE);
    Needle {
        solid: samples.into(),
        fading: fading.into(),
    }
}

/// Returns the cosine of a native angle in `0x1000` units per turn.
fn cos(angle: i32) -> f32 {
    Angle(angle).radians().cos()
}

/// Returns the sine of a native angle in `0x1000` units per turn.
fn sin(angle: i32) -> f32 {
    Angle(angle).radians().sin()
}

/// Converts a unit value to a rounded Q12 integer.
fn q12(value: f32) -> i32 {
    Q12::from_f32_round(value).0
}
