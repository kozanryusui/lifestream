//! Defines Earth Rave's actor walk, red screen, magma, smoke, lava and rocks at five strikes.
//!
//! [`EarthRave`] runs an invocation-wide timeline. Strike `n` reveals result
//! occurrence `n` and births its burst at the acting actor's attachment 10.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0..=135 | Draws the additive red screen quad with raw red `3 * age` through age 16, `48` through age 118, then falling by `3` per frame |
//! | 0..=135 | Walks the acting actor to the recipients and back ([`Walk::advance`]) |
//! | 24, 40, 58, 64, 74, 93, 108, 114, 122 | Starts the acting actor's ground flashes |
//! | 31, 36, 50, 66, 80, 89, 105, 109 | Plays sounds `0x158`, `0x6d`, `0x6d`, `0x8d`, `0x18f`, `0x98`, `0x18f` and `0x98` |
//! | 36, 50, 66, 89, 109 | Reveals occurrence `n` and starts strike `n`; strikes 3 and 4 with a displayed amount also shake the camera for three frames |
//! | 136 | Ends the effect |
//!
//! # Strikes
//!
//! | Strike | Contents |
//! | --- | --- |
//! | 0, 1 | Magma. |
//! | 2 | Magma and twelve `KEMU1` smoke sprites. |
//! | 3, 4 | Magma, smoke, the `YOUGAN1` lava pool and `n + 8` `ISI` rocks. |
//!
//! A strike saves the acting actor's attachment 10 as its strike point. Magma
//! births twelve `MAGUMA` particles on each of the strike's first two frames
//! ([`magma`]); they draw from the frame after their birth. Strike 0 and strikes
//! whose occurrence shows no positive amount use the weak launch, the others
//! the strong launch. An occurrence without a displayed amount (miss, no number,
//! instant Death, restoration) births only the magma. Raw gray falls from `128`
//! by `8` per frame.
//!
//! Smoke starts at the strike point, flies in random directions at `68..=347`
//! native units per frame, losing `1/16` of its speed each frame, and shows the
//! sixteen `KEMU1` groups in raw RGB `(86, 100, 80)`. Each smoke sheet turns its
//! texture top onto its launch direction by the shortest turn and stretches
//! along it by `1/16` per frame.
//!
//! The lava pool lies on the ground below the strike point with a random
//! heading, turning at `240..=459` angle units per frame and losing `1/32` of
//! that rate each frame. Its Q12 scale starts at
//! `((n - 2) * 200 + 1300) * 0x1000 / 1000` and shrinks by a rate that starts at
//! `scale / 7` and loses `1/16` each frame. It draws nine frames.
//!
//! A rock starts up to `900` native units from the strike point on each ground
//! axis and `70 + (n - 2) * 30 + 0..=779` native units above the ground. It rises at
//! `16 + (n - 2) * 10 + 0..=97` native units per frame, gaining `1/7` each frame,
//! and turns at `74..=201` (pitch) and `96..=167` (roll) angle units per frame.
//! Its Q12 scale is `((n * 16 + 200) * 0x1000 / 600) * (0x500..=0xeff) >> 12`. It
//! draws ten frames with the loaded rock material, then seven additive frames
//! that mix toward black by `(age - 10) * 21 / 128`.
//!
//! Native `(x, y, z)` converts to Bevy `(x, -y, -z) * 0.01`; native units per
//! battle frame convert to particle velocity by `0.01 * 30`.
//!
//! # Differences from the original
//!
//! - The original reads a result byte for every contact without checking the
//!   occurrence count, so fewer than five occurrences read past the list.
//!   Lifestream keeps the actor in place for missing occurrences (invalid reads).
//! - The original does not restore the actor's yaw; the actor stream turns it
//!   later. Lifestream's staging returns the birth yaw when the effect ends.

use crate::native::{native, world, world_vec};
use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_fixed::{Angle, Q12Vec2, Q12};

