//! Defines Dragon's flying dragon, its light burst and the rising sparks.
//!
//! [`Dragon`] runs a branch for each result recipient, four frames apart. At
//! branch age 0 it samples the acting actor's first attachment point and the
//! recipient's base position. Each branch then moves its own dragon body; every
//! visual uses world offsets from the acting point captured at branch age 0.
//!
//! # Recipient branch timeline
//!
//! `travel` is the horizontal distance from the dragon's start to the
//! recipient in native units, divided by 200. `impact` is `travel + 10`.
//!
//! | Branch age | Operations |
//! | --- | --- |
//! | 10 | Starts the dragon 4800 native units behind the acting actor, 1200 above the ground, heading to the recipient. |
//! | 25.. | Draws the fourteen body segments along the dragon's sixteen-sample path; the body fades in on body ages 24..=39. |
//! | 34 | Plays sound `0x69`. |
//! | impact | Starts the `HIKARI` light at the recipient, 32 `BIMU` rays on the ground below it and plays sound `0x241`; requests the arena darkening. |
//! | impact + 20 | Reveals the result. |
//! | impact + 40, + 60 | Starts thirty frames of `JO_1` or `JO_2` sparks at the acting actor and plays sound `0x1f` or `8`. |
//! | impact + 90 | Requests the arena return and ends the branch. |
//!
//! After it reaches the recipient, the dragon circles and climbs. It births a
//! rising `JO_A` spark on a random segment each frame and fades out from body
//! age `travel + 51`.
//!
//! Each `BIMU` ray starts on a random group of its bank and advances one group
//! per frame.
//!
//! # Arena darkening
//!
//! The darkening requests share a global stage fade. A request starts a fade
//! from the current value to its target in ten equal Q16 steps only when no
//! fade runs; requests during a running fade have no effect. Impacts request
//! `0x1000` and branch ends request zero. The definition simulates the
//! requests of every branch as one arena fade curve from the first impact.

