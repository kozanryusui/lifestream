//! Defines `GRAV5`, the Demi3 tree that grouped casts play at the recipients' center.
//!
//! A Demi3 cast that binds more than one result row ([`EffectContext::recipients`] above one) plays
//! [`GRAV5`](crate::magic::grav5::GRAV5) instead of the per-recipient [`super::DEMI3`] branches.
//! The tree runs on the invocation branch. All parts sit at the center: the midpoint of the
//! recipients' horizontal placement bounds at native height `-1000`, which is 10 Bevy units above
//! the ground.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Saves the center; plays sound `0x93` there; modulates the arena by stage color `0x80` to stage fade `0x800` over four frames. |
//! | 4..=18 | Starts two incoming `TAMA_1` quads per age; starts the central electricity and disc for 65 frames on age 4. |
//! | 10 | Starts the `GRAV_2` mesh for 55 frames. |
//! | 29 | Starts three rings of twelve `TAMA_1` quads for 25 frames. |
//! | 54 | Starts twelve outgoing quads from each ring; starts expanding waves on ages 54, 58, 62 and 66 for 16 frames each. |
//! | 69 | Reveals every result. |
//! | 83 | Returns the stage fade to zero over four frames and ends the root flow after the last wave retires on age 82. |
//!
//! # Parts
//!
//! - Incoming quads start at random native radius `3000..=5999` around the
//!   center, rotated by native Euler `(0, rand & 0xfff, rand % 0xa00 - 0x100)`,
//!   and move a tenth of that displacement toward the center per frame for ten
//!   frames. Their raw gray rises `age * 128 / 5` to `0x80`.
//! - Ring `i` starts at native Euler `(i * 0x200 / 3, 0, i * 0x800 / 3)` and turns
//!   by `(8, 0x80, 0x20)` per frame. Its radius grows `age * 1000 / 5` to native
//!   1000. The quads sit native 1514 units toward the camera: the central offset
//!   `0x3000 * -500 >> 12 = -1500` plus `-14`.
//! - Outgoing quads start on each ring at radius 1000 and move by that
//!   displacement times `(rand % 0x700 + 0x500) / 0x1000` per frame for 15
//!   frames. Their raw gray holds `0x80` and falls over the last five frames.
//! - The central electricity draws `ELEC_4` group `age % 12` and, turned by a
//!   half turn, group `(age + 5) % 12`, at Q12 scale `s * 0xd00 >> 12`. The
//!   compiled disc draws at Q12 scale `s` with its vertex colors. Both face the
//!   camera at view offset `s * -500 >> 12`. `s` rises to `0x3000` over 15
//!   frames, holds through age 49 and falls over the last 15 frames.
//! - The `GRAV_2` mesh follows the camera ray through the center. Its local
//!   pose is native Euler `(0x400, age * 24, 0)` (`Rx * Ry * Rz`) beneath the ray
//!   basis scaled by `(2500, 2500, 0x4000) / 0x1000`; the quarter turn about X
//!   moves the long scale to local Y. It fades in from black over 15 frames,
//!   holds and fades out over the last ten frames.
//! - A wave is the compiled ring at native Euler `(rand & 0x3ff - 0x200, 0,
//!   rand & 0x3ff - 0x200)` (`Ry * Rx * Rz`) with Q12 scale `age * 0x600`. Its
//!   vertex colors fade toward black by `(age - 1) * 0x1000 / 15`.
//!
//! Every quad and mesh draws additively.
//!
//! # Packed color
//!
//! The waves set a black [packed color](crate#packed-color), so the `GRAV_2`
//! fade-in and fade-out mix toward black.
//!
//! # Differences
//!
//! - The stage fade returns when every other primary effect worker has ended,
//!   which is age 83 when this tree runs alone. Lifestream uses age 83.
//! - Children run on their birth frame, as in the isolated slot schedule.
//! - Rotated native offsets use floating-point rotation instead of Q12 matrix
//!   products; the difference is below one native unit.

mod data;

use crate::native::{turn_trunc, world_float};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12Vec3, Q12};