use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, QuadSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ActorVisual, AnchorSlot, CameraLift, CameraRecipe, EffectAnchor, EffectOperation,
        FrameHeading, FrameRecipe, FrameSlot, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe,
        MeshSample, ParticleDistribution, ParticleIntegrator, ParticleRecipe, PointSelection,
        RadialSample, ScreenOrigin, SoundRecipe, SpriteAngle, SpriteAssetId, SpriteBasis,
        SpriteChoice, SpriteColor, SpriteOrientation, SpritePlayback, SpriteRecipe, SpriteSample,
        SpriteScale, SpriteTrack, StageCoincident, StageFacing, StageFollow, StageHinge,
        StageOrigin, StagePhase, StageRecipe, StageSelection, TrackPlane, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_battle::authoring::{color, BATTLE_RATE};

use anyhow::Result;
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::{borrow::Cow, f32::consts::PI, sync::Arc};

/// Declares the rock and lava meshes for one material.
const fn rock(asset: usize, descriptor: &'static str, blend: MeshBlend) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        // The native descriptor multiplier 100 precedes world-unit conversion.
        scale: 100.0,
        texture_directory: Some("ff7/data/battle/limit3/e_r"),
        ..MeshSource::new(asset, descriptor, blend)
    })
}

/// Declares the magma and smoke banks, the rock pairs, the lava pool and the dispatch entry.
pub(crate) static EARTH_RAVE: EffectScript = EffectScript {
    name: "earth-rave",
    assets: &[
        EffectAsset::Sprite(SpriteSource::new(
            0,
            "ff7/data/battle/limit3/e_r/kemu1.s",
            SpriteTextures::Single("ff7/data/battle/limit3/e_r/kemu1.tex"),
            SpriteFrames::Range { start: 0, end: 16 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            1,
            "ff7/data/battle/maguma.s",
            SpriteTextures::Single("ff7/data/battle/magma.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )),
        // Rocks draw opaque for ten frames, then use additive copies.
        rock(
            0,
            "ff7/data/battle/limit3/e_r/isi1.rsd",
            MeshBlend::Fixed(EffectBlend::Opaque),
        ),
        rock(
            1,
            "ff7/data/battle/limit3/e_r/isi2.rsd",
            MeshBlend::Fixed(EffectBlend::Opaque),
        ),
        rock(
            2,
            "ff7/data/battle/limit3/e_r/isi3.rsd",
            MeshBlend::Fixed(EffectBlend::Opaque),
        ),
        rock(
            3,
            "ff7/data/battle/limit3/e_r/isi4.rsd",
            MeshBlend::Fixed(EffectBlend::Opaque),
        ),
        rock(
            4,
            "ff7/data/battle/limit3/e_r/isi1.rsd",
            MeshBlend::Fixed(EffectBlend::Additive),
        ),
        rock(
            5,
            "ff7/data/battle/limit3/e_r/isi2.rsd",
            MeshBlend::Fixed(EffectBlend::Additive),
        ),
        rock(
            6,
            "ff7/data/battle/limit3/e_r/isi3.rsd",
            MeshBlend::Fixed(EffectBlend::Additive),
        ),
        rock(
            7,
            "ff7/data/battle/limit3/e_r/isi4.rsd",
            MeshBlend::Fixed(EffectBlend::Additive),
        ),
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            ..MeshSource::new(
                8,
                "ff7/data/battle/yougan1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Quad(QuadSource::viewport(
            MeshAssetId(OVERLAY),
            EffectBlend::Additive,
        )),
    ],
    entries: &EffectScriptEntry::start(&EARTH_RAVE_START),
};

/// Supplies the state cloned at each Earth Rave invocation.
static EARTH_RAVE_START: EarthRave = EarthRave {
    pending: Vec::new(),
    magma: Vec::new(),
    walk: Walk {
        home: IVec2::ZERO,
        position: IVec2::ZERO,
        contact: IVec2::ZERO,
        step: IVec2::ZERO,
        yaw: 0,
        shown: None,
    },
};

/// Bursts magma, smoke, lava and rocks at each strike and reveals its occurrence.
#[derive(Clone)]
struct EarthRave {
    /// Rock fade clips waiting for their start age, with their occurrence index.
    pending: Vec<(u32, usize, MeshRecipe)>,
    /// Magma particles born on the current frame with their occurrence index, started on the next frame.
    magma: Vec<(usize, EffectOperation)>,
    /// Acting actor's placement on the owner clock.
    walk: Walk,
}

/// Holds the acting actor's native placement on the owner clock.
///
/// Positions are native X/Z; the native height keeps its birth value.
#[derive(Clone)]
struct Walk {
    /// Native X/Z of the birth placement.
    home: IVec2,
    /// Native X/Z of the current placement.
    position: IVec2,
    /// Native X/Z of the first contact point.
    contact: IVec2,
    /// Native X/Z step of the current approach or return.
    step: IVec2,
    /// Native yaw in `0x1000` units per turn.
    yaw: i32,
    /// Placement and yaw of the latest staging track.
    shown: Option<(IVec2, i32)>,
}

/// Identifies the red screen overlay quad.
const OVERLAY: usize = 9;

/// Selects the strike point: the acting actor's attachment 10, sampled at the strike's start.
const STRIKE_POINT: EffectAnchor = EffectAnchor::source(PointSelection::Attachment(10));

/// Identifies the world-axis frame at the acting actor's birth placement.
const HOME_FRAME: usize = 0;

/// Lists the ages that move the acting actor to the contact of occurrences 1 through 4.
const CONTACT_AGES: [u32; 4] = [40, 58, 74, 93];

/// Lists the ages that start the acting actor's ground flashes.
const GROUND_FLASHES: [u32; 9] = [24, 40, 58, 64, 74, 93, 108, 114, 122];

/// Lists the strike ages; strike `n` reveals occurrence `n`.
const STRIKE_AGES: [u32; 5] = [36, 50, 66, 89, 109];

/// Lists the sound cues by age.
const SOUNDS: [(u32, u16); 8] = [
    (31, 0x158),
    (36, 0x6d),
    (50, 0x6d),
    (66, 0x8d),
    (80, 0x18f),
    (89, 0x98),
    (105, 0x18f),
    (109, 0x98),
];

/// Defines the age that ends the effect and the length of the red overlay.
const RETURN_AGE: u32 = 136;

/// Defines the magma lifetime in battle frames.
const MAGMA_TICKS: u16 = 15;

/// Defines the rock frames drawn opaque.
const ROCK_SOLID: usize = 10;

/// Defines the rock lifetime in battle frames.
const ROCK_TICKS: usize = 17;

/// Defines the lava lifetime in battle frames.
const LAVA_TICKS: usize = 9;

/// Lists the magma colors: raw gray `128 - age * 8`.
static MAGMA_COLORS: [Vec4; MAGMA_TICKS as usize] = {
    let mut colors = [Vec4::ONE; MAGMA_TICKS as usize];
    let mut age = 1;
    while age < MAGMA_TICKS as usize {
        let value = color::modulation(128 - 8 * age as i32);
        colors[age] = Vec4::new(value, value, value, 1.0);
        age += 1;
    }
    colors
};

/// Defines the smoke lifetime: one display frame for each `KEMU1` group.
const SMOKE_FRAMES: i32 = 16;

/// Defines the smoke color: raw RGB `(86, 100, 80)`.
const SMOKE_COLOR: Vec4 = Vec4::new(
    color::modulation(86),
    color::modulation(100),
    color::modulation(80),
    1.0,
);

/// Returns the red overlay intensity for an owner age in raw color units.
fn overlay(age: u32) -> u32 {
    match age {
        0 => 0,
        1..17 => age * 3,
        17..119 => 48,
        _ => 48u32.saturating_sub((age - 119) * 3),
    }
}

impl EarthRave {
    /// Starts strike `strike` at its occurrence's recipient.
    fn strike(&mut self, context: &mut EffectContext, strike: usize, age: u32) -> Result<()> {
        // The displayed word is the amount or a negative sentinel; strike 0 always
        // passes the sentinel to its magma.
        let shown = context
            .outcomes
            .get(strike)
            .and_then(|outcome| outcome.amount);
        let strong = strike > 0 && shown.is_some_and(|points| points >= 1);
        let local = age - STRIKE_AGES[strike];
        if local == 0 {
            context
                .branch(Some(strike), 0)
                .start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(0),
                    anchor: STRIKE_POINT,
                })?;
        }
        let point = EffectAnchor::saved(0);
        let ground = point.clone().ground();
        if local < 2 {
            // Native Y of the strike point: Bevy Y negated, times 100.
            let base = context
                .source
                .as_ref()
                .and_then(|source| source.attachments.get(10).cloned().flatten())
                .map_or(0, |attachment| {
                    (-attachment.y / BATTLE_SCALE).round() as i32
                });
            for _ in 0..12 {
                let particle = magma(&mut context.random, strong, local as i32, base);
                self.magma.push((strike, particle));
            }
        }
        let mut branch = context.branch(Some(strike), 0);
        // A negative displayed word ends the strike after its magma.
        if shown.is_none() {
            return Ok(());
        }
        if strike >= 2 && local == 1 {
            branch.start(EffectOperation::ParticleBurst(ParticleRecipe {
                sprite: SpriteRecipe {
                    assets: SpriteChoice::Fixed(SpriteAssetId(0)),
                    color: SpriteColor::Fixed { color: SMOKE_COLOR },
                    anchor: point.clone(),
                    // (0xa00..=0xfff) * 0x2580 >> 12 = 0x1770..=0x257f.
                    scale: SpriteScale::UniformRange {
                        min: Q12(0x1770).to_f32(),
                        max: Q12(0x257f).to_f32(),
                    },
                    // The sheet's texture top points along the launch direction.
                    orientation: SpriteOrientation::Euler {
                        basis: SpriteBasis::Velocity,
                        angles: VectorSpread::Fixed { value: Vec3::ZERO },
                        rates: VectorSpread::Fixed { value: Vec3::ZERO },
                    },
                    track: Some(Arc::new(SpriteTrack {
                        // Each drawn frame adds `sy >> 4` to the Y scale, so frame n draws
                        // about (17 / 16)^n of the birth scale along the direction.
                        samples: (0..SMOKE_FRAMES)
                            .map(|age| SpriteSample {
                                offset: Vec2::ZERO,
                                scale: Vec2::new(1.0, (17.0_f32 / 16.0).powi(age)),
                                roll: 0.0,
                                radial: RadialSample::Offset { distance: 0.0 },
                            })
                            .collect(),
                        orientation: SpriteAngle::Fixed { angle: 0.0 },
                        plane: TrackPlane::Camera,
                    })),
                    ..SpriteRecipe::DEFAULT
                },
                count: 12,
                distribution: ParticleDistribution::Independent {
                    position: VectorSpread::Fixed { value: Vec3::ZERO },
                    velocity: VectorSpread::TiltedAxis {
                        axis: Dir3::Y,
                        magnitude: Vec2::new(68.0, 347.0) * BATTLE_SCALE * BATTLE_RATE,
                        spread: Vec3::new(PI, 0.0, PI),
                    },
                },
                // Each frame removes v >> 4 after the move.
                velocity_scale: Vec3::splat(15.0 / 16.0),
                integrator: ParticleIntegrator::PositionFirst,
                ..ParticleRecipe::DEFAULT
            }))?;
        }
        if strike < 3 || local != 0 {
            return Ok(());
        }
        let level = strike as i32 - 2;
        // Lava: yaw, turn rate, Q12 scale and shrink rate.
        let mut yaw = context.random.random_range(0..0x1000) as f32;
        let mut turn = context.random.random_range(240..460) as f32;
        let mut size = Q12::ratio(level * 200 + 1300, 1000).0 as f32;
        let mut shrink = size / 7.0;
        let lava: Arc<[MeshSample]> = (0..LAVA_TICKS)
            .map(|_| {
                let sample = MeshSample {
                    transform: Transform {
                        // A native yaw is a Bevy yaw in the opposite direction.
                        rotation: Quat::from_rotation_y(-yaw * Angle::RADIANS_PER_UNIT),
                        scale: Vec3::splat(size.max(0.0) / 4096.0),
                        ..Transform::IDENTITY
                    },
                    ..MeshSample::IDENTITY
                };
                yaw += turn;
                turn -= (turn / 32.0).floor();
                size -= shrink;
                shrink -= (shrink / 16.0).floor();
                sample
            })
            .collect();
        context
            .branch(Some(strike), 0)
            .start(EffectOperation::Mesh(MeshRecipe {
                mesh: MeshAssetId(8),
                anchor: ground.clone(),
                animation: MeshAnimation::Samples(lava),
                ..MeshRecipe::DEFAULT
            }))?;
        for _ in 0..strike + 8 {
            let random = &mut context.random;
            let variant = random.random_range(0..4usize);
            // X/Z offsets random % 1800 - 900 around the strike point; Y is absolute.
            let mut position = Vec3::new(
                random.random_range(-900..900) as f32,
                -(random.random_range(0..780) + 70 + level * 30) as f32,
                random.random_range(-900..900) as f32,
            );
            let mut rise = -(random.random_range(0..98) + 16 + level * 10) as f32;
            let mut pitch = random.random_range(0..0x1000) as f32;
            let mut roll = pitch;
            let roll_speed = random.random_range(96..168) as f32;
            let pitch_speed = random.random_range(74..202) as f32;
            let scale =
                Q12(Q12::ratio(strike as i32 * 16 + 200, 600)
                    .mul(random.random_range(0x500..0xf00)))
                .to_f32();
            let samples: Vec<MeshSample> = (0..ROCK_TICKS)
                .map(|age| {
                    let fade = age.saturating_sub(ROCK_SOLID) as f32 * 21.0 / 128.0;
                    let sample = MeshSample {
                        transform: Transform {
                            // Native (x, y, z) converts to Bevy (x, -y, -z); native X turns keep
                            // their sign and native Z turns reverse.
                            translation: world_vec(position),
                            rotation: Quat::from_rotation_x(pitch * Angle::RADIANS_PER_UNIT)
                                * Quat::from_rotation_z(-roll * Angle::RADIANS_PER_UNIT),
                            scale: Vec3::splat(scale),
                        },
                        display_mix: Vec4::new(0.0, 0.0, 0.0, fade.min(1.0)),
                        ..MeshSample::IDENTITY
                    };
                    position.y += rise;
                    rise += (rise / 7.0).trunc();
                    pitch += pitch_speed;
                    roll += roll_speed;
                    sample
                })
                .collect();
            let (solid, fading) = samples.split_at(ROCK_SOLID);
            context
                .branch(Some(strike), 0)
                .start(EffectOperation::Mesh(MeshRecipe {
                    mesh: MeshAssetId(variant),
                    anchor: ground.clone(),
                    animation: MeshAnimation::Samples(solid.into()),
                    ..MeshRecipe::DEFAULT
                }))?;
            self.pending.push((
                age + ROCK_SOLID as u32,
                strike,
                MeshRecipe {
                    mesh: MeshAssetId(variant + 4),
                    anchor: ground.clone(),
                    animation: MeshAnimation::Samples(fading.into()),
                    ..MeshRecipe::DEFAULT
                },
            ));
        }
        Ok(())
    }
}

/// Builds a magma particle of a strike's worker age `worker`, with the strike point at native height `base`.
///
/// The particle starts `-100..=99` native units from the strike point on each
/// axis. The weak launch draws a planar speed `70..=159`, an upward speed
/// `60..=199`, gravity `8..=17` and a Q12 scale
/// `((0..0x700) + 0x400 - worker * 0x180) * 0x1800 >> 12`; the strong launch
/// draws `140..=329`, `120..=389`, `16..=35` and
/// `((0..0x900) + 0x600 - worker * 0x200) * 0x1800 >> 12`. After each draw it
/// moves by its velocity, the vertical speed adds the gravity, the gravity adds
/// `gravity >> 4` and the scale loses `64`. It ends after the draw that leaves
/// it below the ground or after fifteen draws.
fn magma(random: &mut SmallRng, strong: bool, worker: i32, base: i32) -> EffectOperation {
    let offset = IVec3::new(
        random.random_range(-100..100),
        random.random_range(-100..100),
        random.random_range(-100..100),
    );
    let angle = random.random_range(0..0x1000) as f32 * Angle::RADIANS_PER_UNIT;
    let (speed, rise, mut gravity, scale) = if strong {
        let speed = random.random_range(0..0xbe) + 0x8c;
        let rise = -(random.random_range(0..0x10e) + 0x78);
        let gravity = random.random_range(0..0x14) + 0x10;
        let scale = Q12(random.random_range(0..0x900) + 0x600 - worker * 0x200).mul(0x1800);
        (speed, rise, gravity, scale)
    } else {
        let speed = random.random_range(0..0x5a) + 0x46;
        let rise = -(random.random_range(0..0x8c) + 0x3c);
        let gravity = random.random_range(0..10) + 8;
        let scale = Q12(random.random_range(0..0x700) + 0x400 - worker * 0x180).mul(0x1800);
        (speed, rise, gravity, scale)
    };
    // Native velocity (-sin a * s, rise, cos a * s), truncated like the Q12 products.
    let mut velocity = IVec3::new(
        (-(angle.sin() * speed as f32)).trunc() as i32,
        rise,
        (angle.cos() * speed as f32).trunc() as i32,
    );
    let mut position = offset;
    let mut path = Vec::new();
    let mut samples = Vec::new();
    for age in 0..i32::from(MAGMA_TICKS) {
        path.push(world(position));
        samples.push(SpriteSample {
            offset: Vec2::ZERO,
            scale: Vec2::splat((scale - 64 * age).max(0) as f32 / scale.max(1) as f32),
            roll: 0.0,
            radial: RadialSample::Offset { distance: 0.0 },
        });
        position += velocity;
        velocity.y += gravity;
        gravity += gravity >> 4;
        if base + position.y > 0 {
            break;
        }
    }
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(SpriteAssetId(1)),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(0),
                ticks: path.len() as u16,
            },
            color: SpriteColor::Steps(&MAGMA_COLORS),
            anchor: EffectAnchor::saved(0),
            scale: SpriteScale::uniform(Q12(scale).to_f32()),
            track: Some(Arc::new(SpriteTrack {
                samples: samples.into(),
                orientation: SpriteAngle::Fixed { angle: 0.0 },
                plane: TrackPlane::Camera,
            })),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed {
                value: path.first().cloned().unwrap_or(Vec3::ZERO),
            },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::Path(path.into()),
        ..ParticleRecipe::DEFAULT
    })
}

