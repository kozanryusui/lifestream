//! Defines BEAM1 variants with source energy, stretched meshes and radial particles.
//!
//! [`Beam`] gathers energy at the source, then stretches a beam mesh from the
//! source to each recipient's captured attachment point and bursts impact
//! sprites there. Each branch reveals its result at branch age 26 and ends at
//! 40. The variants select separate mesh resources and impact tints.
//!
//! # Beam and sprites
//!
//! The beam's local negative X turns about world Y onto the horizontal
//! direction and then onto the source-to-recipient line; the beam then rolls
//! about its length by the angle between world up and the direction toward
//! the camera eye ([`SpanRoll::Eye`]). Three impact sprites wait a random
//! `0..=5` frames from branch age 16. Ten bubbles start on each of ages
//! 18..=21. Every impact and bubble moves `scale >> 3` native units toward the
//! camera along its camera ray, with its Q12 scale.

use crate::native::{velocity_vec, world_vec};
use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::color;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorRadial, AnchorSlot, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId,
        MeshKeyframe, MeshMotion, MeshRecipe, MeshSample, ParticleDistribution, ParticleRecipe,
        PointSelection, SoundRecipe, SoundVoice, SpanAxis, SpanRecipe, SpanRoll, SpriteAssetId,
        SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::Result;
use bevy::prelude::*;
use lifestream_types::SoundChannel;
use rand::{rngs::SmallRng, RngExt};
use std::borrow::Cow;

const IMPACT_SOUND: u16 = 0x1d2;

/// Declares BEAM1 with white impact sprites.
pub(crate) static BEAM1: EffectScript = EffectScript {
    name: "beam1",
    assets: &assets("ff7/data/battle/beam1.rsd", "ff7/data/battle/energy1.rsd"),
    entries: &EffectScriptEntry::start(&BEAM1_START),
};

/// Supplies the state cloned at each BEAM1 invocation.
static BEAM1_START: Beam = Beam {
    tint: Vec4::ONE,
    hits: Vec::new(),
};

/// Declares BEAM2 with yellow impact sprites.
pub(crate) static BEAM2: EffectScript = EffectScript {
    name: "beam2",
    assets: &assets("ff7/data/battle/beam2.rsd", "ff7/data/battle/energy2.rsd"),
    entries: &EffectScriptEntry::start(&BEAM2_START),
};

/// Supplies the state cloned at each BEAM2 invocation.
static BEAM2_START: Beam = Beam {
    tint: Vec4::new(1.0, 0.875, 0.25, 1.0),
    hits: Vec::new(),
};