use lifestream_battle::authoring::asset::{palette_row, EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{euler_xyz, euler_yxz};
use lifestream_battle::authoring::{
    asset::{
        AtlasSource, AtlasVariant, EffectAsset, LmdGeometry, LmdSource, MeshSource, SpriteFrames,
        SpriteSource, SpriteTextures,
    },
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorRadial, AnchorSlot, ArenaFadeRecipe, ArenaTarget, EffectAnchor, EffectOperation,
        FrameHeading, FrameRecipe, FrameSlot, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe,
        MeshSample, ParticleDistribution, ParticleIntegrator, ParticleRecipe, RadialSample,
        SoundRecipe, SpriteAngle, SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback,
        SpriteRecipe, SpriteSample, SpriteScale, SpriteTrack, TrackPlane, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, f32::consts::PI, sync::Arc};

/// Declares the `GRAV5` electricity, quad and mesh assets.
pub(crate) static GRAV5: EffectScript = EffectScript {
    name: "grav5",
    assets: &[
        electric(ELECTRIC[0].0, &ELECTRIC_FRAMES[0]),
        electric(ELECTRIC[1].0, &ELECTRIC_FRAMES[1]),
        // Native corner (-24, -24) and extent 47 multiply by 8 * 0.01; the UV
        // span is `extent - 1`. Packed palette `0x78c8 >> 6 = 483` is the
        // texture's palette origin, so it selects row 0.
        EffectAsset::Atlas(AtlasSource {
            texture: "ff7/data/battle/magic/grav5/tama_1.tex",
            blend: EffectBlend::Half,
            depth: ModelDepth::Automatic,
            origin: Vec2::new(-1.92, 1.92),
            size: Vec2::splat(3.76),
            uv_size: Vec2::new(46.0, 46.0),
            variants: &[AtlasVariant {
                asset: TAMA,
                frames: &[[0, 0]],
            }],
            palettes: &[0],
        }),
        EffectAsset::Lmd(LmdSource {
            asset: MeshAssetId(CORE),
            mesh: LmdGeometry::Table(&data::CORE),
            uv_size: None,
            held_quads: 0,
            texture: None,
            shape: None,
            scale: 1.0,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            palette: 0,
        }),
        EffectAsset::Lmd(LmdSource {
            asset: MeshAssetId(WAVE),
            mesh: LmdGeometry::Table(&data::WAVE),
            uv_size: None,
            held_quads: 0,
            texture: None,
            shape: None,
            scale: 1.0,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            palette: 0,
        }),
        // Descriptor flags `0x40b1` draw additively, with geometry multiplier 100.
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            depth: ModelDepth::Automatic,
            cull: false,
            ..MeshSource::new(
                VORTEX,
                "ff7/data/battle/grav_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
    ],
    entries: &EffectScriptEntry::start(&Grav5),
};

/// Declares an `ELEC_4` bank that draws `frames` with the three `GRAVIG` texture pages.
const fn electric(asset: usize, frames: &'static [usize]) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette: palette_row(0x7888),
        ..SpriteSource::new(
            asset,
            "ff7/data/battle/magic/grav5/elec_4.s",
            SpriteTextures::Pages(&[
                (0x2c, "ff7/data/battle/magic/grav5/gravig00.tex"),
                (0x2d, "ff7/data/battle/magic/grav5/gravig01.tex"),
                (0x2e, "ff7/data/battle/magic/grav5/gravig02.tex"),
            ]),
            SpriteFrames::Indices(frames),
            EffectBlend::Additive,
        )
    })
}

/// Plays the grouped Demi3 visuals at the recipients' center and reveals every result at age 69.
#[derive(Clone, Copy)]
struct Grav5;

/// Lists the two electricity banks.
const ELECTRIC: [SpriteAssetId; 2] = [SpriteAssetId(0), SpriteAssetId(1)];

/// Defines the `TAMA_1` quad bank.
const TAMA: SpriteAssetId = SpriteAssetId(2);

/// Identifies the compiled disc mesh.
const CORE: usize = 0;

/// Identifies the compiled wave mesh.
const WAVE: usize = 1;

/// Identifies the `GRAV_2` mesh.
const VORTEX: usize = 2;

/// Identifies the center frame in world axes.
const FRAME: usize = 0;

/// Identifies the saved center.
const CENTER: usize = 0;

/// Defines the age that starts the incoming quads and the central electricity.
const EMITTER_AGE: u32 = 4;

/// Defines the age that starts the `GRAV_2` mesh.
const VORTEX_AGE: u32 = 10;

/// Defines the age that starts the rings, 25 frames after the emitter.
const RING_AGE: u32 = EMITTER_AGE + 25;

/// Defines the age that starts the outgoing quads and the first wave, 25 frames after the rings.
const OUTGOING_AGE: u32 = RING_AGE + RING_TICKS as u32;