/// Returns the native yaw of a Bevy facing: Bevy `Ry(t)` is native yaw `-t`.
fn yaw(rotation: &Quat) -> i32 {
    let forward = *rotation * Vec3::Z;
    (-forward.x.atan2(forward.z) / Angle::RADIANS_PER_UNIT).round() as i32
}

/// Returns a native contact point and yaw beside occurrence `index`'s recipient.
///
/// The distance `e` from the recipient's first attachment point is the sum of
/// both actors' native extents. The first contact (`first`) lies between the
/// acting actor and the recipient: with `h` the native angle `atan2(dx, dz)`
/// from the acting root to the recipient root, the contact is the point minus
/// `e * (sin h, cos h)` and the yaw `h + 0x800`. Later contacts lie in front of
/// the recipient: with its yaw `f`, the point plus `e * (sin f, -cos f)` and the
/// yaw `f + 0x800`.
fn contact(context: &EffectContext, index: usize, first: bool) -> Option<(IVec2, i32)> {
    let source = context.source.as_ref()?;
    let target = context.recipient_points.get(index).cloned().flatten()?;
    let reach = ((source.extent + target.extent) / BATTLE_SCALE).round();
    let point = native(target.position).xz().as_vec2();
    let (offset, facing) = if first {
        let delta = native(target.placement).xz() - native(source.placement).xz();
        // The original truncates the angle in 0x1000 units per turn.
        let heading = ((delta.x as f32).atan2(delta.y as f32) / Angle::RADIANS_PER_UNIT).trunc();
        let angle = heading * Angle::RADIANS_PER_UNIT;
        (-Vec2::new(angle.sin(), angle.cos()) * reach, heading as i32)
    } else {
        let facing = yaw(&target.rotation);
        let angle = Angle(facing).radians();
        (Vec2::new(angle.sin(), -angle.cos()) * reach, facing)
    };
    Some(((point + offset).as_ivec2(), facing + 0x800))
}

