//! Defines Matra Magic's missiles that curve from the acting actor to each recipient.
//!
//! [`MatraMagic`] simulates every missile on age 0 with the integer motion in
//! [`super::projectile`]. Each recipient receives eight missiles: every cycle
//! sends one missile to each recipient in a new random order, one missile per
//! frame. A missile draws a grey [`super::tube`] with a five-point window and
//! raw RGB `(12, 12, 12)` to `(96, 96, 96)`, and the `MATRA` head mesh at its
//! front; at arrival it starts a `MATRA` impact sprite. The acting actor's
//! radius is `min(extent + 500, 1900)` and each target radius
//! `min(extent + 140, 1266)` native units.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x82` at the recipients' center; saves the first recipient's point. |
//! | 0.. | Starts a missile on each frame whose missile slot is free, until each recipient has eight. |
//! | arrival + 1 | Starts the impact for 12 frames; each recipient's first and fourth missiles play sound `0xfa`. |
//! | `last + 15` | Reveals every result, where `last` is the age of the last missile. |
//! | end | Returns after the emitter, every missile and every impact have ended. |

use super::{
    projectile::{Flight, FlightRules, FlightShared},
    tube::TubeTrail,
};
use crate::native::{native, world_float};
use lifestream_fixed::Q12;

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorRadial, AnchorSlot, EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId,
        MeshRecipe, MeshSample, ParticleDistribution, ParticleRecipe, PointSelection,
        SoundPlacement, SoundRecipe, SoundVoice, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_types::SoundChannel;
use rand::seq::SliceRandom;

const IMPACT_SOUND: u16 = 0xfa;