/// Defines the age that reveals the results.
const REVEAL_AGE: u32 = 69;

/// Defines the age that returns the stage fade and ends the root flow.
const GUARD_AGE: u32 = 83;

/// Defines the central electricity and disc display duration in battle frames.
const CENTRAL_TICKS: usize = 65;

/// Defines the `GRAV_2` display duration in battle frames.
const VORTEX_TICKS: usize = 55;

/// Defines the incoming quad display duration in battle frames.
const INCOMING_TICKS: usize = 10;

/// Defines the ring display duration in battle frames.
const RING_TICKS: usize = 25;

/// Defines the outgoing quad display duration in battle frames.
const OUTGOING_TICKS: usize = 15;

/// Defines the wave display duration in battle frames.
const WAVE_TICKS: usize = 16;

/// Defines the Q12 scale of every `TAMA_1` quad.
const TAMA_SCALE: f32 = Q12(0x900).to_f32();

/// Returns `N` electricity groups `(age + phase) % 12`.
const fn electric_frames<const N: usize>(phase: usize) -> [usize; N] {
    let mut frames = [0; N];
    let mut age = 0;
    while age < N {
        frames[age] = (age + phase) % 12;
        age += 1;
    }
    frames
}

/// Lists the electricity groups for phases 0 and 5 in age order.
static ELECTRIC_FRAMES: [[usize; CENTRAL_TICKS]; 2] = [electric_frames(0), electric_frames(5)];

/// Returns the incoming quad colors: raw `age * 128 / 5` on ages 0..=4, then `0x80`.
const fn incoming_colors() -> [Vec4; INCOMING_TICKS] {
    let mut colors = [Vec4::ONE; INCOMING_TICKS];
    let mut age = 0;
    while age < INCOMING_TICKS {
        let gray = color::modulation(if age < 5 { (age as i32) * 128 / 5 } else { 128 });
        colors[age] = Vec4::new(gray, gray, gray, 1.0);
        age += 1;
    }
    colors
}

/// Returns the outgoing quad colors: raw `0x80` on ages 0..=9, then `128 - (age - 10) * 128 / 5`.
const fn outgoing_colors() -> [Vec4; OUTGOING_TICKS] {
    let mut colors = [Vec4::ONE; OUTGOING_TICKS];
    let mut age = 0;
    while age < OUTGOING_TICKS {
        let raw = if age < 10 {
            128
        } else {
            128 + (age as i32 - 10) * -128 / 5
        };
        let gray = color::modulation(raw);
        colors[age] = Vec4::new(gray, gray, gray, 1.0);
        age += 1;
    }
    colors
}

/// Lists the incoming quad colors in age order.
static INCOMING_COLORS: [Vec4; INCOMING_TICKS] = incoming_colors();

/// Lists the outgoing quad colors in age order.
static OUTGOING_COLORS: [Vec4; OUTGOING_TICKS] = outgoing_colors();

/// Returns the native ring offset of quad `index` of twelve at radius `radius`.
fn ring_point(index: i32, radius: i32) -> IVec3 {
    let angle = Angle(Q12::ratio(index, 12).0).radians();
    IVec3::new(
        (radius as f32 * angle.sin()) as i32,
        0,
        (radius as f32 * angle.cos()) as i32,
    )
}

/// Returns the central Q12 scale on `age`.
fn central_scale(age: i32) -> i32 {
    match age {
        0..15 => age * 0x3000 / 15,
        15..50 => 0x3000,
        _ => (age - 50) * -0x3000 / 15 + 0x3000,
    }
}

/// Builds a `TAMA_1` quad that follows native `path` offsets from the center.
///
/// `radial` is the native view offset; negative values move toward the camera.
fn tama(colors: &'static [Vec4], radial: i32, path: Vec<IVec3>) -> EffectOperation {
    let path: Vec<Vec3> = path.into_iter().map(world_float).collect();
    let origin = path.first().cloned().unwrap_or(Vec3::ZERO);
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(TAMA),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(0),
                ticks: path.len() as u16,
            },
            color: SpriteColor::Steps(colors),
            anchor: EffectAnchor {
                radial: AnchorRadial::Fixed {
                    distance: radial as f32 * BATTLE_SCALE,
                },
                ..EffectAnchor::saved(CENTER)
            },
            scale: SpriteScale::uniform(TAMA_SCALE),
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

