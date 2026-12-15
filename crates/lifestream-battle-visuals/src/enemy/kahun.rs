//! Defines KAHUN, a pollen stream from the acting enemy to each recipient.
//!
//! [`Kahun`] runs a branch for each result recipient, starting four ticks apart. Effect `0x3e`
//! (Sleep Scales, Pollen, Confu-scales, Big Pollen) leaves from the acting enemy's attachment
//! selector 8. Effect `0x7b` ([`KAHUN_9`](crate::enemy::kahun::KAHUN_9)) has no scene attack; it
//! plays the same tree from attachment selector 9. The root plays sound `0x69` at the acting enemy
//! on age 0.
//!
//! # Recipient branch timeline
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 0 | Saves the attacker and recipient points and starts the `SUNA2` cone. |
//! | 0..=44 | Draws the `SUNA2` cone and the `KEMU` haze. |
//! | 1..=24 | Emits eight pollen dots each tick. |
//! | 33..=43 | Spawns two `BAKU1` bursts near the recipient each tick. |
//! | 40 | Reveals the recipient's result. |
//! | 50 | Ends the branch; the root returns after the last branch ends. |
//!
//! # Pollen dots
//!
//! Each dot has a radius `random & 511`, an angle `random & 4095` and an age.
//! After the draw of a tick every dot turns by `-128` angle units and ages by
//! one, and dots retire at age 25, so a dot draws on ages `1..=24`. A dot of
//! age `a` and radius `r` at angle `t` sits at the native radial offset
//! `x = (trunc(cos(t) * r * a / 20) * (e + 256)) >> 20` (Y with `sin`),
//! where the expansion `e` is eight times the emitter age. The offset plane
//! turns about native Y by the heading toward the recipient and moves by
//! `a` times the horizontal step `trunc((recipient - attacker) / 20)`. Dots
//! draw additively as one-window-pixel corner triangles of raw RGB
//! `(104, 104, 0)` through age 17, then 13 less per age.
//!
//! # Cone and haze
//!
//! The `SUNA2` cone sits at the attacker point with native angles
//! `(-age * 128, heading - 0x400, 0x400)`. Its X/Z scale is
//! `((age * 8 + 256) * 0x1a00) >> 8` and its Y scale
//! `trunc(distance * 0x1500 / 0xaf0)`, both Q12, with the horizontal
//! distance to the recipient. Its control word is the intensity times 16,
//! where the intensity rises by one after the draws of ages `0..=7` and falls
//! by one after the draws of ages `38..=44`.
//!
//! The `KEMU` haze draws in camera axes at native `(6a, -100 + 6a, 2000)`
//! on age `a`, at Q12 scale `0xf00`, with gray `12` times its own intensity,
//! which follows the cone's rule.
//!
//! # Allowed differences
//!
//! - Shared-buffer side effects (category: shared-buffer side effects). The
//!   original keeps one pool of 200 dots and one cone intensity for every
//!   branch: a later branch clears the dots of earlier branches, every emitter
//!   draws and ages every dot, and overlapping cones add up their intensity.
//!   Lifestream gives every branch its own dots and intensity.

use crate::native::{native, word, world_vec};
use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId, MeshRecipe,
        MeshSample, ParticleDistribution, ParticleRecipe, PointParticle, PointRecipe,
        PointSelection, PointShape, SoundRecipe, SpriteAssetId, SpriteChoice, SpriteColor,
        SpritePlayback, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_fixed::{Angle, Q12};

use anyhow::Result;
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::sync::Arc;

/// Declares the KAHUN pollen stream from the attacker's attachment selector 8.
pub(crate) static KAHUN: EffectScript = EffectScript {
    name: "kahun",
    assets: &ASSETS,
    entries: &EffectScriptEntry::start(&KAHUN_START),
};

/// Declares the KAHUN pollen stream from the attacker's attachment selector 9.
pub(crate) static KAHUN_9: EffectScript = EffectScript {
    name: "kahun_9",
    assets: &ASSETS,
    entries: &EffectScriptEntry::start(&KAHUN_9_START),
};

/// Supplies the selector-8 state cloned at each invocation.
static KAHUN_START: Kahun = Kahun {
    attacker: 8,
    streams: Vec::new(),
};

/// Supplies the selector-9 state cloned at each invocation.
static KAHUN_9_START: Kahun = Kahun {
    attacker: 9,
    streams: Vec::new(),
};