/// Declares a variant's beam and energy meshes and the impact sprite banks of both variants.
const fn assets(beam: &'static str, energy: &'static str) -> [EffectAsset; 4] {
    [
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(0, beam, MeshBlend::Fixed(EffectBlend::Additive))
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 50.0,
            ..MeshSource::new(1, energy, MeshBlend::Fixed(EffectBlend::Additive))
        }),
        EffectAsset::Sprite(SpriteSource::new(
            0,
            "ff7/data/battle/weapon/beam1/hit_1.s",
            SpriteTextures::Single("ff7/data/battle/weapon/beam1/hit_1.tex"),
            SpriteFrames::Range { start: 0, end: 16 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            1,
            "ff7/data/battle/weapon/beam1/awa_1.s",
            SpriteTextures::Single("ff7/data/battle/weapon/beam1/awa_1.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )),
    ]
}

/// Plays source energy, then a beam and impact bursts for every recipient together.
#[derive(Clone)]
struct Beam {
    /// Normalized RGBA applied to the impact sprites.
    tint: Vec4,
    /// Invocation-owned impact sprites that wait for their first draw.
    hits: Vec<Hit>,
}

/// Holds an impact sprite until its first draw age.
#[derive(Clone)]
struct Hit {
    /// Result recipient index of the branch that draws it.
    recipient: usize,
    /// Branch age of the first draw in battle frames.
    age: u32,
    /// Native offset from the saved recipient point.
    offset: Vec3,
    /// Q12 scale.
    scale: i32,
}

/// Returns a bubble that rises and spreads from a random point around the saved recipient point.
///
/// For a random turn `a` and radius `r = (height >> 1) + random % 100`, the
/// native offset is `(cos a * r >> 12, 30 + random % 180, sin a * r >> 12)`.
/// The native step per frame is `(cos a * s >> 12, -(random % 60 + 20), sin a
/// * s >> 12)` with `s = random % 180 + 50`, and the Q12 scale is
/// `((random % 2560 + 2048) * 1638) >> 12`.
fn bubble(random: &mut SmallRng, height: i32) -> ParticleRecipe {
    let turn = random.random_range(0..4096) as f32 * Angle::RADIANS_PER_UNIT;
    let (sin, cos) = turn.sin_cos();
    let (sin, cos) = (Q12::from_f32_trunc(sin).0, Q12::from_f32_trunc(cos).0);
    let radius = (height >> 1) + random.random_range(0..100);
    let offset = Vec3::new(
        Q12(cos).mul(radius) as f32,
        (30 + random.random_range(0..180)) as f32,
        Q12(sin).mul(radius) as f32,
    );
    let speed = random.random_range(0..180) + 50;
    let velocity = Vec3::new(
        Q12(cos).mul(speed) as f32,
        -(random.random_range(0..60) + 20) as f32,
        Q12(sin).mul(speed) as f32,
    );
    let scale = Q12(random.random_range(0..2560) + 2048).mul(1638);
    ParticleRecipe {
        // Native X/Z velocity loses an eighth per frame; native Y velocity gains an eighth.
        velocity_scale: Vec3::new(7.0 / 8.0, 9.0 / 8.0, 7.0 / 8.0),
        ..spot(
            SpriteRecipe {
                assets: SpriteChoice::Fixed(SpriteAssetId(1)),
                playback: SpritePlayback::Hold {
                    frame: SpriteChoice::Fixed(0),
                    ticks: 17,
                },
                color: SpriteColor::Steps(&BUBBLE_COLORS),
                ..SpriteRecipe::DEFAULT
            },
            offset,
            velocity,
            scale,
        )
    }
}

/// Starts every recipient branch together.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(0);

/// Defines an energy control sample from a native Q12 scale and fade control.
///
/// Native ray displacement `-(scale >> 3)` converts to world distance at 0.01.
const fn energy(tick: u16, scale: i32, fade: i32) -> MeshKeyframe {
    MeshKeyframe {
        tick,
        sample: MeshSample {
            transform: Transform::from_scale(Vec3::splat(Q12(scale).to_f32())),
            radial: -((scale >> 3) as f32) * BATTLE_SCALE,
            display_mix: Vec4::new(0.0, 0.0, 0.0, Q12(fade).to_f32()),
            ..MeshSample::IDENTITY
        },
    }
}

/// Defines the camera-facing source energy that shrinks over six ticks and fades out.
const ENERGY: MeshRecipe = MeshRecipe {
    mesh: MeshAssetId(1),
    anchor: EffectAnchor::source(PointSelection::Attachment(0)),
    motion: Some(MeshMotion::Camera),
    animation: MeshAnimation::Keyframes {
        ticks: 17,
        frames: Cow::Borrowed(&[
            energy(0, 24576, 4096),
            energy(1, 19661, 3414),
            energy(2, 15292, 2732),
            energy(3, 11408, 2050),
            energy(4, 7955, 1368),
            energy(5, 4885, 686),
            energy(6, 2156, 0),
            energy(10, 2156, 0),
            energy(16, 2156, 4092),
        ]),
    },
    ..MeshRecipe::DEFAULT
};

/// Defines the beam's dimensionless cross-section scale.
const BEAM_WIDTH: f32 = Q12(1638).to_f32();

/// Defines the beam that stretches from the source to the saved recipient point.
const BEAM: MeshRecipe = MeshRecipe {
    anchor: EffectAnchor::source(PointSelection::Attachment(0)),
    motion: Some(MeshMotion::Span(SpanRecipe {
        target: EffectAnchor::saved(0),
        axis: SpanAxis::NegativeX,
        // Native reference length 1525 converts to 15.25 world units.
        length: 1525.0 * BATTLE_SCALE,
        offset: Vec3::ZERO,
        roll: SpanRoll::Eye,
    })),
    animation: MeshAnimation::Keyframes {
        ticks: 11,
        frames: Cow::Borrowed(&[
            MeshKeyframe {
                tick: 0,
                sample: MeshSample {
                    transform: Transform::from_scale(Vec3::new(0.0, BEAM_WIDTH, BEAM_WIDTH)),
                    ..MeshSample::IDENTITY
                },
            },
            MeshKeyframe {
                tick: 3,
                sample: MeshSample {
                    transform: Transform::from_scale(Vec3::new(1.0, BEAM_WIDTH, BEAM_WIDTH)),
                    ..MeshSample::IDENTITY
                },
            },
            MeshKeyframe {
                tick: 4,
                sample: MeshSample {
                    transform: Transform::from_scale(Vec3::new(1.0, BEAM_WIDTH, BEAM_WIDTH)),
                    ..MeshSample::IDENTITY
                },
            },
            MeshKeyframe {
                tick: 10,
                sample: MeshSample {
                    transform: Transform::from_scale(Vec3::new(1.0, BEAM_WIDTH, BEAM_WIDTH)),
                    display_mix: Vec4::new(0.0, 0.0, 0.0, 6.0 * 682.0 / 4096.0),
                    ..MeshSample::IDENTITY
                },
            },
        ]),
    },
    ..MeshRecipe::DEFAULT
};

/// Defines the raw bubble gray for each draw age: 128 through age 9, then `128 - 21 * (age - 10)`.
///
/// [`color::modulation`] converts each raw gray.
static BUBBLE_COLORS: [Vec4; 17] = {
    let mut colors = [Vec4::ONE; 17];
    let mut age = 10;
    while age < 17 {
        let raw = 128 - 21 * (age as i32 - 10);
        let gray = color::modulation(raw);
        colors[age] = Vec4::new(gray, gray, gray, 1.0);
        age += 1;
    }
    colors
};

/// Returns an impact or bubble sprite at the saved recipient point.
///
/// `offset` is the native offset from the point, `velocity` the native step per
/// battle frame and `scale` the Q12 scale. The sprite moves toward the camera
/// by `scale >> 3` native units along its camera ray. Native `(x, y, z)`
/// converts to Bevy `(x, -y, -z) * 0.01`; native steps per frame convert to
/// world units per second by `0.01 * 30`.
fn spot(sprite: SpriteRecipe, offset: Vec3, velocity: Vec3, scale: i32) -> ParticleRecipe {
    ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor {
                radial: AnchorRadial::Fixed {
                    distance: -((scale >> 3) as f32) * BATTLE_SCALE,
                },
                ..EffectAnchor::saved(0)
            },
            scale: SpriteScale::uniform(Q12(scale).to_f32()),
            ..sprite
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed {
                value: world_vec(offset),
            },
            velocity: VectorSpread::Fixed {
                value: velocity_vec(velocity),
            },
        },
        ..ParticleRecipe::DEFAULT
    }
}

