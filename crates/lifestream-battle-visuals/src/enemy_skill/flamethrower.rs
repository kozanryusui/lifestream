//! Defines Flamethrower (`BLUE/KAENN`), a burst of flames from the acting actor toward each recipient.
//!
//! Enemy Skill `0x08` and enemy effect `0x8a` play this tree. [`Flamethrower`]
//! saves the acting actor's attachment selector 8 and, for each recipient, the
//! native vector from that point to the recipient's first attachment. Each
//! recipient owner emits four flames per frame that swing out toward the
//! recipient and back.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x1de` at the recipients. |
//! | 0..=17 | Starts four flames for each recipient. |
//! | 30 | Reveals every result. |
//! | 41 | Returns: the last flame born on age 17 draws through age 40. |
//!
//! # Flames
//!
//! A flame starts at the acting point plus independent native offsets in
//! `[-100, 99]` per axis. Its displacement is the recipient vector times the Q12
//! factor `0xe00 + (sin(age * 0x1000 / 6) >> 2) + (random & 0x3ff)`, where `age`
//! is the owner age. With a lifetime `L = 10..=24` frames and a phase speed
//! `p = 0x440..=0x5bf`, the flame on its frame `k` draws at
//! `origin + (displacement * sin(p * k / 20) >> 12)`, plus a native Y offset
//! that starts at 0 with velocity `0x4b` and gains a random acceleration of
//! `-19..=-5` per frame. Products shift right arithmetically. The sprite draws
//! `KAENN` group `k * 10 / L` at Q12 scale `0x1800`, moved native 384 units
//! toward the camera along its view ray, with `FLAME00` as page 44 and
//! `FLAME01` as page 45 and palette row 0. Sines are the Q12 sine of an angle
//! with `0x1000` units per turn, truncated toward zero.
//!
//! # Differences
//!
//! - Every recipient owner clears the shared flame pool on its age 0 and adds a
//!   renderer that draws and ages every flame of the pool. With several
//!   recipients, the flames therefore draw several times per frame and age
//!   faster. Lifestream gives each recipient its own flames, which age once per
//!   frame (shared-state side effect between owners). Flamethrower selects a
//!   single recipient, so this applies only to enemy effect `0x8a` with several
//!   recipients.

use crate::native::{native, world_float, wrap};
use lifestream_fixed::{Angle, Q12Vec3, Trig, Q12};

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorRadial, AnchorSlot, EffectAnchor, EffectOperation, ParticleDistribution,
        ParticleIntegrator, ParticleRecipe, PointSelection, SoundPlacement, SoundRecipe,
        SpriteAssetId, SpriteChoice, SpritePlayback, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use rand::RngExt;

/// Declares a flame sprite bank for each flame lifetime and the dispatch entry.
pub(crate) static FLAMETHROWER: EffectScript = EffectScript {
    name: "flamethrower",
    assets: &[
        bank(0, &groups::<10>()),
        bank(1, &groups::<11>()),
        bank(2, &groups::<12>()),
        bank(3, &groups::<13>()),
        bank(4, &groups::<14>()),
        bank(5, &groups::<15>()),
        bank(6, &groups::<16>()),
        bank(7, &groups::<17>()),
        bank(8, &groups::<18>()),
        bank(9, &groups::<19>()),
        bank(10, &groups::<20>()),
        bank(11, &groups::<21>()),
        bank(12, &groups::<22>()),
        bank(13, &groups::<23>()),
        bank(14, &groups::<24>()),
    ],
    entries: &EffectScriptEntry::start(&Flamethrower {
        origin: IVec3::ZERO,
        vectors: [None; 10],
    }),
};

/// Emits the flames of every recipient and reveals every result on age 30.
///
/// Action bindings must supply the acting actor's attachment selector 8 and
/// each recipient's first attachment.
#[derive(Clone, Copy)]
struct Flamethrower {
    /// Acting point in native units, captured on age 0.
    origin: IVec3,
    /// Native vector from the acting point to each recipient's first attachment, captured on age 0.
    ///
    /// The original targets at most ten actors, one owner each.
    vectors: [Option<IVec3>; 10],
}

/// Defines the shortest flame lifetime in battle frames; bank `k` serves lifetime `k + 10`.
const SHORTEST: usize = 10;

/// Defines the slot of the acting point.
const ORIGIN: usize = 0;

/// Defines the last owner age that starts flames.
const LAST_BIRTH_AGE: u32 = 17;

/// Defines the age that reveals the results.
const REVEAL_AGE: u32 = 30;