/// Declares the impact sprite bank, the head mesh and the dispatch entry.
pub(crate) static MATRA_MAGIC: EffectScript = EffectScript {
    name: "matra-magic",
    assets: &[
        EffectAsset::Sprite(SpriteSource::new(
            0,
            "ff7/data/battle/matra.s",
            SpriteTextures::Single("ff7/data/battle/matra_1.tex"),
            SpriteFrames::Range { start: 0, end: 12 },
            EffectBlend::Additive,
        )),
        EffectAsset::Mesh(MeshSource {
            // Native descriptor multiplier 250 precedes world-unit conversion.
            scale: 250.0,
            // The descriptor draws the mesh opaque.
            ..MeshSource::new(
                0,
                "ff7/data/battle/matra.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&MATRA_START),
};

/// Supplies the state cloned at each Matra Magic invocation.
static MATRA_START: MatraMagic = MatraMagic {
    missiles: Vec::new(),
    reveal: 0,
    end: 0,
};

/// Plays the missiles and impacts, then reveals every result.
///
/// Action bindings must supply the acting actor's attachment and result
/// recipients with attachments.
#[derive(Clone)]
struct MatraMagic {
    /// Missiles in birth order, built on age 0.
    missiles: Vec<Missile>,
    /// Age that reveals the results.
    reveal: u32,
    /// Return age.
    end: u32,
}

/// Holds a missile's schedule and its Bevy offsets from the saved point.
#[derive(Clone)]
struct Missile {
    /// Birth age.
    birth: u32,
    /// Visible points, one per moving frame.
    points: Vec<Vec3>,
    /// Head mesh poses from missile age 1.
    heads: Vec<Transform>,
    /// Impact birth age, offset and Q12 scale.
    impact: Option<(u32, Vec3, i32)>,
    /// Reports whether the impact plays sound `0xfa`.
    sound: bool,
}

/// Defines the Matra flight constants.
const RULES: FlightRules = FlightRules {
    outward_divisor: 10,
    swing_step: 0xaa,
    turn_age: 11,
    speed: 0x25b,
    acceleration: (16, 14),
    growth: (12, 12),
    bonus: 1,
    decrement: 6,
    overshoot: false,
};

/// Defines the recipient branch that owns the saved point.
const RECIPIENT: usize = 0;

/// Defines the slot of the first recipient's point; missile paths use the following slots.
const TARGET: usize = 0;

/// Defines the missile slot count.
const SLOTS: usize = 28;

/// Defines the missiles each recipient receives.
const PER_TARGET: u32 = 8;

/// Defines the visible missile history in frames: the six-entry ring holds five points.
const HISTORY: usize = 5;

/// Defines the last missile age; missiles retire after their draw on this age.
const LAST_AGE: i32 = 55;

/// Defines the impact display duration in battle frames: impacts draw ages 0..=11.
const IMPACT_TICKS: u32 = 12;

/// Defines the head mesh Q12 scale `0x400`.
const HEAD_SCALE: f32 = Q12(0x400).to_f32();

/// Returns the head pose for a segment from `from` to `to`, relative to `origin`, in native units.
///
/// The head sits a quarter of the segment length beyond `to`, with its native
/// `(0, 0, -1)` axis along the segment. Native `(0, 0, -1)` is Bevy `+Z`.
fn head(from: IVec3, to: IVec3, origin: IVec3) -> Transform {
    let segment = world_float(to - from);
    let reach = segment * 0.25;
    let rotation = if segment.length_squared() > 0.0 {
        Quat::from_rotation_arc(Vec3::Z, segment.normalize())
    } else {
        Quat::IDENTITY
    };
    Transform {
        translation: world_float(to - origin) + reach,
        rotation,
        scale: Vec3::splat(HEAD_SCALE),
    }
}

impl MatraMagic {
    /// Simulates every missile and fills the schedule.
    fn plan(&mut self, context: &mut EffectContext) -> Result<()> {
        let source = context
            .source
            .clone()
            .context("matra magic requires the acting actor's attachment")?;
        let targets = context
            .recipient_points
            .iter()
            .map(|point| {
                point
                    .as_ref()
                    .map(|point| {
                        let radius = ((point.extent / BATTLE_SCALE) as i32 + 140).clamp(1, 1266);
                        (native(point.position), radius)
                    })
                    .context("matra magic requires each recipient's attachment")
            })
            .collect::<Result<Vec<_>>>()?;
        let origin = targets
            .first()
            .map(|(center, _)| *center)
            .context("matra magic requires a recipient")?;
        let mut shared = FlightShared {
            source: native(source.position),
            source_radius: ((source.extent / BATTLE_SCALE) as i32 + 500).clamp(1, 1900),
            arrivals: 0,
            overshoots: 0,
            self_target: context.source_only,
        };
        // Each flight retains its birth age, target and sound flag.
        let mut flights: Vec<(u32, usize, bool, Flight)> = Vec::new();
        let mut counts = vec![0u32; targets.len()];
        // Each slot holds the index of the missile born into it last.
        let mut owners: [Option<usize>; SLOTS] = [None; SLOTS];
        let mut slot = 0;
        let mut order: Vec<usize> = Vec::new();
        let mut cursor = 0;
        let mut finished = None;
        let mut age = 0;
        while age < 4096
            && (finished.is_none()
                || flights
                    .iter()
                    .any(|(birth, _, _, flight)| active(*birth, flight, age)))
        {
            if finished.is_none() {
                if cursor == 0 && order.is_empty() {
                    order = (0..targets.len()).collect();
                    order.shuffle(&mut context.random);
                }
                // The emitter waits while its current slot holds a missile that has
                // not retired before this frame.
                let ready = match owners.get(slot).cloned().flatten() {
                    None => true,
                    Some(index) => flights.get(index).is_some_and(|(birth, _, _, flight)| {
                        !active(*birth, flight, age)
                            && birth + retirement(flight.points.len() as u32) < age
                    }),
                };
                if let (true, Some(target)) = (ready, order.get(cursor).cloned()) {
                    let (center, radius) = targets.get(target).cloned().unwrap_or((origin, 1));
                    let count = counts.get_mut(target).map_or(0, |count| {
                        *count += 1;
                        *count
                    });
                    let flight = Flight::new(&RULES, &shared, center, radius, &mut context.random);
                    flights.push((age, target, count == 1 || count == 4, flight));
                    if let Some(owner) = owners.get_mut(slot) {
                        *owner = Some(flights.len() - 1);
                    }
                    slot = (slot + 1) % SLOTS;
                    cursor += 1;
                    if cursor >= order.len() {
                        cursor = 0;
                        order.clear();
                        if counts.iter().all(|count| *count >= PER_TARGET) {
                            finished = Some(age);
                        }
                    }
                }
            }
            for (birth, _, _, flight) in &mut flights {
                if active(*birth, flight, age) {
                    flight.step(
                        (age - *birth) as i32,
                        &RULES,
                        &mut shared,
                        &mut context.random,
                    );
                }
            }
            age += 1;
        }
        let last = finished.context("matra magic emits fewer missiles than its recipients need")?;
        self.reveal = last + 15;
        let mut end = last + 20;
        for (birth, target, sound, flight) in &flights {
            let points: Vec<IVec3> = flight.points.clone();
            let moved = points.len() as u32;
            end = end.max(birth + retirement(moved) + 1);
            // The head draws while the missile moves, from age 1 up to the age before arrival.
            let heads = points
                .windows(2)
                .take(points.len().saturating_sub(2))
                .map(|pair| match pair {
                    [from, to] => head(*from, *to, origin),
                    _ => Transform::IDENTITY,
                })
                .collect();
            let impact = flight.impact.as_ref().map(|point| {
                let radius = targets.get(*target).map_or(1, |(_, radius)| *radius);
                // The impact scale is trunc(r * 4096 / 300) in Q12.
                (
                    birth + moved,
                    world_float(*point - origin),
                    Q12::ratio(radius, 300).0,
                )
            });
            if let Some((start, _, _)) = &impact {
                end = end.max(start + IMPACT_TICKS);
            }
            self.missiles.push(Missile {
                birth: *birth,
                points: points
                    .iter()
                    .map(|point| world_float(*point - origin))
                    .collect(),
                heads,
                impact,
                sound: *sound,
            });
        }
        self.end = end;
        Ok(())
    }
}

/// Reports whether a missile born on `birth` still moves on `age`.
fn active(birth: u32, flight: &Flight, age: u32) -> bool {
    flight.moving() && age.saturating_sub(birth) <= LAST_AGE as u32
}

/// Returns the missile age that retires a missile with `moved` moving frames.
///
/// The history drains one point per frame after the last move; missiles older
/// than age 54 retire after their age-55 draw.
fn retirement(moved: u32) -> u32 {
    (moved + moved.min(HISTORY as u32)).min(LAST_AGE as u32)
}

/// Builds the impact sprite at `offset` from the saved point with Q12 `scale`.
fn impact(offset: Vec3, scale: i32) -> EffectOperation {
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

impl EffectBehavior for MatraMagic {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            self.plan(context)?;
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe {
                    sound: 0x82,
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
        for missile in &self.missiles {
            if missile.birth == age && missile.points.len() >= 2 {
                operations.push(
                    TubeTrail {
                        offsets: missile.points.clone().into(),
                        window: HISTORY,
                        seed: [12, 12, 12],
                        tint: [96, 96, 96],
                        cap: false,
                        last: Some(LAST_AGE as u16),
                    }
                    .start(EffectAnchor::saved(TARGET)),
                );
            }
            if missile.birth + 1 == age && !missile.heads.is_empty() {
                let samples: Vec<MeshSample> = missile
                    .heads
                    .iter()
                    .map(|transform| MeshSample {
                        transform: *transform,
                        ..MeshSample::IDENTITY
                    })
                    .collect();
                operations.push(EffectOperation::Mesh(MeshRecipe {
                    mesh: MeshAssetId(0),
                    anchor: EffectAnchor::saved(TARGET),
                    animation: MeshAnimation::Samples(samples.into()),
                    ..MeshRecipe::DEFAULT
                }));
            }
            if let Some((start, offset, scale)) = &missile.impact {
                if *start == age {
                    operations.push(impact(*offset, *scale));
                    if missile.sound {
                        operations.push(EffectOperation::Sound {
                            voice: SoundVoice::Channel(SoundChannel::Channel2),
                            recipe: SoundRecipe::at(IMPACT_SOUND, EffectAnchor::saved(TARGET)),
                        });
                    }
                }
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
