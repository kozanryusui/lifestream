//! Defines Laser's twelve curved beams from the acting actor to the recipient.
//!
//! [`Laser`] simulates every beam on age 0 with the integer motion in
//! [`super::projectile`] and draws each beam as a [`super::tube`] with a
//! 23-point window, a cap and raw RGB `(16, 0, 0)` to `(104, 40, 40)`. A beam
//! that arrives without an overshoot starts a `REAZER` impact sprite at its
//! last visible point. The acting actor's radius is `min(extent + 300, 1900)`
//! and the target radius `min(extent + 170, 1266)` native units.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x62` at the recipients' center; saves the recipient point. |
//! | 1, 1, 1, 2, 3, 3, 5, 6, 8, 9, 10, 11 | Starts a beam on each listed age. |
//! | arrival + 1 | Starts the impact for 18 frames; every third arrival plays sound `0xfa`. |
//! | `a + 15` | Reveals the result, where `a` is the first age after eight arrivals. |
//! | end | Returns after the emitter, every beam and every impact have ended. |

use super::{
    projectile::{Flight, FlightRules, FlightShared},
    tube::TubeTrail,
};
use crate::native::{native, world_float};
use lifestream_fixed::Q12;

use lifestream_battle::authoring::asset::EffectBlend;
use lifestream_battle::authoring::{
    asset::{EffectAsset, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorRadial, AnchorSlot, EffectAnchor, EffectOperation, ParticleDistribution,
        ParticleRecipe, PointSelection, SoundPlacement, SoundRecipe, SoundVoice, SpriteRecipe,
        SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_types::SoundChannel;

const IMPACT_SOUND: u16 = 0xfa;

/// Declares the impact sprite bank and the dispatch entry.
pub(crate) static LASER: EffectScript = EffectScript {
    name: "laser",
    assets: &[EffectAsset::Sprite(SpriteSource::new(
        0,
        "ff7/data/battle/reazer.s",
        SpriteTextures::Single("ff7/data/battle/reazer.tex"),
        // The table has 17 groups; age 17 selects the clamped last group.
        SpriteFrames::Indices(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 16]),
        EffectBlend::Additive,
    ))],
    entries: &EffectScriptEntry::start(&LASER_START),
};

/// Supplies the state cloned at each Laser invocation.
static LASER_START: Laser = Laser {
    beams: Vec::new(),
    impacts: Vec::new(),
    radius: 1,
    reveal: 0,
    end: 0,
};

/// Plays the beams and impacts at the first recipient, then reveals every result.
///
/// Action bindings must supply the acting actor's attachment and at least one
/// result recipient with an attachment.
#[derive(Clone)]
struct Laser {
    /// Birth age and Bevy offsets from the saved recipient point of each beam, built on age 0.
    beams: Vec<(u32, Vec<Vec3>)>,
    /// Birth age, Bevy offset from the saved recipient point and sound flag of each impact.
    impacts: Vec<(u32, Vec3, bool)>,
    /// Target radius `r` in native units, captured on age 0.
    radius: i32,
    /// Age that reveals the result.
    reveal: u32,
    /// Return age.
    end: u32,
}

/// Lists the beam birth ages.
const BIRTHS: [u32; 12] = [1, 1, 1, 2, 3, 3, 5, 6, 8, 9, 10, 11];

/// Defines the Laser flight constants.
const RULES: FlightRules = FlightRules {
    outward_divisor: 8,
    swing_step: 0x100,
    turn_age: 7,
    speed: 0x1fb,
    acceleration: (12, 14),
    growth: (8, 8),
    bonus: 64,
    decrement: 4,
    overshoot: true,
};

/// Defines the recipient branch that owns the saved point.
const RECIPIENT: usize = 0;

/// Defines the slot of the recipient's first attachment point; beam paths use the following slots.
const TARGET: usize = 0;

/// Defines the visible beam history in frames: the 24-entry ring holds 23 points.
const HISTORY: usize = 23;

/// Defines the impact display duration in battle frames: impacts draw ages 0..=17.
const IMPACT_TICKS: u32 = 18;

impl Laser {
    /// Simulates every beam and fills the schedule.
    fn plan(&mut self, context: &mut EffectContext) -> Result<()> {
        let source = context
            .source
            .clone()
            .context("laser requires the acting actor's attachment")?;
        let target = context
            .recipient_points
            .get(RECIPIENT)
            .cloned()
            .flatten()
            .context("laser requires the recipient's attachment")?;
        // Native radii convert back from Bevy extents.
        let source_radius = ((source.extent / BATTLE_SCALE) as i32 + 300).clamp(1, 1900);
        let target_radius = ((target.extent / BATTLE_SCALE) as i32 + 170).clamp(1, 1266);
        self.radius = target_radius;
        let center = native(target.position);
        let mut shared = FlightShared {
            source: native(source.position),
            source_radius,
            arrivals: 0,
            overshoots: 0,
            self_target: context.source_only,
        };
        let mut flights: Vec<(u32, Flight)> = Vec::new();
        // Arrival counts after each frame, in age order.
        let mut counts = Vec::new();
        let mut age = 0;
        while age < 4096 && (age <= BIRTHS[11] || flights.iter().any(|(_, flight)| flight.moving()))
        {
            for birth in BIRTHS.iter().filter(|birth| **birth == age) {
                let flight =
                    Flight::new(&RULES, &shared, center, target_radius, &mut context.random);
                flights.push((*birth, flight));
            }
            for (birth, flight) in &mut flights {
                if flight.moving() {
                    flight.step(
                        (age - *birth) as i32,
                        &RULES,
                        &mut shared,
                        &mut context.random,
                    );
                }
            }
            counts.push(shared.arrivals);
            age += 1;
        }
        // The emitter sees an arrival on the frame after it; the result follows 15 frames
        // after the first frame that sees more than seven arrivals.
        let first = counts
            .iter()
            .position(|count| *count > 7)
            .context("laser beams arrive fewer than eight times")? as u32
            + 1;
        self.reveal = first + 15;
        let mut end = first + 20;
        // The impact scale is trunc(r * 4096 / 300) in Q12.
        for (birth, flight) in &flights {
            let moved = flight.points.len() as u32;
            let offsets = flight
                .points
                .iter()
                .map(|point| world_float(*point - center))
                .collect();
            self.beams.push((*birth, offsets));
            // The history drains one point per frame after the last move, then the beam retires.
            end = end.max(birth + moved + moved.min(HISTORY as u32) + 1);
            if let Some(point) = &flight.impact {
                let start = birth + moved;
                let count = counts
                    .get(start.saturating_sub(1) as usize)
                    .cloned()
                    .unwrap_or(0);
                self.impacts
                    .push((start, world_float(*point - center), count % 3 == 1));
                end = end.max(start + IMPACT_TICKS);
            }
        }
        self.end = end;
        Ok(())
    }

    /// Builds the impact sprite at `offset` from the saved recipient point.
    fn impact(offset: Vec3, radius: i32) -> EffectOperation {
        let scale = Q12::ratio(radius, 300).0;
        EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                // The impact sits scale >> 3 native units toward the camera.
                anchor: EffectAnchor {
                    radial: AnchorRadial::Fixed {
                        distance: -((scale >> 3) as f32) * BATTLE_SCALE,
                    },
                    ..EffectAnchor::saved(TARGET)
                },
                scale: SpriteScale::uniform(Q12(scale).to_f32()),
                ..SpriteRecipe::DEFAULT
            },
            distribution: ParticleDistribution::Independent {
                position: VectorSpread::Fixed { value: offset },
                velocity: VectorSpread::Fixed { value: Vec3::ZERO },
            },
            ..ParticleRecipe::DEFAULT
        })
    }
}