/// Lists the `SUNA2` cone with native geometry multiplier 25 and descriptor
/// flags `0xb1` (additive), and the `BAKU1` and `KEMU` banks.
static ASSETS: [EffectAsset; 3] = [
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        ..MeshSource::new(
            0,
            "ff7/data/battle/special/kahun/suna2.rsd",
            MeshBlend::Fixed(EffectBlend::Additive),
        )
    }),
    EffectAsset::Sprite(SpriteSource {
        palette: BAKU_PALETTE,
        ..SpriteSource::new(
            BAKU.0,
            "ff7/data/battle/special/kahun/baku1.s",
            SpriteTextures::Single("ff7/data/battle/kafun03.tex"),
            SpriteFrames::Range { start: 0, end: 16 },
            EffectBlend::Additive,
        )
    }),
    EffectAsset::Sprite(SpriteSource {
        palette: KEMU_PALETTE,
        ..SpriteSource::new(
            KEMU.0,
            "ff7/data/battle/special/kahun/kemu.s",
            SpriteTextures::Single("ff7/data/battle/kafun01.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )
    }),
];

/// Identifies the recipient burst bank.
const BAKU: SpriteAssetId = SpriteAssetId(0);

/// Identifies the camera haze bank.
const KEMU: SpriteAssetId = SpriteAssetId(1);

/// Selects the `BAKU1` palette row: packed palette `0x78c8 >> 6 = 483` minus the palette origin 480.
const BAKU_PALETTE: u8 = 3;

/// Selects the `KEMU` palette row: packed palette `0x7848 >> 6 = 481` minus the palette origin 480.
const KEMU_PALETTE: u8 = 1;

/// Starts [recipient branches](crate#recipient-branches) four ticks apart.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(4);

/// Defines the [recipient branch](crate#recipient-branches) length in ticks.
const BRANCH_TICKS: u32 = 50;

/// Defines the cone and haze lifetime in ticks.
const CONE_TICKS: u32 = 45;

/// Slot of the saved attacker point.
const ATTACKER_SLOT: usize = 0;

/// Slot of the saved recipient point.
const RECIPIENT_SLOT: usize = 1;

/// Plays recipient-spaced pollen streams, bursts and result reveals.
#[derive(Clone)]
struct Kahun {
    /// Definition-owned attacker attachment selector that the stream leaves from.
    attacker: usize,
    /// Invocation-owned dot emitters per recipient, created at branch age 0.
    streams: Vec<Option<Stream>>,
}

/// Holds a recipient's dot emitter state in native units.
#[derive(Clone)]
struct Stream {
    /// Native heading toward the recipient in angle units.
    heading: i32,
    /// Native horizontal step per dot age, X and Z.
    step: IVec2,
    /// Active dots as radius, angle in angle units and age.
    dots: Vec<(i32, i32, i32)>,
}

impl EffectBehavior for Kahun {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::at(
                    0x69,
                    EffectAnchor::source(PointSelection::Attachment(0)),
                )))?;
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if self.streams.len() <= recipient {
                self.streams.resize(recipient + 1, None);
            }
            let mut cone = None;
            if age == 0 {
                let source = context
                    .source
                    .as_ref()
                    .and_then(|source| source.attachments.get(self.attacker).cloned().flatten());
                let target = context
                    .recipient_points
                    .get(recipient)
                    .and_then(|point| point.as_ref())
                    .map(|point| point.position);
                if let Some((source, target)) = source.zip(target) {
                    let difference = native(target - source).with_y(0);
                    let heading = ((difference.x as f32).atan2(difference.z as f32)
                        / Angle::RADIANS_PER_UNIT)
                        .round() as i32;
                    // Each component narrows to sixteen bits before squaring.
                    let dx = word(difference.x);
                    let dz = word(difference.z);
                    let distance = ((dx * dx + dz * dz) as f32).sqrt() as i32;
                    cone = Some(cone_mesh(heading, distance * 0x1500 / 0xaf0));
                    if let Some(stream) = self.streams.get_mut(recipient) {
                        *stream = Some(Stream {
                            heading,
                            step: IVec2::new(difference.x / 20, difference.z / 20),
                            dots: Vec::new(),
                        });
                    }
                }
            }
            let dots = match self.streams.get_mut(recipient) {
                Some(Some(stream)) => emit(stream, age, &mut context.random),
                _ => Vec::new(),
            };
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(ATTACKER_SLOT),
                    anchor: EffectAnchor::source(PointSelection::Attachment(self.attacker)),
                })?;
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(RECIPIENT_SLOT),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                })?;
                if let Some(cone) = cone {
                    branch.start(EffectOperation::Mesh(cone))?;
                }
            }
            if !dots.is_empty() {
                branch.start(EffectOperation::Points(PointRecipe {
                    shape: PointShape::Corner(0.5),
                    ..PointRecipe::new(EffectAnchor::saved(ATTACKER_SLOT).unshifted(), dots.into())
                }))?;
            }
            if age < CONE_TICKS {
                let gray = color::modulation((12 * intensity(age)) as i32);
                // Native camera axes (x right, y down, z forward) become
                // Bevy view axes (x, -y, -z) at 0.01. The haze fills the 4:3
                // screen; the cover anchor widens it to wider windows.
                let step = (6 * age) as f32;
                branch.start(EffectOperation::Sprite(SpriteRecipe {
                    anchor: EffectAnchor::view_cover(
                        Vec3::new(step, 100.0 - step, -2000.0) * BATTLE_SCALE,
                    ),
                    assets: SpriteChoice::Fixed(KEMU),
                    palettes: SpriteChoice::Fixed(KEMU_PALETTE),
                    playback: SpritePlayback::Hold {
                        frame: SpriteChoice::Fixed(0),
                        ticks: 1,
                    },
                    color: SpriteColor::gray(gray),
                    // Native Q12 scale 0xf00 is 0.9375.
                    scale: SpriteScale::uniform(0.9375),
                    ..SpriteRecipe::DEFAULT
                }))?;
            }
            if (33..44).contains(&age) {
                for _ in 0..2 {
                    branch.start(EffectOperation::ParticleBurst(ParticleRecipe {
                        sprite: SpriteRecipe {
                            anchor: EffectAnchor::saved(RECIPIENT_SLOT).unshifted(),
                            assets: SpriteChoice::Fixed(BAKU),
                            palettes: SpriteChoice::Fixed(BAKU_PALETTE),
                            // Native Q12 scale 0x1800 is 1.5.
                            scale: SpriteScale::uniform(1.5),
                            ..SpriteRecipe::DEFAULT
                        },
                        distribution: ParticleDistribution::Independent {
                            // Native offsets [-700, 699] per axis become world units at 0.01, with Y and Z negated.
                            position: VectorSpread::BoxRange {
                                min: Vec3::new(-7.0, -6.99, -6.99),
                                max: Vec3::new(6.99, 7.0, 7.0),
                            },
                            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                        },
                        ..ParticleRecipe::DEFAULT
                    }))?;
                }
            }
            if age == 40 {
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        Ok(Flow::until(
            context.recipients_done(&SPACING, BRANCH_TICKS)?,
        ))
    }
}