/// Defines the age on which the root returns.
const RETURN_AGE: u32 = 41;

/// Returns the `KAENN` groups of a flame with lifetime `L`: group `k * 10 / L` on frame `k`.
const fn groups<const L: usize>() -> [usize; L] {
    let mut groups = [0; L];
    let mut frame = 0;
    while frame < L {
        groups[frame] = frame * 10 / L;
        frame += 1;
    }
    groups
}

/// Declares the flame bank `asset` with the given group order.
const fn bank(asset: usize, frames: &'static [usize]) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource::new(
        asset,
        "ff7/data/battle/kaenn.s",
        SpriteTextures::Pages(&[
            (44, "ff7/data/battle/flame00.tex"),
            (45, "ff7/data/battle/flame01.tex"),
        ]),
        SpriteFrames::Indices(frames),
        EffectBlend::Additive,
    ))
}

impl Flamethrower {
    /// Builds a flame for the recipient vector `vector`, born on owner age `age`.
    fn flame(&self, context: &mut EffectContext, vector: IVec3, age: i32) -> EffectOperation {
        let lifetime = context.random.random_range(0..15) + SHORTEST as i32;
        let offset = IVec3::new(
            context.random.random_range(-100..100),
            context.random.random_range(-100..100),
            context.random.random_range(-100..100),
        );
        let factor = (Trig::DegreesTruncShifted.sin(Angle(Q12::ratio(age, 6).0)).0 >> 2)
            + 0xe00
            + context.random.random_range(0..0x400);
        // The original stores the displacement in 16-bit words.
        let displacement = wrap(Q12(factor).mul_ivec3(vector));
        let acceleration = -(context.random.random_range(0..15) + 5);
        let phase = context.random.random_range(0..0x180) + 0x440;
        let mut lift = 0;
        let mut velocity = 0x4b;
        let mut path = Vec::with_capacity(lifetime as usize);
        for frame in 0..lifetime {
            let swing = Trig::DegreesTruncShifted.sin(Angle(phase * frame / 20));
            let position = offset + Q12Vec3(displacement).scale(swing.0) + IVec3::new(0, lift, 0);
            path.push(world_float(position));
            // The last frame frees the flame before the vertical update.
            lift += velocity;
            velocity += acceleration;
        }
        let origin = path.first().cloned().unwrap_or(Vec3::ZERO);
        EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                assets: SpriteChoice::Fixed(SpriteAssetId(lifetime as usize - SHORTEST)),
                playback: SpritePlayback::Bank,
                anchor: EffectAnchor {
                    // The sprite moves native 384 units toward the camera along its view ray.
                    radial: AnchorRadial::Fixed {
                        distance: -384.0 * BATTLE_SCALE,
                    },
                    ..EffectAnchor::saved(ORIGIN)
                },
                // Q12 scale 0x1800 is 1.5.
                scale: SpriteScale::uniform(1.5),
                ..SpriteRecipe::DEFAULT
            },
            distribution: ParticleDistribution::Independent {
                position: VectorSpread::Fixed { value: origin },
                velocity: VectorSpread::Fixed { value: Vec3::ZERO },
            },
            integrator: ParticleIntegrator::Path(path.into()),
            ..ParticleRecipe::DEFAULT
        })
    }
}

impl EffectBehavior for Flamethrower {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            let source = context
                .source
                .as_ref()
                .and_then(|source| source.attachments.get(8).cloned().flatten())
                .context("flamethrower requires the acting actor's attachment selector 8")?;
            self.origin = native(source);
            ensure!(
                context.recipient_points.len() <= self.vectors.len(),
                "flamethrower supports at most ten recipients"
            );
            for (vector, point) in self.vectors.iter_mut().zip(&context.recipient_points) {
                let point = point
                    .as_ref()
                    .context("flamethrower requires each recipient's attachment")?;
                *vector = Some(native(point.position) - self.origin);
            }
            let mut effect = context.branch(None, 0);
            effect.start(EffectOperation::sound(SoundRecipe {
                sound: 0x1de,
                placement: SoundPlacement::Recipients,
            }))?;
            effect.start(EffectOperation::CaptureAnchor {
                slot: AnchorSlot(ORIGIN),
                anchor: EffectAnchor::source(PointSelection::Attachment(8)),
            })?;
        }
        if age <= LAST_BIRTH_AGE {
            for vector in self.vectors.into_iter().flatten() {
                for _ in 0..4 {
                    let operation = self.flame(context, vector, age as i32);
                    context.branch(None, 0).start(operation)?;
                }
            }
        }
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