impl EffectBehavior for Laser {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            self.plan(context)?;
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe {
                    sound: 0x62,
                    placement: SoundPlacement::Recipients,
                }))?;
            context
                .branch(Some(RECIPIENT), 0)
                .start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(TARGET),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                })?;
        }
        let mut operations = Vec::new();
        for (birth, offsets) in &self.beams {
            if *birth != age || offsets.len() < 2 {
                continue;
            }
            operations.push(
                TubeTrail {
                    offsets: offsets.clone().into(),
                    window: HISTORY,
                    seed: [16, 0, 0],
                    tint: [104, 40, 40],
                    cap: true,
                    last: None,
                }
                .start(EffectAnchor::saved(TARGET)),
            );
        }
        for (birth, offset, sound) in &self.impacts {
            if *birth != age {
                continue;
            }
            operations.push(Self::impact(*offset, self.radius));
            if *sound {
                operations.push(EffectOperation::Sound {
                    voice: SoundVoice::Channel(SoundChannel::Channel2),
                    recipe: SoundRecipe::at(IMPACT_SOUND, EffectAnchor::saved(TARGET)),
                });
            }
        }
        let mut branch = context.branch(Some(RECIPIENT), 0);
        branch.start_all(operations)?;
        if age == self.reveal {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= self.end))
    }
}