use crate::native::velocity;
use lifestream_battle::authoring::asset::{palette_row, EffectBlend, MeshBlend};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow, RecipientSpacing},
    recipe::{
        AnchorSlot, ArenaFadeRecipe, ArenaTarget, ContinuityKey, EffectAnchor, EffectOperation,
        MeshAnimation, MeshAssetId, MeshRecipe, MeshSample, ParticleDistribution,
        ParticleIntegrator, ParticleRecipe, PointSelection, SoundRecipe, SoundVoice, SpriteAssetId,
        SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_types::SoundChannel;
use rand::RngExt;
use std::{borrow::Cow, sync::Arc};

const IMPACT_SOUND: u16 = 0x241;

/// Declares a dragon part mesh with the native descriptor multiplier 25 and geometry in the battle root.
const fn part(asset: usize, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        geometry_directory: Some("ff7/data/battle"),
        ..MeshSource::new(asset, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares the dragon parts, the light, the ray and spark banks and the dispatch entry.
pub(crate) static DRAGON: EffectScript = EffectScript {
    name: "dragon",
    assets: &[
        part(0, "ff7/data/battle/limit3/d_m/head.rsd"),
        part(1, "ff7/data/battle/chest_1.rsd"),
        part(2, "ff7/data/battle/chest_2.rsd"),
        part(3, "ff7/data/battle/chest_3.rsd"),
        part(4, "ff7/data/battle/chest_4.rsd"),
        part(5, "ff7/data/battle/hip_1.rsd"),
        part(6, "ff7/data/battle/hip_2.rsd"),
        part(7, "ff7/data/battle/hip_3.rsd"),
        part(8, "ff7/data/battle/tail_1.rsd"),
        part(9, "ff7/data/battle/tail_2.rsd"),
        part(10, "ff7/data/battle/tail_3.rsd"),
        part(11, "ff7/data/battle/tail_4.rsd"),
        part(12, "ff7/data/battle/tail_5.rsd"),
        part(13, "ff7/data/battle/top.rsd"),
        part(14, "ff7/data/battle/l_fin.rsd"),
        part(15, "ff7/data/battle/r_fin.rsd"),
        part(16, "ff7/data/battle/upper.rsd"),
        part(17, "ff7/data/battle/tongue1.rsd"),
        part(18, "ff7/data/battle/tongue2.rsd"),
        part(19, "ff7/data/battle/tongue3.rsd"),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                20,
                "ff7/data/battle/limit3/d_m/hikari.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        ray(0, BIMU11, 0),
        ray(1, BIMU11, 1),
        ray(2, BIMU11, 2),
        ray(3, BIMU11, 3),
        ray(4, BIMU22, 0),
        ray(5, BIMU22, 1),
        ray(6, BIMU22, 2),
        ray(7, BIMU22, 3),
        EffectAsset::Sprite(SpriteSource::new(
            JO_1,
            "ff7/data/battle/limit3/d_m/jo_1.s",
            SpriteTextures::Single("ff7/data/battle/seffect1.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource {
            palette: JO_2_PALETTE,
            ..SpriteSource::new(
                JO_2,
                "ff7/data/battle/jo_2.s",
                SpriteTextures::Single("ff7/data/battle/seffect1.tex"),
                SpriteFrames::Range { start: 0, end: 8 },
                EffectBlend::Additive,
            )
        }),
        EffectAsset::Sprite(SpriteSource {
            palette: JO_A_PALETTE,
            ..SpriteSource::new(
                JO_A,
                "ff7/data/battle/limit3/d_m/jo_a.s",
                SpriteTextures::Single("ff7/data/battle/seffect1.tex"),
                SpriteFrames::Range { start: 0, end: 8 },
                EffectBlend::Additive,
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&DRAGON_START),
};

/// Names the first `BIMU` ray bank.
const BIMU11: &str = "ff7/data/battle/bimu11.s";

/// Names the second `BIMU` ray bank.
const BIMU22: &str = "ff7/data/battle/bimu22.s";

/// Lists the `BIMU` group orders for each start group.
static RAY_GROUPS: [[usize; 4]; 4] = [[0, 1, 2, 3], [1, 2, 3, 0], [2, 3, 0, 1], [3, 0, 1, 2]];

/// Declares a `BIMU` ray bank whose cycle starts on group `start`.
const fn ray(asset: usize, table: &'static str, start: usize) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource::new(
        asset,
        table,
        SpriteTextures::Single("ff7/data/battle/mod.tex"),
        SpriteFrames::Indices(&RAY_GROUPS[start]),
        EffectBlend::Additive,
    ))
}

/// Identifies the first `JO` spark bank.
const JO_1: usize = 8;

/// Identifies the second `JO` spark bank.
const JO_2: usize = 9;

/// Defines the `JO_2` palette row of stage page `seffect1`.
const JO_2_PALETTE: u8 = palette_row(0x7a47);

/// Identifies the rising `JO_A` spark bank.
const JO_A: usize = 10;

/// Defines the `JO_A` palette row of stage page `seffect1`.
const JO_A_PALETTE: u8 = palette_row(0x79c7);

/// Supplies the state cloned at each Dragon invocation.
static DRAGON_START: Dragon = Dragon { bodies: Vec::new() };

/// Moves a dragon for each recipient and plays its visuals.
///
/// Action bindings must supply at least one result recipient with a checked attachment.
#[derive(Clone)]
struct Dragon {
    /// Invocation-owned dragon state in recipient order, created at each branch age 0.
    bodies: Vec<Option<Body>>,
}

/// Retains a recipient branch's dragon path and fade between frames.
#[derive(Clone)]
struct Body {
    /// Acting point at branch age 0 in Bevy world units; every offset starts here.
    origin: Vec3,
    /// Recipient's base position at branch age 0 in Bevy world units.
    target: Vec3,
    /// Horizontal unit direction from the acting point to the recipient in Bevy world axes.
    heading: Vec3,
    /// Number of frames that the dragon flies toward the recipient.
    travel: u32,
    /// Path center in Bevy world units; the circling path turns around it.
    center: Vec3,
    /// Circling radius in Bevy world units, at most 8.
    radius: f32,
    /// Path samples in Bevy world units; the newest sample follows `cursor`.
    history: [Vec3; 16],
    /// Index of the next path sample to write.
    cursor: usize,
    /// Fade phase in `0..=16`; 16 shows the body without darkening.
    phase: u32,
    /// Reports whether the body still moves and draws.
    alive: bool,
}

/// Defines the frames between the starts of successive recipient branches.
const INTERVAL: u32 = 4;

/// Starts each recipient branch four frames after the previous one.
const SPACING: RecipientSpacing = RecipientSpacing::Fixed(INTERVAL);

/// Identifies the acting point captured at branch age 0.
const ORIGIN: usize = 0;

/// Identifies the acting point captured when a spark emitter starts.
const SPARK_ORIGIN: usize = 1;

/// Identifies the recipient's base position captured at branch age 0.
const TARGET: usize = 2;

/// Defines the branch age that starts the dragon.
const LAUNCH_AGE: u32 = 10;

/// Defines the branch age that plays the flight sound.
const FLIGHT_SOUND_AGE: u32 = 34;

/// Defines the frames from the impact to the branch end.
const IMPACT_TICKS: u32 = 90;

/// Defines the light and ray duration in battle frames.
const LIGHT_TICKS: u32 = 60;

/// Defines the number of frames of each spark emitter.
const EMITTER_TICKS: u32 = 30;

/// Defines the stage fade steps of each darkening request.
const FADE_TICKS: i32 = 10;

/// Defines the arena darkening color: raw stage RGB `(16, 16, 16)`.
const SHADE: Vec3 = Vec3::splat(color::flat(16));

/// Lists the head segment's meshes: `HEAD`, `L_FIN`, `R_FIN` and `UPPER`.
const HEAD_MESHES: [usize; 4] = [0, 14, 15, 16];

/// Returns the light phase at light age `age`: it rises by 8 on ages 0..=15 and falls by 8 on ages 45..=59.
const fn light_phase(age: u32) -> u32 {
    if age <= 16 {
        age * 8
    } else if age <= 45 {
        128
    } else {
        128 - (age - 45) * 8
    }
}

/// Returns the ray colors: native RGB equals the light phase.
const fn ray_colors() -> [Vec4; LIGHT_TICKS as usize] {
    let mut colors = [Vec4::ZERO; LIGHT_TICKS as usize];
    let mut age = 0;
    while age < LIGHT_TICKS as usize {
        let intensity = color::modulation(light_phase(age as u32) as i32);
        colors[age] = Vec4::new(intensity, intensity, intensity, 1.0);
        age += 1;
    }
    colors
}

/// Lists the ray colors in light age order.
static RAY_COLORS: [Vec4; LIGHT_TICKS as usize] = ray_colors();

/// Returns the mesh rotation that turns local -Z onto `direction`, with local X horizontal.
///
/// The native basis puts local +Z on the native direction and local X on the
/// horizontal perpendicular `(d.z, 0, -d.x)`. In Bevy axes this is the
/// horizontal axis `(-D.z, 0, D.x)`. A zero direction returns the identity.
fn basis(direction: Vec3) -> Quat {
    let Some(forward) = direction.try_normalize() else {
        return Quat::IDENTITY;
    };
    let side = Vec3::new(-forward.z, 0.0, forward.x)
        .try_normalize()
        .unwrap_or(Vec3::X);
    let back = -forward;
    Quat::from_mat3(&Mat3::from_cols(side, back.cross(side), back))
}

/// Returns the placement saved in `slot` without a camera-ray offset.
fn flat(slot: usize) -> EffectAnchor {
    EffectAnchor::saved(slot).unshifted()
}

/// Returns a stationary or rising sprite with palette row `palette` at world offset `offset` from saved slot `slot`.
///
/// Native Q12 scale 0x3000 is 3.0.
fn spark(asset: usize, palette: u8, slot: usize, offset: Vec3, velocity: Vec3) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(SpriteAssetId(asset)),
            palettes: SpriteChoice::Fixed(palette),
            anchor: flat(slot),
            scale: SpriteScale::uniform(3.0),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: offset },
            velocity: VectorSpread::Fixed { value: velocity },
        },
        ..ParticleRecipe::DEFAULT
    })
}