impl EffectBehavior for Beam {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut effect = context.branch(None, 0);
        match age {
            1 => effect.start(EffectOperation::Mesh(ENERGY))?,
            7 => effect.start(EffectOperation::sound(SoundRecipe::at(
                0x241,
                EffectAnchor::source(PointSelection::Attachment(0)),
            )))?,
            _ => {}
        }
        for (recipient, age) in context.recipient_ages(&SPACING)? {
            if age == 16 {
                // Three impacts wait random % 6 frames; offsets are 400 - random % 800 per axis.
                for _ in 0..3 {
                    let delay = context.random.random_range(0..6);
                    let mut offset = || (400 - context.random.random_range(0..800)) as f32;
                    let offset = Vec3::new(offset(), offset(), offset());
                    let scale = Q12(context.random.random_range(0..2560) + 3072).mul(9280);
                    self.hits.push(Hit {
                        recipient,
                        age: age + delay,
                        offset,
                        scale,
                    });
                }
            }
            // The bubble radius uses the recipient's extent plus 256, halved, in native units.
            let height = context
                .recipient_points
                .get(recipient)
                .and_then(Option::as_ref)
                .map_or(0, |point| (point.extent / BATTLE_SCALE) as i32)
                + 256;
            let bubbles: Vec<ParticleRecipe> = if (18..22).contains(&age) {
                (0..10)
                    .map(|_| bubble(&mut context.random, height))
                    .collect()
            } else {
                Vec::new()
            };
            let (due, waiting): (Vec<_>, Vec<_>) = self
                .hits
                .drain(..)
                .partition(|hit| hit.recipient == recipient && hit.age == age);
            self.hits = waiting;
            let mut branch = context.branch(Some(recipient), 0);
            match age {
                0 => branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(0),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                })?,
                6 => branch.start(EffectOperation::Mesh(BEAM))?,
                // The sound plays on channels 2 and 3 at once.
                16 => {
                    for channel in [SoundChannel::Channel2, SoundChannel::Channel3] {
                        branch.start(EffectOperation::Sound {
                            voice: SoundVoice::Channel(channel),
                            recipe: SoundRecipe::at(IMPACT_SOUND, EffectAnchor::saved(0)),
                        })?;
                    }
                }
                26 => branch.start(EffectOperation::RevealRecipient)?,
                _ => {}
            }
            for hit in due {
                branch.start(EffectOperation::ParticleBurst(spot(
                    SpriteRecipe {
                        color: SpriteColor::Fixed { color: self.tint },
                        ..SpriteRecipe::DEFAULT
                    },
                    hit.offset,
                    Vec3::ZERO,
                    hit.scale,
                )))?;
            }
            for (index, bubble) in bubbles.into_iter().enumerate() {
                branch
                    .birth(index as u32)
                    .start(EffectOperation::ParticleBurst(bubble))?;
            }
        }
        Ok(Flow::until(context.recipients_done(&SPACING, 40)?))
    }
}