impl Walk {
    /// Advances the placement to owner age `age` and returns its staging track when it changed.
    ///
    /// | Ages | Placement |
    /// | --- | --- |
    /// | 0 | Birth placement, turned toward the first contact |
    /// | 15..=20 | Moves 50 native units per frame toward the first contact |
    /// | 21..=23 | Moves a third of the remaining distance per frame |
    /// | 40, 58, 74, 93 | Stands at the contact of occurrences 1 to 4 and turns toward it |
    /// | 114..=121 | Moves an eighth of the distance home per frame |
    /// | 122..=135 | Stands at the birth placement |
    fn advance(&mut self, context: &EffectContext, age: u32) -> Option<EffectOperation> {
        match age {
            0 => {
                let source = context.source.as_ref()?;
                self.home = native(source.placement).xz();
                self.position = self.home;
                let (contact, yaw) = contact(context, 0, true)?;
                self.contact = contact;
                self.yaw = yaw;
            }
            15..=20 => {
                if age == 15 {
                    // The Q12 unit direction times 50, shifted right by 12.
                    let direction = (self.contact - self.position).as_vec2().normalize_or_zero();
                    let unit = Q12Vec2::from_vec2_trunc(direction).0;
                    self.step = Q12Vec2(unit).scale(50);
                }
                self.position += self.step;
            }
            21..=23 => {
                if age == 21 {
                    self.step = (self.contact - self.position) / 3;
                }
                self.position += self.step;
            }
            114..=121 => {
                if age == 114 {
                    self.step = (self.home - self.position) / 8;
                }
                self.position += self.step;
            }
            122 => self.position = self.home,
            _ => {
                if let Some(index) = CONTACT_AGES.iter().position(|start| *start == age) {
                    if let Some((contact, yaw)) = contact(context, index + 1, false) {
                        self.position = contact;
                        self.yaw = yaw;
                    }
                }
            }
        }
        let pose = (self.position, self.yaw);
        if self.shown.as_ref() == Some(&pose) || age >= RETURN_AGE {
            return None;
        }
        self.shown = Some(pose);
        let offset = self.position - self.home;
        // Native (x, z) offsets convert to Bevy (x, -z) at the battle scale; the
        // height keeps the birth placement's.
        let local = world(IVec3::new(offset.x, 0, offset.y));
        // Native yaw y is the Bevy rotation Ry(-y).
        let facing = Quat::from_rotation_y(-Angle(self.yaw).radians());
        Some(EffectOperation::StageActors(StageRecipe {
            selection: StageSelection::Source,
            coincident: StageCoincident::Exclude,
            follow: StageFollow::Off,
            anchor: EffectAnchor::frame(HOME_FRAME, local),
            origin: StageOrigin::Anchor,
            rotation: Quat::IDENTITY,
            hinge: StageHinge {
                facing: StageFacing::Fixed(facing),
                ..StageHinge::DEFAULT
            },
            phases: Cow::Owned(vec![StagePhase {
                ticks: (RETURN_AGE - age) as u16,
                ..StagePhase::HOLD
            }]),
        }))
    }
}