/// Returns the cone and haze intensity that draws on local `age`.
///
/// The intensity rises by one after the draws of ages `0..=7` and falls by
/// one after the draws of ages `38..=44`.
fn intensity(age: u32) -> u32 {
    match age {
        0..8 => age,
        8..39 => 8,
        _ => 46_u32.saturating_sub(age),
    }
}

/// Builds the `SUNA2` cone at the saved attacker point.
///
/// `heading` is the native heading in angle units and `length` the Q12 Y scale.
fn cone_mesh(heading: i32, length: i32) -> MeshRecipe {
    let samples = (0..CONE_TICKS)
        .map(|age| {
            let age = age as i32;
            let width = Q12(((age * 8 + 256) * 0x1a00) >> 8).to_f32();
            let control = (16 * intensity(age as u32)) as i32;
            MeshSample {
                transform: Transform {
                    translation: Vec3::ZERO,
                    rotation: euler_yxz(IVec3::new(-age * 128, heading - 0x400, 0x400)),
                    scale: Vec3::new(width, Q12(length).to_f32(), width),
                },
                display_mix: color::keep(color::modulation(control)),
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: MeshAssetId(0),
        anchor: EffectAnchor::saved(ATTACKER_SLOT),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Draws, emits and ages a stream's dots for emitter `age` and returns the drawn points.
///
/// The points are offsets from the attacker point in Bevy world units and
/// last one battle frame.
fn emit(stream: &mut Stream, age: u32, random: &mut SmallRng) -> Vec<PointParticle> {
    let expansion = 8 * age as i64;
    let (sin, cos) = Angle(stream.heading).radians().sin_cos();
    let points = stream
        .dots
        .iter()
        .map(|(radius, angle, dot_age)| {
            let (angle_sin, angle_cos) = (*angle as f32 * Angle::RADIANS_PER_UNIT).sin_cos();
            let radial = |q12: f32| {
                let value =
                    ((q12 * 4096.0).round() as i64 * i64::from(*radius) * i64::from(*dot_age)) / 20;
                ((value * (expansion + 256)) >> 20) as f32
            };
            let (x, y) = (radial(angle_cos), radial(angle_sin));
            // The radial plane turns about native Y by the heading, then moves along the step.
            let native = Vec3::new(
                x * cos + (stream.step.x * dot_age) as f32,
                y,
                -x * sin + (stream.step.y * dot_age) as f32,
            );
            let gray = if *dot_age <= 17 {
                104
            } else {
                104 - 13 * (dot_age - 17)
            };
            PointParticle {
                position: world_vec(native),
                velocity: Vec3::ZERO,
                colors: Arc::from([color::flat_rgb(IVec3::new(gray, gray, 0))]),
            }
        })
        .collect();
    if (1..25).contains(&age) {
        for _ in 0..8 {
            stream
                .dots
                .push((random.random_range(0..512), random.random_range(0..4096), 0));
        }
    }
    for (_, angle, dot_age) in &mut stream.dots {
        *angle -= 128;
        *dot_age += 1;
    }
    stream.dots.retain(|(_, _, dot_age)| *dot_age < 25);
    points
}
