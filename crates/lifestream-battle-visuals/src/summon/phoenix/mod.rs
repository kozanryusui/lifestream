//! Defines Phoenix's rising lights, fire wings, flame stream and rebirth burst.
//!
//! [`Phoenix`] drops a glowing orb with sparkles onto frame 0, raises the
//! summon model through counter-rotating fire and light columns, bursts a ring
//! of orbs and a rainbow, then sends a stream of flames and orbs across the
//! arena. Runtime controllers own the model, meshes and sprites.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Captures frame 0 and the arena seen from above; picks a camera variant. |
//! | 10 | Drops the orb for 20 ticks while it sheds 15 sparkles; lays the captured arena on a radial receiver through 53. |
//! | 30..=53 | Ripples rise and fall on every eighth receiver ring behind a leading ring that moves out two rings per tick. |
//! | 55 | Starts the counter-rotating fire meshes through 119. |
//! | 75 | Shows Phoenix and raises it over 45 ticks; orbs rise and 20 light columns stand around it, facing the center and leaning outward in their last ten ticks; the shine lasts 60 ticks. |
//! | 95..=109 | The camera drifts up and back from its preceding eye each tick. |
//! | 120 | Bursts 100 orbs from the model's height. |
//! | 130 | Flashes the rainbow for 15 ticks. |
//! | 150 | Streams flames and orbs across the arena through 214. |
//! | 150..=203 | Starts a light ray per tick above frame 0. |
//! | 213 | Removes Phoenix's model. |
//! | 215 | Reveals result recipients and returns. |
//!
//! # Differences
//!
//! - The light ray roll accumulator starts at zero on each cast; the original
//!   keeps its value from the previous cast (shared state between casts).
//! - The camera drift at ages 95..=109 reads the model transform record that
//!   a fresh battle leaves zeroed, so the view follows the preceding eye. An
//!   earlier Odin cast in the same battle can write that record in the
//!   original and move the drift elsewhere (shared state between casts).

mod data;