impl Body {
    /// Places a dragon for the acting point `origin` and the recipient base position `target`.
    ///
    /// The dragon starts 4800 native units (48 world units) behind the acting
    /// point at native Y -1200 (Bevy Y 12). It flies 200 native units (2 world
    /// units) per frame for `distance / 200` frames.
    fn new(origin: Vec3, target: Vec3) -> Self {
        let heading = Vec3::new(target.x - origin.x, 0.0, target.z - origin.z)
            .try_normalize()
            .unwrap_or(Vec3::NEG_Z);
        let start = Vec3::new(origin.x, 12.0, origin.z) - heading * 48.0;
        let distance = Vec3::new(target.x - start.x, 0.0, target.z - start.z).length();
        Self {
            origin,
            target,
            heading,
            // World distance d is native 100 * d; native travel is native distance / 200.
            travel: (distance / 2.0) as u32,
            center: start,
            radius: 0.0,
            history: [start; 16],
            cursor: 0,
            phase: 0,
            alive: true,
        }
    }

    /// Returns the path sample `offset` steps older than the next write position.
    fn sample(&self, offset: usize) -> Vec3 {
        self.history[(self.cursor + offset) & 15]
    }

    /// Draws the body at body age `age`, then advances its path and fade.
    ///
    /// After the dragon reaches the recipient it also births a rising `JO_A` spark.
    fn advance(&mut self, context: &mut EffectContext, recipient: usize, age: u32) -> Result<()> {
        if age > 14 {
            // Native black mix is 0x1000 - 0x100 * phase.
            let shade = 1.0 - self.phase as f32 / 16.0;
            let mut branch = context.branch(Some(recipient), 0);
            for segment in 0..14 {
                let near = self.sample(segment + 1);
                let far = self.sample(segment + 2);
                // Native Q12 scale is 0x2800 for the first two segments and 0x3000 for the others.
                let scale = if segment < 2 { 2.5 } else { 3.0 };
                let sample = MeshSample {
                    transform: Transform {
                        translation: near - self.origin,
                        rotation: basis(far - near),
                        scale: Vec3::splat(scale),
                    },
                    display_mix: Vec4::new(0.0, 0.0, 0.0, shade),
                    ..MeshSample::IDENTITY
                };
                let meshes = if segment == 0 {
                    // The tongue cycles through `TONGUE1..3` by body age.
                    let tongue = 17 + (age % 3) as usize;
                    HEAD_MESHES.iter().cloned().chain([tongue]).collect()
                } else {
                    vec![segment]
                };
                // Each segment part continues its draw of the previous body age.
                for (part, mesh) in meshes.into_iter().enumerate() {
                    branch.start(EffectOperation::Mesh(MeshRecipe {
                        mesh: MeshAssetId(mesh),
                        anchor: EffectAnchor::saved(ORIGIN),
                        animation: MeshAnimation::Samples(Arc::from([sample.clone()])),
                        continuity: Some(ContinuityKey((8 * segment + part) as u16)),
                        ..MeshRecipe::DEFAULT
                    }))?;
                }
            }
        }
        // Native Y points down: a native step `s` moves the path by Bevy `-s`.
        if age < self.travel {
            self.center += self.heading * 2.0;
            // Native Y adds (sin(age * 400) * 120) >> 12.
            self.center.y -=
                ((age * 400) as f32 * Angle::RADIANS_PER_UNIT).sin() * 120.0 * BATTLE_SCALE;
        } else {
            // The radius rises by native 80 per frame up to 800.
            self.radius = (self.radius + 0.8).min(8.0);
            // Native Y adds ((sin(age * 0x200) * 50) >> 12) - 100.
            self.center.y -=
                (((age << 9) as f32 * Angle::RADIANS_PER_UNIT).sin() * 50.0 - 100.0) * BATTLE_SCALE;
        }
        if age > self.travel + 5 {
            let segment = context.random.random_range(1..15usize);
            let jitter = Vec3::new(
                context.random.random_range(-500..500) as f32,
                context.random.random_range(-500..500) as f32,
                context.random.random_range(-500..500) as f32,
            ) * BATTLE_SCALE;
            // The native rise of -100 per frame points up.
            let offset = self.history[(self.cursor + segment) & 15] - self.origin + jitter;
            context.branch(Some(recipient), 0).start(spark(
                JO_A,
                JO_A_PALETTE,
                ORIGIN,
                offset,
                velocity(IVec3::new(0, -100, 0)),
            ))?;
        }
        // Native path point (x + sin(age * 0x100) * r, y, z + cos(age * 0x100) * r)
        // converts to Bevy (x + sin * r, y, z - cos * r).
        let angle = (age << 8) as f32 * Angle::RADIANS_PER_UNIT;
        self.history[self.cursor] =
            self.center + Vec3::new(angle.sin(), 0.0, -angle.cos()) * self.radius;
        self.cursor = (self.cursor + 15) & 15;
        if (24..40).contains(&age) {
            self.phase += 1;
        }
        if age > self.travel + 50 {
            self.phase = self.phase.saturating_sub(1);
            if self.phase == 0 {
                self.alive = false;
            }
        }
        Ok(())
    }