/// Builds a quad that starts at native `start` and moves by `velocity` before each draw.
fn mover(colors: &'static [Vec4], start: IVec3, velocity: IVec3) -> EffectOperation {
    let path = (1..=colors.len() as i32)
        .map(|step| start + velocity * step)
        .collect();
    tama(colors, -14, path)
}

/// Builds an electricity copy over the central scale, turned by `roll` radians.
fn electric_sprite(asset: SpriteAssetId, roll: f32) -> EffectOperation {
    let samples = (0..CENTRAL_TICKS as i32)
        .map(|age| {
            let scale = central_scale(age);
            SpriteSample {
                offset: Vec2::ZERO,
                // The Q12 copy scale 0xd00 multiplies the central scale.
                scale: Vec2::splat(Q12(Q12(scale).mul(0xd00)).to_f32()),
                roll,
                radial: RadialSample::Offset {
                    distance: Q12(scale).mul(-500) as f32 * BATTLE_SCALE,
                },
            }
        })
        .collect::<Vec<_>>();
    EffectOperation::Sprite(SpriteRecipe {
        assets: SpriteChoice::Fixed(asset),
        palettes: SpriteChoice::Fixed(2),
        anchor: EffectAnchor::saved(CENTER).unshifted(),
        track: Some(Arc::new(SpriteTrack {
            plane: TrackPlane::Camera,
            samples: samples.into(),
            orientation: SpriteAngle::Fixed { angle: 0.0 },
        })),
        ..SpriteRecipe::DEFAULT
    })
}