impl EffectBehavior for EarthRave {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            let mut effect = context.branch(None, 0);
            // The untextured overlay draws the raw red byte without doubling.
            effect.start(EffectOperation::Mesh(MeshRecipe {
                mesh: MeshAssetId(OVERLAY),
                motion: Some(MeshMotion::Screen(ScreenOrigin::CENTER)),
                animation: MeshAnimation::Samples(
                    (0..RETURN_AGE)
                        .map(|age| MeshSample {
                            display_mix: Vec4::new(color::flat(overlay(age) as i32), 0.0, 0.0, 1.0),
                            ..MeshSample::IDENTITY
                        })
                        .collect(),
                ),
                ..MeshRecipe::DEFAULT
            }))?;
            effect.start(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(HOME_FRAME),
                origin: EffectAnchor::source(PointSelection::Placement),
                axes: Vec3::ONE,
                heading: FrameHeading::Direction(Vec3::Z),
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }))?;
        }
        if let Some(track) = self.walk.advance(context, age) {
            context.branch(None, 0).start(track)?;
        }
        // Magma born on the previous frame draws from this frame on.
        for (strike, particle) in self.magma.drain(..) {
            context.branch(Some(strike), 0).start(particle)?;
        }
        for (_, sound) in SOUNDS.iter().filter(|(cue, _)| *cue == age) {
            context
                .branch(None, 0)
                .start(EffectOperation::sound(SoundRecipe::at(
                    *sound,
                    EffectAnchor::source(PointSelection::Attachment(0)),
                )))?;
        }
        if GROUND_FLASHES.contains(&age) {
            context.branch(None, 0).start(EffectOperation::ActorVisual(
                ActorVisual::GroundFlash(StageSelection::Source),
            ))?;
        }
        let strikes = context.recipients.min(STRIKE_AGES.len());
        for strike in 0..strikes {
            let start = STRIKE_AGES[strike];
            if age == start {
                context
                    .branch(Some(strike), 0)
                    .start(EffectOperation::RevealRecipient)?;
                // A negative displayed word (no amount) skips the shake like the
                // rest of the strike after its magma.
                let shown = context
                    .outcomes
                    .get(strike)
                    .is_some_and(|outcome| outcome.amount.is_some());
                if strike >= 3 && shown {
                    context
                        .branch(Some(strike), 0)
                        .start(EffectOperation::Camera(CameraRecipe::lift(
                            // The scene moves by native Y `+140` on the first and
                            // third frames, so the camera moves the other way:
                            // native camera Y `-140` is Bevy Y `+140 * 0.01 = 1.4`.
                            [1.4, 0.0, 1.4],
                            CameraLift::View,
                        )))?;
                }
            }
            if (start..start + 2).contains(&age) {
                self.strike(context, strike, age)?;
            }
        }
        let (due, waiting): (Vec<_>, Vec<_>) = self
            .pending
            .drain(..)
            .partition(|(start, _, _)| *start == age);
        self.pending = waiting;
        for (_, strike, recipe) in due {
            context
                .branch(Some(strike), 0)
                .start(EffectOperation::Mesh(recipe))?;
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