    /// Starts the light, the rays and the impact sound at the recipient.
    ///
    /// The rays lie at native Y 0, the ground below the recipient.
    fn impact(&self, context: &mut EffectContext, recipient: usize) -> Result<()> {
        let target = self.target - self.origin;
        let ground = Vec3::new(self.target.x, 0.0, self.target.z) - self.origin;
        let light: Vec<_> = (0..LIGHT_TICKS)
            .map(|age| MeshSample {
                transform: Transform {
                    translation: target,
                    // The native Q12 scale is phase * 80.
                    scale: Vec3::splat(Q12((light_phase(age) * 80) as i32).to_f32()),
                    ..Transform::IDENTITY
                },
                ..MeshSample::IDENTITY
            })
            .collect();
        let mut branch = context.branch(Some(recipient), 0);
        branch.start(EffectOperation::Mesh(MeshRecipe {
            mesh: MeshAssetId(20),
            anchor: EffectAnchor::saved(ORIGIN),
            animation: MeshAnimation::Samples(light.into()),
            ..MeshRecipe::DEFAULT
        }))?;
        branch.start(EffectOperation::Sound {
            voice: SoundVoice::Channel(SoundChannel::Channel2),
            recipe: SoundRecipe::at(IMPACT_SOUND, flat(TARGET)),
        })?;
        for ray in 0..32u32 {
            // The bank and the start group are random.
            let asset =
                context.random.random_range(0..2usize) * 4 + context.random.random_range(0..4usize);
            // Ray n leaves at native angle n * 0x80 with radius phase * 8. Native
            // (sin, 0, cos) converts to Bevy (sin, 0, -cos).
            let angle = (ray << 7) as f32 * Angle::RADIANS_PER_UNIT;
            let direction = Vec3::new(angle.sin(), 0.0, -angle.cos());
            let path: Arc<[Vec3]> = (0..LIGHT_TICKS)
                .map(|age| ground + direction * (light_phase(age) * 8) as f32 * BATTLE_SCALE)
                .collect();
            let start = path.first().cloned().unwrap_or(ground);
            context
                .branch(Some(recipient), ray)
                .start(EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        assets: SpriteChoice::Fixed(SpriteAssetId(asset)),
                        playback: SpritePlayback::Cycle {
                            ticks: LIGHT_TICKS as u16,
                        },
                        color: SpriteColor::Steps(&RAY_COLORS),
                        anchor: flat(ORIGIN),
                        // Native Q12 scale 0x3000 is 3.0.
                        scale: SpriteScale::uniform(3.0),
                        ..SpriteRecipe::DEFAULT
                    },
                    distribution: ParticleDistribution::Independent {
                        position: VectorSpread::Fixed { value: start },
                        velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                    },
                    integrator: ParticleIntegrator::Path(path),
                    ..ParticleRecipe::DEFAULT
                }))?;
        }
        Ok(())
    }
}