/// Builds the camera-facing compiled disc over the central scale.
fn core() -> EffectOperation {
    let samples = (0..CENTRAL_TICKS as i32)
        .map(|age| {
            let scale = central_scale(age);
            MeshSample {
                radial: Q12(scale).mul(-500) as f32 * BATTLE_SCALE,
                ..MeshSample::scaled(Q12(scale).to_f32())
            }
        })
        .collect::<Vec<_>>();
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(CORE),
        anchor: EffectAnchor::saved(CENTER),
        animation: MeshAnimation::Samples(samples.into()),
        motion: Some(MeshMotion::Camera),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds the `GRAV_2` mesh in the camera-ray basis at the center.
fn vortex() -> EffectOperation {
    // Q12 axes 2500 and 0x4000 scale the ray basis after the Euler turn. The
    // quarter turn about native X maps the basis Z scale onto local Y, so the
    // product equals the turn followed by local scale (2500, 0x4000, 2500).
    let scale = Vec3::new(Q12(2500).to_f32(), 4.0, Q12(2500).to_f32());
    let samples = (0..VORTEX_TICKS as i32)
        .map(|age| {
            let control = match age {
                0..15 => 0x1000 - Q12::ratio(age, 15).0,
                15..45 => 0,
                _ => Q12::ratio(age - 45, 10).0,
            };
            // Q12 control c gives byte 255 - (c >> 4), or zero from c = 0x1000; the
            // vertex color keeps that byte / 255 and takes the rest from black.
            MeshSample {
                transform: Transform {
                    translation: Vec3::ZERO,
                    rotation: euler_xyz(IVec3::new(0x400, age * 24, 0)),
                    scale,
                },
                display_mix: color::keep(color::inverse_level(control)),
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(VORTEX),
        anchor: EffectAnchor::saved(CENTER),
        animation: MeshAnimation::Samples(samples.into()),
        motion: Some(MeshMotion::Ray),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds an expanding wave at native Euler `angles`.
fn wave(angles: IVec3) -> EffectOperation {
    let rotation = euler_yxz(angles);
    let samples = (0..WAVE_TICKS as i32)
        .map(|age| {
            let control = if age < 1 {
                0
            } else {
                Q12::ratio(age - 1, 15).0
            };
            MeshSample {
                // Q12 scale age * 0x6000 / 16 = age * 0x600.
                transform: Transform {
                    translation: Vec3::ZERO,
                    rotation,
                    scale: Vec3::splat(Q12(age * 0x600).to_f32()),
                },
                display_mix: Vec4::new(0.0, 0.0, 0.0, Q12(control).to_f32()),
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(WAVE),
        anchor: EffectAnchor::saved(CENTER).unshifted(),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Returns ring `index`'s native Euler on ring age `age`.
fn ring_angles(index: i32, age: i32) -> IVec3 {
    IVec3::new(index * 0x200 / 3, 0, index * 0x800 / 3) + IVec3::new(8, 0x80, 0x20) * age
}

impl EffectBehavior for Grav5 {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            // The center is the midpoint of the horizontal placement bounds at
            // native Y -1000, which is Bevy Y 10.
            let mut bounds: Option<(Vec2, Vec2)> = None;
            for point in context.recipient_points.iter().flatten() {
                let horizontal = point.placement.xz();
                bounds = Some(match bounds {
                    Some((low, high)) => (low.min(horizontal), high.max(horizontal)),
                    None => (horizontal, horizontal),
                });
            }
            let (low, high) = bounds.unwrap_or((context.origin.xz(), context.origin.xz()));
            let middle = (low + high) / 2.0;
            let center = Vec3::new(middle.x, 1000.0 * BATTLE_SCALE, middle.y);
            // Stage fade 0x800 rises by 0x200 per frame; the guard returns it by
            // 0x200 per frame from age 83.
            let samples = (0..GUARD_AGE + 4)
                .map(|age| {
                    let fade = if age < GUARD_AGE {
                        (age + 1).min(4) * 0x200
                    } else {
                        0x800 - (age - GUARD_AGE + 1) * 0x200
                    };
                    color::stage_weight(fade as i32)
                })
                .collect();
            let mut branch = context.branch(None, 0);
            branch.start(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(FRAME),
                origin: EffectAnchor::INVOCATION,
                axes: Vec3::ZERO,
                heading: FrameHeading::Direction(Vec3::Z),
                offset: center,
                reach: None,
                floor: false,
            }))?;
            branch.start(EffectOperation::CaptureAnchor {
                slot: AnchorSlot(CENTER),
                anchor: EffectAnchor::frame(FRAME, Vec3::ZERO).unshifted(),
            })?;
            branch.start(EffectOperation::sound(SoundRecipe::at(
                0x93,
                EffectAnchor::saved(CENTER),
            )))?;
            branch.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(samples),
                    color: Vec3::splat(color::flat(0x80)),
                },
                target: ArenaTarget::Modulate,
            })?;
        }
        if (EMITTER_AGE..EMITTER_AGE + 15).contains(&age) {
            for _ in 0..2 {
                let radius = context.random.random_range(0..3000) + 3000;
                let yaw = context.random.random_range(0..0x1000);
                let roll = context.random.random_range(0..0xa00) - 0x100;
                let offset = turn_trunc(
                    euler_yxz(IVec3::new(0, yaw, roll)),
                    IVec3::new(radius, 0, 0),
                );
                context
                    .branch(None, 0)
                    .start(mover(&INCOMING_COLORS, offset, -offset / 10))?;
            }
        }
        if age == EMITTER_AGE {
            let mut branch = context.branch(None, 0);
            branch.start(electric_sprite(ELECTRIC[0], 0.0))?;
            branch.start(electric_sprite(ELECTRIC[1], PI))?;
            branch.start(core())?;
        }
        if age == VORTEX_AGE {
            context.branch(None, 0).start(vortex())?;
        }
        if age == RING_AGE {
            for ring in 0..3 {
                for index in 0..12 {
                    // The ring offset reads the central view offset of age 25..=49, -1500, and adds -14.
                    let path = (0..RING_TICKS as i32)
                        .map(|age| {
                            let radius = if age < 5 { age * 1000 / 5 } else { 1000 };
                            turn_trunc(euler_yxz(ring_angles(ring, age)), ring_point(index, radius))
                        })
                        .collect();
                    context
                        .branch(None, 0)
                        .start(tama(&[Vec4::ONE], -1514, path))?;
                }
            }
        }
        if age == OUTGOING_AGE {
            for ring in 0..3 {
                for index in 0..12 {
                    let offset = turn_trunc(
                        euler_yxz(ring_angles(ring, RING_TICKS as i32)),
                        ring_point(index, 1000),
                    );
                    let speed = context.random.random_range(0..0x700) + 0x500;
                    context.branch(None, 0).start(mover(
                        &OUTGOING_COLORS,
                        offset,
                        Q12Vec3(offset).scale(speed),
                    ))?;
                }
            }
        }
        if (OUTGOING_AGE..OUTGOING_AGE + 16).contains(&age)
            && (age - OUTGOING_AGE).is_multiple_of(4)
        {
            let pitch = context.random.random_range(0..0x400) - 0x200;
            let roll = context.random.random_range(0..0x400) - 0x200;
            context
                .branch(None, 0)
                .start(wave(IVec3::new(pitch, 0, roll)))?;
        }
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= GUARD_AGE))
    }
}
