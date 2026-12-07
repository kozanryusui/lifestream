//! Defines Stardust Ray's screen stars, falling stars, comet, ground rings and hits.
//!
//! [`StardustRay`] runs an invocation-wide timeline around the invocation
//! position, the center of the targets. Each result occurrence gets a hit burst
//! at its recipient when it reveals.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound `0x128` and darkens the arena to black. |
//! | 8 | Shows 24 `STER1` stars at random screen positions for 66 frames. |
//! | 31 | Plays sound `0x265`. |
//! | 31..=55 | Births falling `SNOW`, `HOSI` and `HOSI1` stars on each frame. |
//! | 41, 43, ..., 59 | Starts an expanding `WA` ground ring. |
//! | 54 | Starts the `KOU1` comet across the screen for 21 frames. |
//! | 40 + 4n | Reveals occurrence `n < 10` and births its `JO_C04` hit burst. |
//! | 87 | Ends the effect after the last falling star. |
//!
//! # Falling stars
//!
//! Stars start about `4320` native units above the target center, `80..=259`
//! units out at a random angle. They fly outward at `50..=139` and down at
//! `200..=329` native units per frame; their downward speed shrinks by a
//! deceleration that grows every frame ([`fall_path`]). Each birth frame `a`
//! adds `max(8 - a / 2, 4)` `SNOW` stars and `max(6 - a / 2, 3)` each of `HOSI`
//! and `HOSI1` stars ([`stars`]). Stars show for up to 32 frames or until they
//! fall below the ground, `scale >> 3` native units toward the camera. `SNOW`
//! stars also draw three to seven one-pixel line rays; see [`snow`]. `SNOW` and
//! `HOSI1` brightness falls by raw `4` per frame from `128`; `HOSI` holds `128`
//! for fifteen frames, then falls by `8` per frame, and turns at `150..=369`
//! native angle units per frame.
//!
//! # Ground rings and comet
//!
//! A ring starts on the ground up to `2304` native units from the target center
//! on each axis. Its Q12 scale grows from zero by
//! `((0x800..=0x11ff) * 0x1174 >> 12) / 6` per frame for thirteen frames and
//! mixes toward black by `(age - 4) * 0x200` from age 4. The comet is a
//! camera-local mesh at native view `(170, -80, 512)`, rolled by `-1234` angle
//! units at Q12 scale `655`, and projects through the battle camera. It moves
//! along the rolled native `-Y` axis. Its speed starts at `16` native units per
//! frame and grows by `speed >> 4` per frame. At the default focal length `0x200`
//! a view unit at depth `512` is one logical pixel, so the comet starts just right
//! of the viewport and crosses it.
//!
//! # Arena
//!
//! The stage fade toward black rises by `0x200` per frame to `0x1000`, holds
//! from age 8 and falls by `0x200` per frame from age 72. The stage meshes stay
//! hidden from age 8 to 71.
//!
//! Native `(x, y, z)` converts to Bevy `(x, -y, -z) * 0.01`; native units per
//! battle frame convert to particle velocity by `0.01 * 30`. Screen positions
//! use the native `640 x 480` pixel space and convert to logical viewport
//! pixels by `1 / 2`.
//!
//! # Differences from the original
//!
//! - The original `SNOW` ray offsets and `HOSI` start rolls come from a byte
//!   cursor over a fixed 256-entry table that a random value seeds and every
//!   star shares. Lifestream draws them from the visual random stream with the
//!   same value ranges (randomness details).