use super::{
    heading,
    spike::{self, SpikeFrame},
    Summon,
};
use crate::native::velocity;
use lifestream_battle::authoring::BATTLE_RATE;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{
        EffectAsset, MeshSource, ModelSource, QuadSource, RadialRing, RadialSource, SpriteFrames,
        SpriteSource, SpriteTextures,
    },
    behavior::{births, EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorSlot, AnchorSource, CameraCommand, CameraDrift, CameraMotion, CameraProgramSource,
        CaptureRecipe, CaptureSlot, CaptureSubject, CaptureView, EffectAnchor, EffectOperation,
        FrameRecipe, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample, MeshSizing,
        MeshTexture, ModelAssetId, ModelRecipe, ModelSlot, MotionFacing, MotionPath, MotionPhase,
        ParticleDistribution, ParticleIntegrator, ParticleRecipe, PointSelection, RadialBurst,
        RadialSample, SoundRecipe, SoundVoice, SpriteAngle, SpriteAssetId, SpriteChoice,
        SpriteColor, SpritePlayback, SpriteRecipe, SpriteSample, SpriteScale, SpriteTrack,
        TrackPlane, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use anyhow::Result;
use bevy::prelude::*;
use lifestream_formats::battle::CameraWordEasing;
use rand::{rngs::SmallRng, RngExt};
use std::{borrow::Cow, f32::consts::PI, sync::Arc};

/// Declares Phoenix's action entry, framed between the invocation and the source actor.
pub(crate) static PHOENIX: EffectScript = EffectScript {
    name: "phoenix",
    assets: Phoenix::ASSETS,
    entries: &EffectScriptEntry::start(&Summon::new(Phoenix {
        wide: false,
        sparkles: 0,
        ray_roll: 0,
        heading: 1.0,
    })),
};

/// Plays Phoenix's orb, fire wings, light columns and flame stream.
///
/// Frame 0 projects the invocation onto the world Z axis, faces along the signed
/// world Z direction toward source actor 0 and moves 50 world units along that
/// heading. Every placement uses that frame.
#[derive(Clone, Copy)]
pub(crate) struct Phoenix {
    /// Invocation-owned camera variant drawn at age 0; set selects the second program.
    pub wide: bool,
    /// Invocation-owned Q8 sparkle accumulator: 192 per tick, a sparkle per carried 256.
    pub sparkles: u32,
    /// Invocation-owned native roll of the latest light ray, in `0x1000` units per turn.
    pub ray_roll: i32,
    /// Invocation-owned sign of frame 0's world Z heading, sampled at age 0; 1 keeps the world axes.
    pub heading: f32,
}

/// Defines the first age of the light rays.
const RAY_AGE: u32 = 150;

/// Defines the number of light rays, one per tick.
const RAYS: u32 = 54;

/// Defines the view distance of the light rays: eight times the projection distance `0x200`.
const RAY_DISTANCE: f32 = 8.0 * 512.0 * BATTLE_SCALE;

/// Builds a light ray above frame 0 with the next roll after `roll`.
///
/// The original projects native `(0, -3000, -1000)`, scales the screen
/// displacement and the depth by eight and draws the template corners
/// `(-w, -3000)`, `(w, -3000)` and `(0, 0)` with the roll; on screen the base
/// lies 375 pixels from the apex with half width `w / 8`. The roll turns by
/// `0x400 + (rand & 0x7ff)` per birth and by a speed of `16..=63`, with a
/// random sign, per tick. `w` grows by fifths of `100..=299` over ages
/// 0..=4, holds on 5 and 6 and shrinks over 7..=10. The base is raw
/// `(16, 16, 0)` and the apex white.
fn light_ray(random: &mut SmallRng, roll: &mut i32) -> EffectOperation {
    *roll = (*roll + 0x400 + random.random_range(0..0x800)) & 0xfff;
    let width = random.random_range(0..200) + 100;
    let mut speed = random.random_range(0..48) + 16;
    if random.random_bool(0.5) {
        speed = -speed;
    }
    let frames = (0..11)
        .map(|age: i32| {
            // Divisions truncate toward zero.
            let width = match age {
                0..5 => width * age / 5,
                5..7 => width,
                _ => width + (-width * (age - 6)) / 5,
            };
            SpikeFrame {
                roll: *roll + age * speed,
                half_width: width as f32 / 8.0,
                length: -375.0,
            }
        })
        .collect::<Vec<_>>();
    spike::pool(
        // Native (0, -3000, -1000) converts to Bevy (0, 30, 10) in frame 0.
        EffectAnchor::frame(0, Vec3::new(0.0, 30.0, 10.0)),
        false,
        RAY_DISTANCE,
        vec![spike::spike(&frames, [255, 255, 255], [16, 16, 0])],
    )
}

/// Defines the number of orbs in the burst at age 120.
const BURST_ORBS: usize = 100;

/// Defines the drawn ages of a burst orb.
const BURST_TICKS: usize = 30;

/// Defines the first path slot of the burst orbs; orb `n` uses slot `BURST_PATHS + n`.
const BURST_PATHS: usize = 0;

/// Returns a burst orb's world offsets from its birth point for its 30 drawn ages.
///
/// The native velocity is `(0, -speed, 0)` turned by the `Ry * Rx * Rz`
/// builder with pitch `pitch`, yaw zero and roll `roll`, truncated to whole
/// units. After each drawing the orb moves by the velocity, and every velocity
/// component becomes `(v * 0xf00) >> 12`. Native frame-local `(x, y, z)`
/// converts to Bevy `(x, -y, -z) * 0.01`; frame yaw zero or `0x800` turns it
/// into world `(h x, y, h z)` for heading sign `h`.
fn burst_path(pitch: i32, roll: i32, speed: i32, heading: f32) -> Vec<Vec3> {
    // Bevy (0, speed, 0) is native (0, -speed, 0).
    let turned = euler_yxz(IVec3::new(pitch, 0, roll)) * Vec3::new(0.0, speed as f32, 0.0);
    // Native velocity in whole units: Bevy (x, y, z) is native (x, -y, -z).
    let mut velocity = Vec3::new(turned.x, -turned.y, -turned.z).floor().as_ivec3();
    let mut position = IVec3::ZERO;
    let mut offsets = Vec::with_capacity(BURST_TICKS);
    for _ in 0..BURST_TICKS {
        let native = position.as_vec3();
        offsets.push(Vec3::new(heading * native.x, -native.y, -heading * native.z) * BATTLE_SCALE);
        position += velocity;
        // Arithmetic shifts round toward negative infinity.
        velocity = Q12(0xf00).mul_ivec3(velocity);
    }
    offsets
}

/// Identifies the `FIRE_1` wing mesh.
const FIRE_1: usize = 0;
/// Identifies the `FIRE_2` wing mesh.
const FIRE_2: usize = 1;
/// Identifies the `SHINE_1` mesh.
const SHINE: usize = 2;
/// Identifies the `RAINBOW` mesh.
const RAINBOW: usize = 3;
/// Identifies the `FLAME1` mesh.
const FLAME_1: usize = 4;
/// Identifies the `FLAME2` mesh.
const FLAME_2: usize = 5;
/// Identifies the light column quad.
const COLUMN: usize = 6;
/// Identifies the radial receiver that carries the captured arena.
const RIPPLE: usize = 7;

/// Defines the receiver's drawn ages: main ages 10..=53.
const RIPPLE_TICKS: u16 = 44;

/// Defines the side of the square arena capture in pixels.
const RIPPLE_IMAGE: u32 = 192;

/// Builds the ripple rings: rings 0..=31 lie `0x48` apart and ring 32 at
/// `0x8e8`; the image radius grows by 3 pixels per ring up to 95.
fn ripple_rings() -> Vec<RadialRing> {
    (0..=32)
        .map(|ring: i32| RadialRing {
            radius: if ring < 32 { ring * 0x48 } else { 0x8e8 },
            uv_radius: (ring * 3).min(95) as f32,
            shade: 1.0,
        })
        .collect()
}

/// Returns the receiver's native ring height at receiver age `age`.
///
/// From age 20 the leading ring is `L = 2 * (age - 20)`. Ring `k` rises when
/// `L - k` lies in `0..20` and is a multiple of 8; it then has native Y
/// `-(150 + (age - 20) * -150 / 24)` with the division truncated toward zero,
/// and every other ring is flat.
fn ripple_height(age: u16, ring: usize) -> i32 {
    let Some(wave) = i32::from(age).checked_sub(20) else {
        return 0;
    };
    let behind = 2 * wave - ring as i32;
    if (0..20).contains(&behind) && behind % 8 == 0 {
        -(150 + wave * -150 / 24)
    } else {
        0
    }
}

/// Identifies the `TAMA_1` orb bank.
const ORB: usize = 0;
/// Identifies the `KIRA_1` sparkle bank.
const SPARKLE: usize = 1;
/// Identifies the `TAMA_2` small orb bank.
const SMALL_ORB: usize = 2;

impl Phoenix {
    /// Declares the summon model, fire, shine, rainbow, flame and column meshes, the arena receiver and orb banks.
    pub(crate) const ASSETS: &'static [EffectAsset] = &[
        EffectAsset::Model(ModelSource {
            asset: ModelAssetId(0),
            prefix: "ff7/data/battle/pheonixd",
        }),
        // Descriptor parameter 0xc8 selects the mesh multiplier 200.
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            texture_directory: Some("ff7/data/battle"),
            ..MeshSource::new(
                FIRE_1,
                "ff7/data/battle/summon/fenic/fire_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            texture_directory: Some("ff7/data/battle"),
            ..MeshSource::new(
                FIRE_2,
                "ff7/data/battle/summon/fenic/fire_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                SHINE,
                "ff7/data/battle/shine_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                RAINBOW,
                "ff7/data/battle/rainbow.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            texture_directory: Some("ff7/data/battle/summon/fenic"),
            ..MeshSource::new(
                FLAME_1,
                "ff7/data/battle/flame1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            texture_directory: Some("ff7/data/battle/summon/fenic"),
            ..MeshSource::new(
                FLAME_2,
                "ff7/data/battle/flame2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Radial(RadialSource {
            asset: MeshAssetId(RIPPLE),
            rings: ripple_rings,
            segments: 16,
            center_z: 0,
            uv_center: 96.0,
            uv_size: RIPPLE_IMAGE as f32,
            poses: RIPPLE_TICKS,
            height: ripple_height,
            blend: EffectBlend::Opaque,
            depth: ModelDepth::Automatic,
        }),
        // A unit-wide, 10-unit-tall untextured quad colored by its samples. The
        // semitransparent flat quads (packet 0x2a) take the default packet mode,
        // which routes them to the additive primitive group.
        EffectAsset::Quad(QuadSource {
            asset: MeshAssetId(COLUMN),
            size: Vec2::new(1.0, 10.0),
            uv: Rect {
                min: Vec2::ZERO,
                max: Vec2::ONE,
            },
            cells: UVec2::ONE,
            wave: None,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
        }),
        EffectAsset::Sprite(SpriteSource::new(
            ORB,
            "ff7/data/battle/summon/fenic/tama_1.s",
            SpriteTextures::Single("ff7/data/battle/summon/fenic/tama_1.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )),
        // The table's texture origins subtract V 64 so that they address the 256 x 32 image.
        EffectAsset::Sprite(SpriteSource::table(
            SPARKLE,
            &data::SPARKLE,
            SpriteTextures::Single("ff7/data/battle/kira_1.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
        // The table's texture origin subtracts U 64 so that it addresses the 32 x 32 image.
        EffectAsset::Sprite(SpriteSource::table(
            SMALL_ORB,
            &data::SMALL_ORB,
            SpriteTextures::Single("ff7/data/battle/tama_2.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )),
    ];
}

/// Defines frame 0's origin.
const FRAME: EffectAnchor = EffectAnchor::frame(0, Vec3::ZERO);

/// Defines the first camera program in frame-local Bevy axes.
///
/// Native `(x, y, z)` becomes Bevy `(x, -y, -z)` at scale 0.01. Shape `0x2ff`
/// applies two quarter-sine passes with full weight.
const CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 229,
    commands: &[
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 25.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-15.0, 20.0, -15.0))),
        CameraCommand::focus(CameraMotion::Hold(14)),
        CameraCommand::eye(CameraMotion::Hold(14)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 15,
            target: Vec3::new(0.0, 0.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Hold(15)),
        CameraCommand::focus(CameraMotion::Hold(25)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 25,
            target: Vec3::new(-30.0, 5.0, -30.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(20)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 20,
            target: Vec3::new(-50.0, 10.0, -50.0),
        }),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 45,
            target: Vec3::new(0.0, 30.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 45,
            target: Vec3::new(0.0, 20.0, -70.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(30)),
        CameraCommand::eye(CameraMotion::Hold(30)),
        CameraCommand::focus(CameraMotion::Interpolate {
            ticks: 5,
            target: Vec3::new(0.0, 15.0, 0.0),
            easing: CameraWordEasing::Shape(767),
        }),
        CameraCommand::eye(CameraMotion::Interpolate {
            ticks: 5,
            target: Vec3::new(0.0, 0.0, -150.0),
            easing: CameraWordEasing::Shape(767),
        }),
        CameraCommand::focus(CameraMotion::Hold(15)),
        CameraCommand::eye(CameraMotion::Hold(15)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 45,
            target: Vec3::new(0.0, 50.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 45,
            target: Vec3::new(0.0, 0.0, -100.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(-5.0, 0.0, -60.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-80.0, 70.0, -100.0))),
        CameraCommand::focus(CameraMotion::Hold(15)),
        CameraCommand::eye(CameraMotion::Hold(15)),
        CameraCommand::End,
    ],
};

/// Defines the second camera program in frame-local Bevy axes.
const WIDE_CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 229,
    commands: &[
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 25.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-15.0, 20.0, 0.0))),
        CameraCommand::focus(CameraMotion::Hold(14)),
        CameraCommand::eye(CameraMotion::Hold(14)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 15,
            target: Vec3::new(0.0, 0.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Hold(15)),
        CameraCommand::focus(CameraMotion::Hold(25)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 25,
            target: Vec3::new(-30.0, 5.0, 10.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(20)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 20,
            target: Vec3::new(-50.0, 10.0, 40.0),
        }),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 45,
            target: Vec3::new(0.0, 30.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 45,
            target: Vec3::new(0.0, 20.0, -70.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(30)),
        CameraCommand::eye(CameraMotion::Hold(30)),
        CameraCommand::focus(CameraMotion::Interpolate {
            ticks: 5,
            target: Vec3::new(0.0, 15.0, 0.0),
            easing: CameraWordEasing::Shape(767),
        }),
        CameraCommand::eye(CameraMotion::Interpolate {
            ticks: 5,
            target: Vec3::new(0.0, 0.0, -150.0),
            easing: CameraWordEasing::Shape(767),
        }),
        CameraCommand::focus(CameraMotion::Hold(15)),
        CameraCommand::eye(CameraMotion::Hold(15)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 45,
            target: Vec3::new(0.0, 50.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 45,
            target: Vec3::new(0.0, 0.0, -100.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(-5.0, 0.0, -60.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-80.0, 70.0, -100.0))),
        CameraCommand::focus(CameraMotion::Hold(15)),
        CameraCommand::eye(CameraMotion::Hold(15)),
        CameraCommand::End,
    ],
};

/// Defines the camera drift at ages 95..=109.
///
/// The view then follows a transform whose rotation is frame 0's and whose
/// position is the preceding eye. In a battle without earlier writes to that
/// transform the position comes from the battle view alone, so the eye climbs
/// and backs away by native `(0, -800, 1500)` per age while the focus stays
/// native `(0, 200, 0)` from the preceding eye. Native `(x, y, z)` converts to
/// frame-local Bevy `(x, -y, -z) * 0.01`.
const DRIFT: CameraDrift = CameraDrift {
    start: 95,
    ticks: 15,
    eye: Vec3::new(0.0, 8.0, -15.0),
    focus: Vec3::new(0.0, -2.0, 0.0),
};

/// Returns Phoenix's frame-local position at rise age `age`, counted from age 75.
///
/// The rise sets native Y `-1000 + trunc(age * -1500 / 45)` for ages 0 to 44
/// and then holds at -2466.
fn rider(age: u32) -> Vec3 {
    let rise = age.min(44) as i32 * 1500 / 45;
    Vec3::new(0.0, (1000 + rise) as f32 * BATTLE_SCALE, 0.0)
}

/// Returns a mesh sample with frame-local translation, rotation, scale and opacity.
fn pose(translation: Vec3, rotation: Quat, scale: Vec3, opacity: f32) -> MeshSample {
    MeshSample {
        transform: Transform {
            translation,
            rotation,
            scale,
        },
        opacity: opacity.clamp(0.0, 1.0),
        ..MeshSample::IDENTITY
    }
}

/// Builds a frame-anchored mesh clip from per-tick samples.
fn clip(mesh: usize, anchor: EffectAnchor, samples: Vec<MeshSample>) -> MeshRecipe {
    MeshRecipe {
        mesh: MeshAssetId(mesh),
        anchor,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Defines a sprite drawn for `ticks` from `bank` at `anchor` with a fixed scale.
fn sprite(bank: usize, anchor: EffectAnchor, ticks: u16, scale: f32) -> SpriteRecipe {
    SpriteRecipe {
        assets: SpriteChoice::Fixed(SpriteAssetId(bank)),
        playback: SpritePlayback::Hold {
            frame: SpriteChoice::Fixed(0),
            ticks,
        },
        anchor,
        scale: SpriteScale::uniform(scale),
        ..SpriteRecipe::DEFAULT
    }
}

impl EffectBehavior for Phoenix {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            self.wide = context.random.random_bool(0.5);
            self.heading = heading(context);
        }
        let context_origin = context.origin;
        let ray = (RAY_AGE..RAY_AGE + RAYS)
            .contains(&age)
            .then(|| light_ray(&mut context.random, &mut self.ray_roll));
        let mut effect = context.branch(None, 0);
        if let Some(ray) = ray {
            effect.start(ray)?;
        }
        match age {
            0 => {
                // Native center offset 5000 converts to 50 world units along the captured heading.
                effect.start(EffectOperation::CaptureFrame(FrameRecipe::along_z(
                    0,
                    EffectAnchor::INVOCATION,
                    EffectAnchor::source(PointSelection::Index(0)),
                    50.0,
                )))?;
                let camera = if self.wide { WIDE_CAMERA } else { CAMERA };
                effect.start(EffectOperation::WordCamera(camera.load()?.drift(DRIFT)?))?;
                // The fixed capture rows (0x1000, 0, 0), (0, 0, -0x1000) and
                // (0, 0x1000, 0) look down from native depth 24 * 0x200 = 12288.
                // With frame yaw zero the original subtracts the frame's native
                // world Z instead of adding it, which moves the image center by
                // `-2 * z` native rows; frame Z is the invocation's Bevy Z plus 50,
                // so the shift is `200 * z + 10000`. The 192-pixel image uses the
                // focal length 0x200: fov `2 * atan(96 / 512)`.
                let shift = if self.heading > 0.0 {
                    200.0 * context_origin.z + 10000.0
                } else {
                    0.0
                };
                effect.start(EffectOperation::CaptureImage(CaptureRecipe {
                    slot: CaptureSlot(0),
                    view: CaptureView::Native {
                        anchor: FRAME,
                        matrix: Mat3::from_cols(Vec3::X, Vec3::Z, Vec3::NEG_Y),
                        translation: Vec3::new(0.0, shift, 12288.0),
                        fov: 2.0 * (96.0_f32 / 512.0).atan(),
                    },
                    subject: CaptureSubject::Arena(0),
                    key: false,
                    size: UVec2::splat(RIPPLE_IMAGE),
                    // The cap outlasts the return at 215 and the visual tails after it;
                    // visual drainage frees the image earlier.
                    ticks: 400,
                }))?;
            }
            10 => {
                for sound in [497, 498, 499] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
                // The receiver draws ring height pose `age` on its age `age`.
                let samples = (0..RIPPLE_TICKS)
                    .map(|age| MeshSample {
                        shape: f32::from(age),
                        ..MeshSample::IDENTITY
                    })
                    .collect::<Vec<_>>();
                effect.start(EffectOperation::Mesh(MeshRecipe {
                    texture: MeshTexture::Capture(CaptureSlot(0)),
                    ..clip(RIPPLE, FRAME, samples)
                }))?;
            }
            55 => {
                for sound in [500, 501, 502] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
                // Yaw turns by 128 per tick in opposite directions; the wings grow over 20
                // ticks, then swell by 0x800 / 45 per tick while fading.
                for (mesh, sign) in [(FIRE_1, 1.0), (FIRE_2, -1.0)] {
                    let samples = (0..65)
                        .map(|age| {
                            let age = age as f32;
                            let (scale, opacity) = if age < 20.0 {
                                (age / 20.0, 1.0)
                            } else {
                                (1.0 + (age - 20.0) * 0.5 / 45.0, 1.0 - (age - 20.0) / 45.0)
                            };
                            pose(
                                Vec3::ZERO,
                                Quat::from_rotation_y(
                                    -sign * age * 128.0 * Angle::RADIANS_PER_UNIT,
                                ),
                                Vec3::splat(scale),
                                opacity,
                            )
                        })
                        .collect();
                    effect.start(EffectOperation::Mesh(clip(mesh, FRAME, samples)))?;
                }
            }
            75 => {
                // The model event queued at age 74 runs after this update's
                // main step, so Phoenix first shows with the rise at age 75.
                effect.start(EffectOperation::Model(self.model()))?;
                // The shine stands 300 above the rising model, pushed 1000 along the
                // sight ray; its camera-space Y scale is zero, so it draws as a flat streak.
                let samples = (0..60)
                    .map(|age| {
                        let width = (0x800 as f32 + age as f32 * 4096.0 / 60.0) / 4096.0;
                        let opacity = 1.0 - (age as f32 - 50.0).max(0.0) / 10.0;
                        MeshSample {
                            transform: Transform {
                                translation: rider(age) + Vec3::new(0.0, 3.0, 0.0),
                                scale: Vec3::new(width, 0.01, width),
                                ..Transform::IDENTITY
                            },
                            radial: 10.0,
                            opacity,
                            ..MeshSample::IDENTITY
                        }
                    })
                    .collect();
                effect.start(EffectOperation::Mesh(MeshRecipe {
                    motion: Some(MeshMotion::Camera),
                    ..clip(SHINE, FRAME, samples)
                }))?;
            }
            130 => {
                // Scale `0x800 + age * 0x300 / 15`; fade falls over five ticks and rises over the last five.
                let samples = (0..15)
                    .map(|age| {
                        let scale = (0x800 as f32 + age as f32 * 0x300 as f32 / 15.0) / 4096.0;
                        let opacity = match age {
                            0..5 => age as f32 / 5.0,
                            5..10 => 1.0,
                            _ => 1.0 - (age - 9) as f32 / 5.0,
                        };
                        MeshSample {
                            radial: -10.0,
                            ..pose(Vec3::ZERO, Quat::IDENTITY, Vec3::splat(scale), opacity)
                        }
                    })
                    .collect();
                effect.start(EffectOperation::Mesh(MeshRecipe {
                    motion: Some(MeshMotion::Camera),
                    // Native (0, -3000, 0) converts to Bevy local (0, 30, 0).
                    ..clip(
                        RAINBOW,
                        EffectAnchor::frame(0, Vec3::new(0.0, 30.0, 0.0)),
                        samples,
                    )
                }))?;
            }
            150 => {
                for sound in [503, 504, 505] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
                for copy in 0..5 {
                    effect.start(EffectOperation::Mesh(flame(copy)))?;
                }
            }
            213 => effect.start(EffectOperation::RemoveModel(ModelSlot(0)))?,
            _ => {}
        }
        // The orb falls from native (0, -3125, 0) by 156 per tick and sheds sparkles.
        if let Some(drop) = age.checked_sub(10).filter(|drop| *drop < 20) {
            let position = Vec3::new(0.0, 31.25 - 1.56 * drop as f32, 0.0);
            // One orb moves for the 20 ticks, so presentation interpolates its fall.
            if drop == 0 {
                effect
                    .birth(drop)
                    .start(EffectOperation::ParticleBurst(ParticleRecipe {
                        // Native Q12 scale 0x400 converts to 0.25.
                        sprite: sprite(ORB, EffectAnchor::frame(0, position), 20, 0.25),
                        distribution: ParticleDistribution::Independent {
                            position: VectorSpread::Fixed { value: Vec3::ZERO },
                            velocity: VectorSpread::Fixed {
                                value: velocity(IVec3::new(0, 156, 0)),
                            },
                        },
                        ..ParticleRecipe::DEFAULT
                    }))?;
            }
            self.sparkles += 192;
            let count = (self.sparkles / 256) as u16;
            self.sparkles %= 256;
            effect
                .birth(drop)
                .start(EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        assets: SpriteChoice::Fixed(SpriteAssetId(SPARKLE)),
                        anchor: EffectAnchor::frame(0, position),
                        ..SpriteRecipe::DEFAULT
                    },
                    count,
                    // Native jitter `random % 400 - 200` per axis converts by 0.01.
                    distribution: ParticleDistribution::Independent {
                        position: VectorSpread::BoxRange {
                            min: Vec3::splat(-2.0),
                            max: Vec3::splat(1.99),
                        },
                        velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                    },
                    ..ParticleRecipe::DEFAULT
                }))?;
        }
        // Three orbs per tick rise around the model for 45 ticks.
        for birth in births(age, 75, 45, 1) {
            effect
                .birth(birth)
                .start(EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        assets: SpriteChoice::Fixed(SpriteAssetId(ORB)),
                        playback: SpritePlayback::Hold {
                            frame: SpriteChoice::Fixed(0),
                            ticks: 15,
                        },
                        // Neutral RGB 128 falls by 128 / 5 per tick from age 10.
                        color: SpriteColor::Fade {
                            from: Vec4::ONE,
                            to: Vec4::new(0.0, 0.0, 0.0, 1.0),
                            start: 9,
                            end: 14,
                        },
                        // Native Y -500 converts to Bevy local Y 5.
                        anchor: EffectAnchor::frame(0, Vec3::new(0.0, 5.0, 0.0)),
                        // Native Q12 scale 0x200..0x7ff converts to 0.125..0.5.
                        scale: SpriteScale::UniformRange {
                            min: Q12(0x200).to_f32(),
                            max: Q12(0x7ff).to_f32(),
                        },
                        ..SpriteRecipe::DEFAULT
                    },
                    count: 3,
                    // Native radius 500..1499 and rise 500..999 per update convert by 0.01 and 0.3.
                    distribution: ParticleDistribution::Radial(RadialBurst {
                        radius: Vec2::new(5.0, 14.99),
                        height: Vec2::ZERO,
                        extent: 0.0,
                        speed: Vec2::ZERO,
                        vertical: Vec2::new(150.0, 299.7),
                    }),
                    // Native damping 0xd00 / 0x1000 follows each move.
                    velocity_scale: Vec3::splat(Q12(0xd00).to_f32()),
                    integrator: ParticleIntegrator::PositionFirst,
                    ..ParticleRecipe::DEFAULT
                }))?;
        }
        // Twenty light columns stand on a radius-1500 ring at native height -500, one per tick.
        if let Some(column) = age.checked_sub(75).filter(|column| *column < 20) {
            let sector = (column * 7 + 3) % 20;
            let yaw = Q12::ratio(sector as i32, 20).0 + context.random.random_range(0..153);
            let half_width = context.random.random_range(0..250) + 50;
            let lean = context.random.random_range(0..16) + 16;
            let angle = Angle(yaw).radians();
            // Native (1500 sin, -500, 1500 cos) converts to Bevy (15 sin, 5, -15 cos) in frame 0.
            let position = Vec3::new(15.0 * angle.sin(), 5.0, -15.0 * angle.cos());
            // Native packed color 0x408080 holds R 0x80, G 0x80 and B 0x40.
            let color = Vec4::new(0.5, 0.5, 0.25, 1.0);
            let samples = (0..45)
                .map(|age: i32| {
                    // The native half-width grows over ages 0..=4 and shrinks over 40..=44
                    // with truncating division; the pitch falls by `lean` on ages 35..=44.
                    let half = match age {
                        0..5 => half_width * age / 5,
                        40.. => half_width + (-half_width * (age - 40)) / 5,
                        _ => half_width,
                    };
                    let pitch = -lean * (age - 34).max(0);
                    // The sheet faces the ring center by its native yaw and leans outward
                    // about its base by the native pitch.
                    let rotation = euler_yxz(IVec3::new(pitch, yaw, 0));
                    MeshSample {
                        // Eight quads span native Y 0..-8000, 80 world units above the base.
                        transform: Transform {
                            translation: rotation * Vec3::new(0.0, 40.0, 0.0),
                            rotation,
                            scale: Vec3::new(half as f32 * 0.02, 8.0, 1.0),
                        },
                        display_mix: color,
                        ..MeshSample::IDENTITY
                    }
                })
                .collect();
            context
                .branch(None, column)
                .start(EffectOperation::Mesh(clip(
                    COLUMN,
                    EffectAnchor::frame(0, position),
                    samples,
                )))?;
        }
        // One hundred orbs burst from native (0, -2000, 0).
        if age == 120 {
            let samples: Vec<SpriteSample> = (0..30)
                .map(|age| SpriteSample {
                    offset: Vec2::ZERO,
                    // Native ages 0..=4 multiply the scale by `age * 0x1000 / 5`, truncated.
                    scale: Vec2::splat(Q12(Q12::ratio(age, 5).0.min(0x1000)).to_f32()),
                    roll: 0.0,
                    radial: RadialSample::Offset { distance: 0.0 },
                })
                .collect();
            let track = Arc::new(SpriteTrack {
                plane: TrackPlane::Camera,
                samples: samples.into(),
                orientation: SpriteAngle::Fixed { angle: 0.0 },
            });
            for orb in 0..BURST_ORBS {
                // Native Q12 scale `(rand & 0x3ff) + 0x200`.
                let scale = Q12(context.random.random_range(0..0x400) + 0x200).to_f32();
                let pitch = context.random.random_range(0..0x200);
                let roll = context.random.random_range(0..0x1000);
                let speed = context.random.random_range(0..200) + 300;
                let slot = AnchorSlot(BURST_PATHS + orb);
                let mut branch = context.branch(None, orb as u32);
                branch.start(EffectOperation::CapturePath {
                    slot,
                    origin: EffectAnchor::frame(0, Vec3::new(0.0, 20.0, 0.0)),
                    offsets: burst_path(pitch, roll, speed, self.heading).into(),
                })?;
                branch.start(EffectOperation::Sprite(SpriteRecipe {
                    track: Some(track.clone()),
                    color: SpriteColor::Fade {
                        from: Vec4::ONE,
                        to: Vec4::new(0.0, 0.0, 0.0, 1.0),
                        start: 24,
                        end: 29,
                    },
                    ..sprite(
                        ORB,
                        EffectAnchor {
                            source: AnchorSource::Path(slot),
                            ..EffectAnchor::default()
                        },
                        BURST_TICKS as u16,
                        scale,
                    )
                }))?;
            }
        }
        // Two small orbs per tick stream across the arena for 35 ticks.
        for birth in births(age, 150, 35, 1) {
            for orb in 0..2 {
                let angle = context.random.random_range(0..0x1000);
                let speed = context.random.random_range(0..200) + 300;
                // Native Q12 scale `(rand & 0x1fff) + 0x1000`.
                let scale = Q12(context.random.random_range(0..0x2000) + 0x1000).to_f32();
                // Native (1800 sin a, 1800 cos a, 0) with Q12 sines, truncated, converts
                // to Bevy (x, -y, -z) * 0.01; the tilt turns it by native pitch -128.
                let radius = |turn: i32| Trig::F32Round.sin(Angle(turn)).mul(0x708);
                let tilt = euler_yxz(IVec3::new(-128, 0, 0));
                let position = tilt
                    * Vec3::new(radius(angle) as f32, -radius(angle + 0x400) as f32, 0.0)
                    * BATTLE_SCALE;
                // Native Z speed per update turns by the tilt.
                let velocity = tilt * velocity(IVec3::new(0, 0, speed));
                context
                    .branch(None, birth * 2 + orb)
                    .start(EffectOperation::ParticleBurst(ParticleRecipe {
                        sprite: sprite(
                            SMALL_ORB,
                            EffectAnchor::frame(0, Vec3::new(0.0, 30.0, 0.0)),
                            30,
                            scale,
                        ),
                        distribution: ParticleDistribution::Independent {
                            position: VectorSpread::Fixed { value: position },
                            velocity: VectorSpread::Fixed { value: velocity },
                        },
                        ..ParticleRecipe::DEFAULT
                    }))?;
            }
        }
        if age == 215 {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= 215))
    }
}

impl Phoenix {
    /// Builds Phoenix's 138-tick rise through event 2 at age 213.
    ///
    /// Each tick is a path phase whose velocity reaches the next position.
    fn model(&self) -> ModelRecipe {
        let phases = (0..138)
            .map(|age| MotionPhase {
                ticks: 1,
                travel: 0.0,
                // Per-tick displacements convert to per-second rates by 30.
                velocity: (rider(age + 1) - rider(age)) * BATTLE_RATE,
                acceleration: Vec3::ZERO,
            })
            .collect::<Vec<_>>();
        ModelRecipe {
            asset: ModelAssetId(0),
            slot: ModelSlot(0),
            ticks: 138,
            anchor: EffectAnchor::frame(0, rider(0)),
            transform: Transform::from_rotation(Quat::from_xyzw(0.0, 1.0, 0.0, 0.0)),
            motion: Some(MotionPath {
                target: FRAME,
                offset: Vec3::ZERO,
                facing: MotionFacing::Fixed,
                phases: Cow::Owned(phases),
            }),
            ..ModelRecipe::DEFAULT
        }
    }
}

/// Builds a flame stream copy: copies 0..3 draw `FLAME1`, copy 4 draws `FLAME2`.
///
/// Scale is (0x4000, 0x4000, 0x6000); the base rotation X -128 precedes the
/// local rotation (0, 0x800, age * 32) and also turns the native translation
/// (0, -3000, z). `FLAME1` starts at native Z 14000; Z advances by 1000 per
/// tick and wraps by 9216 above 14999. Each later copy adds the native vector
/// (0, 0, 1536) turned by the scaled local rotation: the Z scale 6 and the yaw
/// 0x800 make it (0, 0, -9216), so the four copies tile the stream without
/// gaps. `FLAME2` stays at native (0, -3000, -7000). Fade rises from age 50.
/// The camera looks along the stream, which fills the 4:3 view, so the copies
/// cover wider windows as well.
fn flame(copy: u32) -> MeshRecipe {
    let base = Quat::from_rotation_x(-128.0 * Angle::RADIANS_PER_UNIT);
    let samples = (0..65u32)
        .map(|age| {
            let z = if copy < 4 {
                let mut z = 14000.0 + 1000.0 * age as f32;
                while z > 14999.0 {
                    z -= 9216.0;
                }
                z - 9216.0 * copy as f32
            } else {
                -7000.0
            };
            let rotation = base
                * Quat::from_rotation_y(PI)
                * Quat::from_rotation_z(-(age as f32) * 32.0 * Angle::RADIANS_PER_UNIT);
            let opacity = 1.0 - (age as f32 - 50.0).max(0.0) / 15.0;
            pose(
                base * Vec3::new(0.0, 30.0, -z * BATTLE_SCALE),
                rotation,
                Vec3::new(4.0, 4.0, 6.0),
                opacity,
            )
        })
        .collect();
    MeshRecipe {
        sizing: MeshSizing::Cover,
        ..clip(if copy < 4 { FLAME_1 } else { FLAME_2 }, FRAME, samples)
    }
}