/// Returns the arena fade weights from age `first` through ten frames after age `last`.
///
/// `requests` lists the ages and Q12 targets of the stage fade requests. A
/// request starts a fade only when none runs: the Q16 value starts at the
/// current Q12 fade `f` and moves by `(target * 0x10000 - (f << 16)) / 10` on
/// its age and the next nine frames. The Q12 fade maps to the weight
/// `min(f >> 4, 255) / 255`.
fn fade_curve(requests: &[(u32, i32)], first: u32, last: u32) -> Vec<f32> {
    let mut value = 0i32;
    let mut fade: Option<(i32, i32)> = None;
    (first..last + FADE_TICKS as u32)
        .map(|age| {
            if fade.is_none() {
                // A request restarts the accumulator from the current Q12 fade.
                let start = (value >> 16) << 16;
                fade = requests
                    .iter()
                    .find(|(request, _)| *request == age)
                    .map(|(_, target)| {
                        value = start;
                        ((target * 0x10000 - start) / FADE_TICKS, FADE_TICKS)
                    });
            }
            if let Some((step, remaining)) = fade {
                value += step;
                fade = (remaining > 1).then_some((step, remaining - 1));
            }
            color::stage_weight(value >> 16)
        })
        .collect()
}

impl EffectBehavior for Dragon {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        if context.age == 0 {
            self.bodies = vec![None; context.recipient_points.len()];
        }
        let ages = context.recipient_ages(&SPACING)?;
        for (recipient, age) in ages.iter().cloned() {
            if age == 0 {
                let origin = context
                    .source
                    .as_ref()
                    .map(|source| source.position)
                    .context("dragon requires the acting actor's attachment")?;
                let target = context
                    .recipient_points
                    .get(recipient)
                    .cloned()
                    .flatten()
                    .context("dragon requires each recipient's attachment")?
                    .placement;
                let slot = self
                    .bodies
                    .get_mut(recipient)
                    .context("dragon body is absent")?;
                *slot = Some(Body::new(origin, target));
                let mut branch = context.branch(Some(recipient), 0);
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(ORIGIN),
                    anchor: EffectAnchor::source(PointSelection::Attachment(0)),
                })?;
                branch.start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(TARGET),
                    anchor: EffectAnchor::recipient(PointSelection::Placement),
                })?;
            }
            let body = self
                .bodies
                .get(recipient)
                .cloned()
                .flatten()
                .context("dragon body is absent")?;
            let impact = body.travel + LAUNCH_AGE;
            if age == FLIGHT_SOUND_AGE {
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::sound(SoundRecipe::at(
                        0x69,
                        EffectAnchor::saved(ORIGIN),
                    )))?;
            }
            if age == impact {
                body.impact(context, recipient)?;
            }
            if age == impact + 20 {
                context
                    .branch(Some(recipient), 0)
                    .start(EffectOperation::RevealRecipient)?;
            }
            for (start, asset, palette, sound) in [
                (impact + 40, JO_1, 0, 0x1f),
                (impact + 60, JO_2, JO_2_PALETTE, 8),
            ] {
                let Some(emitter) = age.checked_sub(start).filter(|age| *age < EMITTER_TICKS)
                else {
                    continue;
                };
                if emitter == 0 {
                    let mut branch = context.branch(Some(recipient), 0);
                    branch.start(EffectOperation::CaptureAnchor {
                        slot: AnchorSlot(SPARK_ORIGIN),
                        anchor: EffectAnchor::source(PointSelection::Attachment(0)),
                    })?;
                    // The sound pans at the acting point saved at branch age 0.
                    branch.start(EffectOperation::sound(SoundRecipe::at(
                        sound,
                        EffectAnchor::saved(ORIGIN),
                    )))?;
                }
                for _ in 0..2 {
                    let angle =
                        context.random.random_range(0..0x1000) as f32 * Angle::RADIANS_PER_UNIT;
                    let rise = context.random.random_range(0..600) as f32;
                    // Native offset (400 sin, age * 30 - 800 + random % 600, 400 cos)
                    // converts to Bevy (4 sin, -(age * 30 - 800 + random % 600) * 0.01, -4 cos).
                    let offset = Vec3::new(
                        4.0 * angle.sin(),
                        -((emitter * 30) as f32 - 800.0 + rise) * BATTLE_SCALE,
                        -4.0 * angle.cos(),
                    );
                    context.branch(Some(recipient), 0).start(spark(
                        asset,
                        palette,
                        SPARK_ORIGIN,
                        offset,
                        Vec3::ZERO,
                    ))?;
                }
            }
            if let Some(body_age) = age.checked_sub(LAUNCH_AGE) {
                let Some(Some(body)) = self.bodies.get_mut(recipient) else {
                    continue;
                };
                if body.alive {
                    body.advance(context, recipient, body_age)?;
                }
            }
        }
        // The fade curve needs every branch's travel; the dragon's 4800-unit lead keeps
        // each travel at 24 frames or more, so all branches start before the first impact.
        let Some(requests) = self
            .bodies
            .iter()
            .enumerate()
            .map(|(recipient, body)| {
                let start = recipient as u32 * INTERVAL + body.as_ref()?.travel + LAUNCH_AGE;
                Some([(start, 0x1000), (start + IMPACT_TICKS, 0)])
            })
            .collect::<Option<Vec<_>>>()
        else {
            return Ok(Flow::Running);
        };
        let first = requests
            .iter()
            .map(|[(impact, _), _]| *impact)
            .min()
            .unwrap_or(0);
        let last = requests.iter().map(|[_, (end, _)]| *end).max().unwrap_or(0);
        if context.age == first {
            let requests: Vec<_> = requests.into_iter().flatten().collect();
            let samples = fade_curve(&requests, first, last);
            context.branch(None, 0).start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(samples),
                    color: SHADE,
                },
                target: ArenaTarget::Mix,
            })?;
        }
        Ok(Flow::until(context.age >= last + FADE_TICKS as u32))
    }
}