use crate::native::world_vec;
use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::color;
use lifestream_battle::authoring::rotation::angular_rate;
use lifestream_battle::authoring::{
    asset::{
        EffectAsset, MeshSource, QuadSource, SpriteFrames, SpriteSource, SpriteTextures,
        TextureSource,
    },
    behavior::{births, EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorRadial, ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation, LinePath,
        LineRecipe, LineSegment, LineVertex, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe,
        MeshSample, MeshTexture, ParticleDistribution, ParticleIntegrator, ParticleRecipe,
        PointSelection, ScreenOrigin, SoundRecipe, SoundVoice, SpriteAngle, SpriteAssetId,
        SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe, SpriteRotation, SpriteScale,
        TextureAssetId, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_fixed::{Angle, Q12Vec2, Q12};
use lifestream_render::model::ModelDepth;

use anyhow::Result;
use bevy::prelude::*;
use lifestream_types::SoundChannel;
use rand::{rngs::SmallRng, RngExt};
use std::{borrow::Cow, sync::Arc};

const START_SOUND: u16 = 0x128;
const FALL_SOUND: u16 = 0x265;

/// Declares the star, snow and hit banks, the comet, ring and star meshes and the dispatch entry.
pub(crate) static STARDUST_RAY: EffectScript = EffectScript {
    name: "stardust-ray",
    assets: &[
        EffectAsset::Sprite(SpriteSource::new(
            0,
            "ff7/data/battle/snow.s",
            SpriteTextures::Single("ff7/data/battle/limit3/s_d/snow.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            1,
            "ff7/data/battle/limit3/s_d/hosi.s",
            SpriteTextures::Single("ff7/data/battle/hosi.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            2,
            "ff7/data/battle/limit3/s_d/hosi1.s",
            SpriteTextures::Single("ff7/data/battle/hosi1.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )),
        // The hit table has no texture of its own and draws from the hitmark page.
        EffectAsset::Sprite(SpriteSource::new(
            3,
            "ff7/data/battle/limit3/s_d/jo_c04.s",
            SpriteTextures::Single("ff7/data/battle/seffect3.tex"),
            SpriteFrames::Range { start: 0, end: 4 },
            EffectBlend::Additive,
        )),
        // The native descriptor multipliers 25 and 50 precede world-unit conversion.
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            ..MeshSource::new(
                0,
                "ff7/data/battle/limit3/s_d/kou1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 50.0,
            ..MeshSource::new(
                1,
                "ff7/data/battle/limit3/s_d/wa.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        // Native 32 x 32 pixel quads convert to 16 x 16 logical pixels.
        EffectAsset::Quad(QuadSource {
            asset: MeshAssetId(2),
            size: Vec2::splat(16.0),
            uv: Rect {
                min: Vec2::ZERO,
                max: Vec2::ONE,
            },
            cells: UVec2::ONE,
            wave: None,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Overlay,
        }),
        EffectAsset::Texture(TextureSource {
            asset: TextureAssetId(0),
            texture: "ff7/data/battle/ster1.tex",
            palette: 0,
        }),
    ],
    entries: &EffectScriptEntry::start(&StardustRay),
};

/// Shows the stars, comet and rings and reveals each occurrence with a hit burst.
#[derive(Clone, Copy)]
struct StardustRay;

/// Defines the age that shows the screen stars.
const SCREEN_AGE: u32 = 8;

/// Defines the screen star count.
const SCREEN_STARS: usize = 24;

/// Defines the screen star lifetime in battle frames.
const SCREEN_TICKS: u32 = 66;

/// Defines the age of the first falling star births.
const FALL_AGE: u32 = 31;

/// Defines the number of falling star birth frames.
const FALL_TICKS: u32 = 25;

/// Defines the `HOSI` and `HOSI1` lifetime in battle frames: they draw on ages 0 through 31.
const FALL_LIFE: u16 = 32;

/// Defines the age of the first ground ring.
const RING_AGE: u32 = 41;

/// Defines the ground ring count, two frames apart.
const RINGS: u32 = 10;

/// Defines the ground ring lifetime in battle frames.
const RING_TICKS: u32 = 13;

/// Defines the age that starts the comet.
const COMET_AGE: u32 = 54;

/// Defines the comet lifetime in battle frames.
const COMET_TICKS: u32 = 21;

/// Defines the comet's native view depth.
const COMET_DEPTH: f32 = 512.0;

/// Defines the age of the first occurrence reveal.
const HIT_AGE: u32 = 40;

/// Defines the maximum number of revealed occurrences.
const HITS: usize = 10;

/// Defines the number of hit burst birth frames.
const HIT_TICKS: u32 = 5;

/// Defines the age that clears the arena fade.
const CLEAR_AGE: u32 = 80;

/// Defines the age that ends the effect: the last falling stars draw through age 86.
const RETURN_AGE: u32 = 87;

/// Returns a black mix sample for raw gray brightness with an optional transform.
fn dim(brightness: i32, transform: Transform) -> MeshSample {
    MeshSample {
        transform,
        display_mix: color::keep(color::modulation(brightness)),
        ..MeshSample::IDENTITY
    }
}

/// Defines the age that hides the stage.
const HIDE_AGE: u32 = 8;

/// Defines the age that shows the stage again.
const UNHIDE_AGE: u32 = 72;

impl EffectBehavior for StardustRay {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            let mut effect = context.branch(None, 0);
            effect.start(EffectOperation::sound(SoundRecipe::center(START_SOUND)))?;
            effect.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(
                        (0..=CLEAR_AGE)
                            .map(|age| {
                                let fade = match age as i32 {
                                    age @ 0..8 => age * 0x200,
                                    8..72 => 0x1000,
                                    age => (0x1000 - (age - 72) * 0x200).max(0),
                                };
                                color::stage_weight(fade)
                            })
                            .collect(),
                    ),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Mix,
            })?;
        }
        if age == HIDE_AGE {
            // The stage passes stay off on ages 8 through 71.
            context
                .branch(None, 0)
                .start(EffectOperation::hidden_stage(
                    (UNHIDE_AGE - HIDE_AGE) as usize,
                ))?;
        }
        if age == SCREEN_AGE {
            // Gray rises by 16 per frame, holds 128 through age 56 and falls by 16 from 57.
            let samples: Arc<[MeshSample]> = (0..SCREEN_TICKS as i32)
                .map(|age| {
                    let brightness = match age {
                        0..8 => age * 16,
                        8..57 => 128,
                        _ => 128 - (age - 57) * 16,
                    };
                    dim(brightness, Transform::IDENTITY)
                })
                .collect();
            for _ in 0..SCREEN_STARS {
                // Native screen pixels (0..600, 0..300) convert to logical pixels by 1 / 2.
                let x = context.random.random_range(0..600) as f32 / 2.0;
                let y = context.random.random_range(0..300) as f32 / 2.0;
                context
                    .branch(None, 0)
                    .start(EffectOperation::Mesh(MeshRecipe {
                        mesh: MeshAssetId(2),
                        texture: MeshTexture::Image(TextureAssetId(0)),
                        motion: Some(MeshMotion::Screen(ScreenOrigin::Fixed(Vec2::new(x, y)))),
                        animation: MeshAnimation::Samples(samples.clone()),
                        ..MeshRecipe::DEFAULT
                    }))?;
            }
        }
        if age == FALL_AGE {
            context.branch(None, 0).start(EffectOperation::Sound {
                voice: SoundVoice::Channel(SoundChannel::Channel2),
                recipe: SoundRecipe::center(FALL_SOUND),
            })?;
        }
        if let Some(worker) = age
            .checked_sub(FALL_AGE)
            .filter(|worker| *worker < FALL_TICKS)
        {
            let worker = worker as i32;
            snow(context, worker)?;
            stars(context, worker)?;
        }
        for _ in births(age, RING_AGE, RINGS, 2) {
            let offset = Vec3::new(
                context.random.random_range(-2304..2304) as f32,
                0.0,
                context.random.random_range(-2304..2304) as f32,
            ) * BATTLE_SCALE;
            let step = Q12(0x1174).mul(context.random.random_range(0x800..0x1200)) / 6;
            let samples: Arc<[MeshSample]> = (0..RING_TICKS as i32)
                .map(|age| MeshSample {
                    transform: Transform {
                        translation: offset,
                        scale: Vec3::splat(Q12(age * step).to_f32()),
                        ..Transform::IDENTITY
                    },
                    display_mix: Vec4::new(0.0, 0.0, 0.0, Q12((age - 4).max(0) * 0x200).to_f32()),
                    ..MeshSample::IDENTITY
                })
                .collect();
            context
                .branch(None, 0)
                .start(EffectOperation::Mesh(MeshRecipe {
                    mesh: MeshAssetId(1),
                    anchor: EffectAnchor::INVOCATION.ground(),
                    animation: MeshAnimation::Samples(samples),
                    ..MeshRecipe::DEFAULT
                }))?;
        }
        if age == COMET_AGE {
            // The compiled direction (0, -0x1000, 0) turned by roll -1234 gives the
            // Q12 view step (sin(roll), -cos(roll)) * 0x1000, native Y down.
            let roll = -1234.0 * Angle::RADIANS_PER_UNIT;
            let step = IVec2::new(
                Q12::from_f32_trunc(roll.sin()).0,
                Q12::from_f32_trunc(-roll.cos()).0,
            );
            let mut position = IVec2::new(170, -80);
            let mut speed = 16;
            let samples: Arc<[MeshSample]> = (0..COMET_TICKS)
                .map(|_| {
                    // Native view (x, y, 512) is camera-local Bevy (x, -y, -512) * 0.01.
                    let sample = MeshSample {
                        transform: Transform {
                            translation: Vec3::new(
                                position.x as f32,
                                -position.y as f32,
                                -COMET_DEPTH,
                            ) * BATTLE_SCALE,
                            // A native roll is a Bevy roll in the opposite direction.
                            rotation: Quat::from_rotation_z(-roll),
                            // Q12 scale 655.
                            scale: Vec3::splat(Q12(655).to_f32()),
                        },
                        ..MeshSample::IDENTITY
                    };
                    // The view position moves after each draw by the Q12 step times the speed.
                    position += Q12Vec2(step).scale(speed);
                    speed += speed >> 4;
                    sample
                })
                .collect();
            context
                .branch(None, 0)
                .start(EffectOperation::Mesh(MeshRecipe {
                    mesh: MeshAssetId(0),
                    motion: Some(MeshMotion::Eye),
                    animation: MeshAnimation::Samples(samples),
                    ..MeshRecipe::DEFAULT
                }))?;
        }
        let hits = context.recipients.min(HITS);
        for hit in 0..hits {
            let start = HIT_AGE + 4 * hit as u32;
            if !(start..start + HIT_TICKS).contains(&age) {
                continue;
            }
            // Each axis offset is random % (2 * extent) - extent for the recipient's extent.
            let spread = context
                .recipient_points
                .get(hit)
                .cloned()
                .flatten()
                .map_or(0.0, |point| point.extent);
            let mut branch = context.branch(Some(hit), 0);
            if age == start {
                branch.start(EffectOperation::RevealRecipient)?;
            }
            branch.start(EffectOperation::ParticleBurst(ParticleRecipe {
                sprite: SpriteRecipe {
                    assets: SpriteChoice::Fixed(SpriteAssetId(3)),
                    anchor: EffectAnchor::recipient(PointSelection::Attachment(0)),
                    // (0x800..=0x17ff) * 0xc80 >> 12 = 0x640..=0x12bf.
                    scale: SpriteScale::UniformRange {
                        min: Q12(0x640).to_f32(),
                        max: Q12(0x12bf).to_f32(),
                    },
                    ..SpriteRecipe::DEFAULT
                },
                count: 4,
                distribution: ParticleDistribution::Independent {
                    position: VectorSpread::BoxRange {
                        min: Vec3::splat(-spread),
                        max: Vec3::splat(spread),
                    },
                    velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                },
                ..ParticleRecipe::DEFAULT
            }))?;
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}

/// Selects the target center on the ground, moved toward the camera by `scale >> 3` native units for Q12 `scale`.
fn toward_camera(scale: i32) -> EffectAnchor {
    EffectAnchor {
        radial: AnchorRadial::Fixed {
            distance: -((scale >> 3) as f32) * BATTLE_SCALE,
        },
        ..EffectAnchor::INVOCATION.ground()
    }
}

/// Returns a falling star's path in Bevy world units relative to the ground center, a point per drawn frame.
///
/// `start` is the native position and `planar` the native X/Z step per frame.
/// After each draw the star moves by its velocity, the downward speed `fall`
/// falls by the deceleration `slow` and stops at zero, and while it is
/// positive the deceleration grows by one. The star draws `life` frames at
/// most and ends when it falls below the ground.
fn fall_path(start: Vec3, planar: Vec3, mut fall: i32, mut slow: i32, life: usize) -> Vec<Vec3> {
    let mut position = start;
    let mut path = Vec::new();
    while path.len() < life && position.y <= 0.0 {
        path.push(world_vec(position));
        position += planar + Vec3::Y * fall as f32;
        fall -= slow;
        if fall < 0 {
            fall = 0;
        } else {
            slow += 1;
        }
    }
    path
}

/// Births the `HOSI` and `HOSI1` stars of birth frame `worker`.
///
/// Each star draws a native angle `0..0x1000` and a radius `80..=259`; it
/// starts that far out at native height `-4320 + radius`. Its planar speed is
/// `50..=134` (`HOSI`) or `50..=139` (`HOSI1`), its downward speed `200..=329`
/// and its deceleration `4..=7`; see [`fall_path`]. Both draw 31 frames at
/// most. `HOSI` starts at a roll of `0..=255` native angle units and turns at
/// `150..=369` units per frame, clockwise for odd start rolls. The Q12 scales
/// are `((0..0x1400) + 0x800 - worker * 4) * 0x10e0 >> 12` and
/// `((0..0x1000) + 0x800) * 0x1400 >> 12`.
fn stars(context: &mut EffectContext, worker: i32) -> Result<()> {
    let count = (6 - (worker >> 1)).max(3);
    for (bank, planar) in [(1, 85), (2, 90)] {
        for _ in 0..count {
            let random = &mut context.random;
            let angle = random.random_range(0..0x1000) as f32 * Angle::RADIANS_PER_UNIT;
            let radius = random.random_range(80..260) as f32;
            let speed = (random.random_range(0..planar) + 50) as f32;
            let fall = random.random_range(200..330);
            let slow = random.random_range(4..8);
            let (scale, rotation, color) = if bank == 1 {
                let roll = random.random_range(0..0x100);
                // 150..=369 native angle units per frame at 30 frames per second; a
                // native roll turns the opposite way in the Bevy view.
                let rate = angular_rate(random.random_range(150..370) as f32);
                let scale = Q12(random.random_range(0..0x1400) + 0x800 - worker * 4).mul(0x10e0);
                (
                    scale,
                    SpriteRotation {
                        phase: SpriteAngle::Fixed {
                            angle: -Angle(roll).radians(),
                        },
                        speed: if roll & 1 == 1 { rate } else { -rate },
                    },
                    SpriteColor::Steps(&HOSI_COLORS),
                )
            } else {
                let scale = Q12(0x1400).mul(random.random_range(0..0x1000) + 0x800);
                (
                    scale,
                    SpriteRotation::DEFAULT,
                    SpriteColor::Steps(&SNOW_COLORS),
                )
            };
            let path = fall_path(
                Vec3::new(angle.cos() * radius, -4320.0 + radius, angle.sin() * radius),
                Vec3::new(angle.cos(), 0.0, angle.sin()) * speed,
                fall,
                slow,
                usize::from(FALL_LIFE),
            );
            context
                .branch(None, 0)
                .start(EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        assets: SpriteChoice::Fixed(SpriteAssetId(bank)),
                        playback: SpritePlayback::Hold {
                            frame: SpriteChoice::Fixed(0),
                            ticks: path.len() as u16,
                        },
                        color,
                        anchor: toward_camera(scale),
                        scale: SpriteScale::uniform(Q12(scale).to_f32()),
                        rotation,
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
                }))?;
        }
    }
    Ok(())
}

/// Births the `SNOW` stars of birth frame `worker` with their line rays.
///
/// Each star draws, in this order, a native angle `0..0x1000`, a radius
/// `80..260`, a planar speed `50..130`, a downward speed `220..330`, a
/// deceleration `4..=7`, a ray count `3..=7` and a Q12 scale
/// `((0..0x1000) + 0xa00 - worker * 20) * 0xf33 >> 12`. It starts at native
/// height `-4320` and follows [`fall_path`] for 32 frames at most.
///
/// On each draw `a` a star shows its rays: additive one-pixel lines from its
/// center, raw gray `128 - 4 * a`, to black ends at `+d` and `-d` for each of
/// its ray offsets `d`. Each native offset component is `v - 170` for `v` in
/// `0..=100` and `v - 30` for `v` in `101..200`, drawn again on every frame.
fn snow(context: &mut EffectContext, worker: i32) -> Result<()> {
    let count = (8 - (worker >> 1)).max(4);
    let component = |random: &mut SmallRng| {
        let value = random.random_range(0..200);
        (if value <= 100 {
            value - 170
        } else {
            value - 30
        }) as f32
    };
    let mut rays = Vec::new();
    for _ in 0..count {
        let random = &mut context.random;
        let angle = random.random_range(0..0x1000) as f32 * Angle::RADIANS_PER_UNIT;
        let radius = random.random_range(80..260) as f32;
        let speed = random.random_range(50..130) as f32;
        let fall = random.random_range(220..330);
        let slow = random.random_range(4..8);
        let count = random.random_range(3..8);
        let scale = Q12(random.random_range(0..0x1000) + 0xa00 - worker * 20).mul(0xf33) as f32;
        // Native positions relative to the ground center; native Y points down.
        let path = fall_path(
            Vec3::new(angle.cos() * radius, -4320.0, angle.sin() * radius),
            Vec3::new(angle.cos(), 0.0, angle.sin()) * speed,
            fall,
            slow,
            SNOW_LIFE,
        );
        let offsets: Vec<Vec<Vec3>> = (0..path.len())
            .map(|_| {
                (0..count)
                    .map(|_| {
                        let x = component(random);
                        let y = component(random);
                        let z = component(random);
                        world_vec(Vec3::new(x, y, z))
                    })
                    .collect()
            })
            .collect();
        for ray in 0..count {
            for sign in [1.0, -1.0] {
                let frames: Arc<[[LineVertex; 2]]> = path
                    .iter()
                    .zip(&offsets)
                    .zip(0_u16..)
                    .map(|((center, offsets), age)| {
                        let gray = color::flat(i32::from(128 - 4 * age));
                        let offset = offsets.get(ray).cloned().unwrap_or(Vec3::ZERO);
                        [
                            LineVertex {
                                position: *center,
                                color: Vec3::splat(gray),
                            },
                            LineVertex {
                                position: *center + offset * sign,
                                color: Vec3::ZERO,
                            },
                        ]
                    })
                    .collect();
                rays.push(LineSegment {
                    delay: 0,
                    path: LinePath::Samples(frames),
                });
            }
        }
        context
            .branch(None, 0)
            .start(EffectOperation::ParticleBurst(ParticleRecipe {
                sprite: SpriteRecipe {
                    assets: SpriteChoice::Fixed(SpriteAssetId(0)),
                    playback: SpritePlayback::Hold {
                        frame: SpriteChoice::Fixed(0),
                        ticks: path.len() as u16,
                    },
                    color: SpriteColor::Steps(&SNOW_COLORS),
                    anchor: toward_camera(scale as i32),
                    scale: SpriteScale::uniform(scale / 4096.0),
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
            }))?;
    }
    context
        .branch(None, 0)
        .start(EffectOperation::Lines(LineRecipe::new(
            EffectAnchor::INVOCATION.ground(),
            rays.into(),
        )))
}

/// Defines the `SNOW` star lifetime in battle frames: it draws on ages 0 through 31.
const SNOW_LIFE: usize = 32;

/// Lists `SNOW` and `HOSI1` colors for each age: raw gray `128 - age * 4`.
static SNOW_COLORS: [Vec4; SNOW_LIFE] = {
    let mut colors = [Vec4::ONE; SNOW_LIFE];
    let mut age = 0;
    while age < SNOW_LIFE {
        let value = color::modulation(128 - 4 * age as i32);
        colors[age] = Vec4::new(value, value, value, 1.0);
        age += 1;
    }
    colors
};

/// Lists `HOSI` colors for each age: raw gray `128` through age 15, then `256 - age * 8`.
static HOSI_COLORS: [Vec4; FALL_LIFE as usize] = {
    let mut colors = [Vec4::ONE; FALL_LIFE as usize];
    let mut age = 16;
    while age < FALL_LIFE as usize {
        let value = color::modulation(256 - 8 * age as i32);
        colors[age] = Vec4::new(value, value, value, 1.0);
        age += 1;
    }
    colors
};
