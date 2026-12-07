//! Defines Alexander's collapsing arena, emergence, light wedges and judgment blast.
//!
//! [`Alexander`] captures the arena from above, sinks it into a deep pit on a
//! morphing receiver while smoke circles it, raises the summon model out of the
//! pit, then strikes the target side with light wedges, a blast mesh and a
//! sequence of explosion sprites. Runtime controllers own the model, meshes,
//! sprites, the capture and the arena fade.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Captures frame 0 and the arena image; picks a camera variant. |
//! | 5 | Shakes the camera; smoke circles the arena from 6 through 161. |
//! | 6 | Sinks the receiver through ten poses until 45; it holds through 105. Faces darken with depth. |
//! | 44 | Raises Alexander out of the pit over 45 ticks; he grows from half scale and brightens from black over 30. |
//! | 75 | Throws arena fragments through 124; each draws opaque, then fades out additively. |
//! | 105 | Darkens the arena over 50 ticks; smoke descends from 106 through 165. |
//! | 179 | Shakes the camera; smoke bursts around two origins through 194. |
//! | 190 | Directs blue smoke from Alexander's chest from 191 through 204. |
//! | 215 | Draws two energy paths from Alexander's chest and their ground strips through 249. |
//! | 245 | Flashes the target side and grows nine light wedges. |
//! | 250 | Starts the blast mesh, throws fragments from the target side and lays black ground triangles through 290. |
//! | 270 | Plays twelve explosion images through 281. |
//! | 272 | Raises the white overlay over ten ticks. |
//! | 289 | Removes Alexander's model; the arena fade clears. |
//! | 291 | Fades the overlay over eight ticks, reveals result recipients and returns. |
//!
//! [`energy`] builds the paths, strips and ground triangles; [`smoke`] builds
//! the smoke puffs and their paths.
//!
//! # Differences
//!
//! - Random draws use the runtime generator, so positions, angles, scales and
//!   the camera variant differ between casts (randomness).
//! - The original does not set the rotation bytes of the fragments thrown
//!   around the receiver and keeps the bytes of an earlier record; random
//!   bytes stand in for them (uninitialized values).
//!
//! # Coordinate space
//!
//! Positions are native effect-local XYZ and convert to frame-local Bevy
//! `(x, -y, -z) * 0.01`; the frame turns them with the heading. Ground
//! strips and triangles lie at native Y 0, above the stage floor that draws
//! 10 native units lower.

mod data;
mod energy;
mod smoke;

use super::{heading, Summon};
use crate::native::world;
use crate::random::rand15;
use lifestream_battle::authoring::{color, BATTLE_SCALE};
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_xyz;
use lifestream_battle::authoring::{
    asset::{
        EffectAsset, LmdGeometry, LmdSource, MeshSource, ModelSource, ShapeSource, SpriteFrames,
        SpriteSource, SpriteTableSource, SpriteTextures,
    },
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, CameraCommand, CameraMotion, CameraProgramSource,
        CaptureRecipe, CaptureSlot, CaptureSubject, CaptureView, EffectAnchor, EffectOperation,
        FrameRecipe, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample, MeshTexture, ModelAssetId,
        ModelRecipe, ModelShade, ModelSlot, OverlayRamp, ParticleRecipe, PointSelection,
        ShakeRecipe, SoundRecipe, SoundVoice, SpriteAssetId, SpriteChoice, SpritePlayback,
        SpriteRecipe, SpriteScale,
    },
    schema::{EffectScript, EffectScriptEntry},
    table::MeshTable,
};
use lifestream_render::model::ModelDepth;

use smoke::Steer;

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::{
    borrow::Cow,
    f32::consts::{FRAC_PI_2, TAU},
    num::NonZeroU8,
};

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F32Trunc;

/// Declares Alexander's action entry, framed between the invocation and the source actor.
pub(crate) static ALEXANDER: EffectScript = EffectScript {
    name: "alexander",
    assets: Alexander::ASSETS,
    entries: &EffectScriptEntry::start(&Summon::new(Alexander {
        wide: false,
        heading: 1.0,
        steer: [Steer::IDLE; 3],
    })),
};

/// Plays Alexander's collapsing arena, emergence and judgment.
///
/// Frame 0 projects the invocation onto the world Z axis, faces along the signed
/// world Z direction toward source actor 0 and moves 50 world units along that
/// heading. Every placement uses that frame.
#[derive(Clone)]
pub(crate) struct Alexander {
    /// Invocation-owned camera variant drawn at age 0; set selects the second program.
    pub wide: bool,
    /// Invocation-owned world Z sign of frame forward, sampled at age 0 through [`heading`].
    pub heading: f32,
    /// Invocation-owned directed-smoke channels, reset when the directed emitter starts at age 190.
    steer: [Steer; 3],
}

/// Identifies the morphing arena receiver.
const RECEIVER: usize = 0;
/// Identifies the first of three arena fragment meshes.
const FRAGMENT: usize = 1;
/// Identifies the light wedge mesh.
const WEDGE: usize = 4;
/// Identifies the first of the three additive arena fragment meshes that fading fragments draw.
const FRAGMENT_ADDITIVE: usize = 7;
/// Identifies the `FLASH_1` mesh.
const FLASH: usize = 5;
/// Identifies the `EXP_1` blast mesh.
const BLAST: usize = 6;

/// Identifies the `SMOKE_1` sprite bank.
const SMOKE: usize = 0;
/// Identifies the twelve-image explosion bank.
const EXPLOSION: usize = 1;
/// Identifies the `SMOKE_1` bank that holds its last group for a 17th frame.
const ORBIT_SMOKE: usize = 2;
/// Identifies the `SMOKE_1` bank of the directed smoke: ten frames on palette row 1.
const DIRECTED_SMOKE: usize = 3;

/// Defines the receiver's normalized texture size: native page U 64..255 and V 0..255.
const UV_SIZE: UVec2 = UVec2::new(192, 256);

impl Alexander {
    /// Declares the summon model, receiver and fragment meshes, wedge, flash, blast and sprite banks.
    pub(crate) const ASSETS: &'static [EffectAsset] = &[
        EffectAsset::Model(ModelSource {
            asset: ModelAssetId(0),
            prefix: "ff7/data/battle/alexdat",
        }),
        // A face mixes toward black by `(minimum native Y >> 2) / 0x1000`, so it
        // turns black at native depth 0x1000 * 4 = 0x4000.
        EffectAsset::Lmd(captured(
            RECEIVER,
            &data::RECEIVER,
            Some(ShapeSource::ShadedCycle {
                shapes: &RECEIVER_SHAPES,
                span: 0x4000,
            }),
        )),
        EffectAsset::Lmd(captured(FRAGMENT, &data::FRAGMENT_0, None)),
        EffectAsset::Lmd(captured(FRAGMENT + 1, &data::FRAGMENT_1, None)),
        EffectAsset::Lmd(captured(FRAGMENT + 2, &data::FRAGMENT_2, None)),
        // Fading fragments set descriptor flags 0x88, whose bit 0x08 draws the
        // captures of blend value 1 semitransparent: additive.
        EffectAsset::Lmd(LmdSource {
            blend: EffectBlend::Additive,
            ..captured(FRAGMENT_ADDITIVE, &data::FRAGMENT_0, None)
        }),
        EffectAsset::Lmd(LmdSource {
            blend: EffectBlend::Additive,
            ..captured(FRAGMENT_ADDITIVE + 1, &data::FRAGMENT_1, None)
        }),
        EffectAsset::Lmd(LmdSource {
            blend: EffectBlend::Additive,
            ..captured(FRAGMENT_ADDITIVE + 2, &data::FRAGMENT_2, None)
        }),
        // Descriptor flags 0xa8 draw the untextured wedge two-sided and semitransparent.
        EffectAsset::Lmd(LmdSource {
            asset: MeshAssetId(WEDGE),
            mesh: LmdGeometry::Table(&data::WEDGE),
            uv_size: None,
            held_quads: 0,
            texture: None,
            shape: None,
            scale: 1.0,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            palette: 0,
        }),
        // Descriptor parameters 0x190 and 0xc8 select the mesh multipliers 400 and 200.
        EffectAsset::Mesh(MeshSource {
            scale: 400.0,
            ..MeshSource::new(
                FLASH,
                "ff7/data/battle/summon/alexand/flash_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                BLAST,
                "ff7/data/battle/summon/alexand/exp_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Sprite(SpriteSource::new(
            SMOKE,
            "ff7/data/battle/summon/alexand/smoke_1.s",
            SpriteTextures::Single("ff7/data/battle/alex1.tex"),
            SpriteFrames::Range { start: 0, end: 16 },
            EffectBlend::Additive,
        )),
        // Packed palettes 0x7808 + 0x40 * n select rows 0..11 across the three pages.
        EffectAsset::Sprite(SpriteSource::new(
            EXPLOSION,
            "ff7/data/battle/exp_1a.s",
            SpriteTextures::Pages(&[
                (45, "ff7/data/battle/alex2_00.tex"),
                (46, "ff7/data/battle/alex2_01.tex"),
                (47, "ff7/data/battle/alex2_02.tex"),
            ]),
            SpriteFrames::Appended(&[
                (
                    SpriteTableSource::File("ff7/data/battle/summon/alexand/exp_2.s"),
                    1,
                ),
                (
                    SpriteTableSource::File("ff7/data/battle/summon/alexand/exp_3.s"),
                    2,
                ),
                (SpriteTableSource::File("ff7/data/battle/exp_4.s"), 3),
                (SpriteTableSource::File("ff7/data/battle/exp_5.s"), 4),
                (SpriteTableSource::File("ff7/data/battle/exp_6.s"), 5),
                (SpriteTableSource::File("ff7/data/battle/exp_7.s"), 6),
                (SpriteTableSource::File("ff7/data/battle/exp_8.s"), 7),
                (SpriteTableSource::File("ff7/data/battle/exp_9.s"), 8),
                (SpriteTableSource::File("ff7/data/battle/exp_10.s"), 9),
                (SpriteTableSource::File("ff7/data/battle/exp_11.s"), 10),
                (SpriteTableSource::File("ff7/data/battle/exp_12.s"), 11),
            ]),
            EffectBlend::Additive,
        )),
        // Orbiting puffs draw ages 0..=16; the group selector clamps 16 to the last group.
        EffectAsset::Sprite(SpriteSource::new(
            ORBIT_SMOKE,
            "ff7/data/battle/summon/alexand/smoke_1.s",
            SpriteTextures::Single("ff7/data/battle/alex1.tex"),
            SpriteFrames::Indices(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 15]),
            EffectBlend::Additive,
        )),
        // Directed puffs select group `age * 16 / 10` over ages 0..=9; the
        // packed palette word 0x40 selects row 0x40 >> 6 = 1.
        EffectAsset::Sprite(SpriteSource {
            palette: 1,
            ..SpriteSource::new(
                DIRECTED_SMOKE,
                "ff7/data/battle/summon/alexand/smoke_1.s",
                SpriteTextures::Single("ff7/data/battle/alex1.tex"),
                SpriteFrames::Indices(&[0, 1, 3, 4, 6, 8, 9, 11, 12, 14]),
                EffectBlend::Additive,
            )
        }),
    ];
}

/// Declares a mesh table that binds the captured arena image at birth.
const fn captured(asset: usize, mesh: &'static MeshTable, shape: Option<ShapeSource>) -> LmdSource {
    LmdSource {
        asset: MeshAssetId(asset),
        mesh: LmdGeometry::Table(mesh),
        uv_size: Some(UV_SIZE),
        held_quads: 0,
        texture: None,
        shape,
        scale: 1.0,
        blend: EffectBlend::Opaque,
        depth: ModelDepth::Automatic,
        palette: 0,
    }
}

/// Lists the receiver shapes in morph order: the initial positions, then the ten poses.
static RECEIVER_SHAPES: [&[[i16; 3]]; 11] = [
    &data::RECEIVER_POSITIONS,
    &data::POSES[0],
    &data::POSES[1],
    &data::POSES[2],
    &data::POSES[3],
    &data::POSES[4],
    &data::POSES[5],
    &data::POSES[6],
    &data::POSES[7],
    &data::POSES[8],
    &data::POSES[9],
];

/// Defines frame 0's origin.
const FRAME: EffectAnchor = EffectAnchor::frame(0, Vec3::ZERO);

/// Defines the target side: native effect-local (0, 0, 5000).
const TARGET: Vec3 = Vec3::new(0.0, 0.0, -50.0);

/// Defines the first camera program in frame-local Bevy axes.
///
/// Native `(x, y, z)` becomes Bevy `(x, -y, -z)` at scale 0.01.
const CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 315,
    commands: &[
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, -15.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(100.0, 30.0, 45.0))),
        CameraCommand::focus(CameraMotion::Hold(14)),
        CameraCommand::eye(CameraMotion::Hold(14)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, -15.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(100.0, 30.0, 45.0))),
        CameraCommand::focus(CameraMotion::Hold(30)),
        CameraCommand::eye(CameraMotion::Hold(30)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, -100.0, -20.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 150.0, -30.0))),
        CameraCommand::focus(CameraMotion::Hold(30)),
        CameraCommand::eye(CameraMotion::Hold(30)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 30.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(100.0, 50.0, -50.0))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 30,
            target: Vec3::new(0.0, 35.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Hold(30)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 20.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 10.0, -100.0))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 40,
            target: Vec3::new(0.0, 50.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Hold(40)),
        CameraCommand::focus(CameraMotion::Hold(10)),
        CameraCommand::eye(CameraMotion::Hold(10)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 15.0, -20.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-80.0, 0.0, -140.0))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 35,
            target: Vec3::new(-10.0, 15.0, -40.0),
        }),
        CameraCommand::eye(CameraMotion::Hold(35)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 38.0, -20.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-50.0, 38.0, -70.0))),
        CameraCommand::focus(CameraMotion::Hold(25)),
        CameraCommand::eye(CameraMotion::Hold(25)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 5,
            target: Vec3::new(10.0, 0.0, -30.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 25,
            target: Vec3::new(-100.0, 40.0, -120.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(25)),
        CameraCommand::eye(CameraMotion::Hold(25)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 5,
            target: Vec3::new(10.0, 0.0, -30.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 5,
            target: Vec3::new(-100.0, 50.0, -140.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(5)),
        CameraCommand::eye(CameraMotion::Hold(5)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 20,
            target: Vec3::new(10.0, 0.0, -30.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 20,
            target: Vec3::new(-100.0, 70.0, -220.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(20)),
        CameraCommand::eye(CameraMotion::Hold(20)),
        CameraCommand::focus(CameraMotion::Hold(21)),
        CameraCommand::eye(CameraMotion::Hold(21)),
        CameraCommand::End,
    ],
};

/// Defines the second camera program in frame-local Bevy axes.
const WIDE_CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 315,
    commands: &[
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, -15.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-100.0, 30.0, 45.0))),
        CameraCommand::focus(CameraMotion::Hold(14)),
        CameraCommand::eye(CameraMotion::Hold(14)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, -15.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-100.0, 30.0, 45.0))),
        CameraCommand::focus(CameraMotion::Hold(30)),
        CameraCommand::eye(CameraMotion::Hold(30)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, -100.0, -20.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 150.0, -30.0))),
        CameraCommand::focus(CameraMotion::Hold(30)),
        CameraCommand::eye(CameraMotion::Hold(30)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 30.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-100.0, 80.0, -50.0))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 30,
            target: Vec3::new(0.0, 35.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Hold(30)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 20.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 150.0, -80.0))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 40,
            target: Vec3::new(0.0, 50.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 40,
            target: Vec3::new(20.0, -10.0, -180.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(10)),
        CameraCommand::eye(CameraMotion::Hold(10)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 15.0, -20.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(40.0, 0.0, -70.0))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 35,
            target: Vec3::new(-10.0, 15.0, -40.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 35,
            target: Vec3::new(40.0, 0.0, -180.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 40.0, -20.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-10.0, 25.0, -70.0))),
        CameraCommand::focus(CameraMotion::Hold(25)),
        CameraCommand::eye(CameraMotion::Hold(25)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 5,
            target: Vec3::new(0.0, 0.0, -40.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 25,
            target: Vec3::new(-10.0, 50.0, -180.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(25)),
        CameraCommand::eye(CameraMotion::Hold(25)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 5,
            target: Vec3::new(0.0, 0.0, -40.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 5,
            target: Vec3::new(0.0, 80.0, -180.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(5)),
        CameraCommand::eye(CameraMotion::Hold(5)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 20,
            target: Vec3::new(0.0, 0.0, -40.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 20,
            target: Vec3::new(0.0, 100.0, -200.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(20)),
        CameraCommand::eye(CameraMotion::Hold(20)),
        CameraCommand::focus(CameraMotion::Hold(21)),
        CameraCommand::eye(CameraMotion::Hold(21)),
        CameraCommand::End,
    ],
};

/// Applies two quarter-sine passes to a Q12 progress in `0..=0x1000`.
///
/// Each pass computes `sin(q / 4)`, a quarter sine in Q12 turns.
fn ease_q12(progress: i32) -> i32 {
    let mut value = progress;
    for _ in 0..2 {
        value = Trig::F32Trunc.sin(Angle(value / 4)).0;
    }
    value
}

/// Returns Alexander's frame-local pose and black mix weight at emergence age `age`.
///
/// The emergence updates native placement after each publication, so model
/// age `a` shows the state after emergence age `a - 1`; age 0 shows the staged
/// birth at native Y 20000 with Q12 scale `0x1000` and full black.
///
/// | Emergence ages | Native Y | Native Z | Q12 scale and black weight |
/// | --- | --- | --- | --- |
/// | 0..=29 | See below | Center | `0x800 + ((0x1000 - q) * 0x800 >> 12)` and `q`, with `q` eased from `0x1000 - (age + 1) * 0x1000 / 30` |
/// | 30..=39 | See below | `∓(((age - 30) * 0x1000 / 10) * 1000 >> 12)`, negative on even ages | `0x1000` and zero |
/// | 40..=44 | Adds 200 per tick | Center | `0x1000` and zero |
///
/// Over ages 0..=39, Y is `20000 - ((0x1000 - p) * 21000 >> 12)` with `p`
/// eased from `0x1000 - (age + 1) * 0x1000 / 40`; it ends at native Y 0.
/// Native `(0, y, z)` converts to Bevy `(0, -y, -z) * 0.01`, and the model
/// faces the frame's backward direction, native yaw `0x800`.
fn emergence() -> Vec<(Transform, f32)> {
    let mut y = 20000;
    let mut scale = 0x1000;
    let mut black = 0x1000;
    let mut poses = Vec::with_capacity(46);
    let mut z = 0;
    for age in -1..45_i32 {
        if age >= 0 {
            z = match age {
                30..40 => {
                    let swing = Q12::ratio(age - 30, 10).mul(1000);
                    if age % 2 == 0 {
                        -swing
                    } else {
                        swing
                    }
                }
                _ => 0,
            };
            if age < 30 {
                let q = ease_q12(0x1000 - Q12::ratio(age + 1, 30).0);
                scale = Q12(q).complement().mul(0x800) + 0x800;
                black = q;
            }
            if age < 40 {
                let p = ease_q12(0x1000 - Q12::ratio(age + 1, 40).0);
                y = 20000 - Q12(p).complement().mul(21000);
            } else {
                y += 200;
            }
        }
        poses.push((
            Transform {
                translation: world(IVec3::new(0, y, z)),
                rotation: Quat::from_xyzw(0.0, 1.0, 0.0, 0.0),
                scale: Vec3::splat(Q12(scale).to_f32()),
            },
            Q12(black).to_f32(),
        ));
    }
    poses
}

/// Returns the arena darkening weight for an invocation age.
///
/// The weight of stage fade `0x400` rises over 50 ticks from age 105 and
/// clears at age 289.
fn darkness(age: u32) -> f32 {
    if !(105..289).contains(&age) {
        return 0.0;
    }
    color::stage_weight(0x400) * ((age - 104) as f32 / 50.0).min(1.0)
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

impl EffectBehavior for Alexander {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            self.wide = context.random.random_bool(0.5);
            self.heading = heading(context);
        }
        let h = self.heading;
        let mut effect = context.branch(None, 0);
        if (105..290).contains(&age) {
            effect.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(vec![darkness(age)]),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Mix,
            })?;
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
                effect.start(EffectOperation::WordCamera(camera.load()?))?;
                // The fixed capture transform holds the Q12 rows (0, 0, -0x600),
                // (-0x800, 0, 0) and (0, 0x800, 0) with translation (-563, 0, 12288),
                // applied to frame-local native positions. The rows' lengths 0.375,
                // 0.5 and 0.5 make the top-down view anisotropic. The 192 x 256 image
                // uses the battle projection, focal length 0x200: fov 2 * atan(120 / 512).
                effect.start(EffectOperation::CaptureImage(CaptureRecipe {
                    slot: CaptureSlot(0),
                    view: CaptureView::Native {
                        anchor: FRAME,
                        matrix: Mat3::from_cols(
                            Vec3::new(0.0, -0.5, 0.0),
                            Vec3::new(0.0, 0.0, 0.5),
                            Vec3::new(-0.375, 0.0, 0.0),
                        ),
                        translation: Vec3::new(-563.0, 0.0, 12288.0),
                        fov: 2.0 * (120.0f32 / 512.0).atan(),
                    },
                    subject: CaptureSubject::Arena(0),
                    key: false,
                    size: UV_SIZE,
                    ticks: 330,
                }))?;
            }
            5 => {
                for sound in [525, 526, 527] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
                // Native amplitude 50 shakes focus Z for 40 ticks, then focus Y for 30.
                effect.start(EffectOperation::Camera(
                    ShakeRecipe::linear(40, Vec3::Z, 50.0 * BATTLE_SCALE, 0.0).sample()?,
                ))?;
            }
            6 => {
                // Pose `floor(p / 4)` blends in quarters, p = age - 1; age 0 does not draw.
                // The receiver transform holds the Q12 rows (0, 0, 0x1000), (0, 0x1000, 0)
                // and (-0x1000, 0, 0) with translation (0, 0, -1500): a native quarter
                // turn, which is a Bevy turn of -90 degrees about Y, and native Z -1500,
                // Bevy frame-local Z 15.
                let samples = (1..101)
                    .map(|age| MeshSample {
                        shape: (age as f32 / 4.0).min(10.0),
                        transform: Transform::from_rotation(Quat::from_rotation_y(-FRAC_PI_2)),
                        ..MeshSample::IDENTITY
                    })
                    .collect::<Vec<_>>();
                effect.start(EffectOperation::Mesh(MeshRecipe {
                    mesh: MeshAssetId(RECEIVER),
                    anchor: EffectAnchor::frame(0, Vec3::new(0.0, 0.0, 15.0)),
                    texture: MeshTexture::Capture(CaptureSlot(0)),
                    animation: MeshAnimation::Samples(samples.into()),
                    ..MeshRecipe::DEFAULT
                }))?;
            }
            44 => effect.start(EffectOperation::Model(self.model()))?,
            45 => effect.start(EffectOperation::Camera(
                ShakeRecipe::linear(30, Vec3::Y, 50.0 * BATTLE_SCALE, 0.0).sample()?,
            ))?,
            75 => effect.start(EffectOperation::Camera(
                ShakeRecipe::linear(10, Vec3::Z, 50.0 * BATTLE_SCALE, -5.0 * BATTLE_SCALE)
                    .sample()?,
            ))?,
            85 => {
                for sound in [528, 529, 530] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
            }
            155 => {
                for sound in [531, 532, 533] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
            }
            179 => {
                // Native amplitude 40 decays over ten ticks on focus Y.
                effect.start(EffectOperation::Camera(
                    ShakeRecipe::linear(10, Vec3::Y, 40.0 * BATTLE_SCALE, -4.0 * BATTLE_SCALE)
                        .sample()?,
                ))?;
            }
            215 => {
                for sound in [534, 535, 536] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
            }
            245 => {
                // Scale `0x500 + (age * 0x1000 / 5) * 0x5b00 >> 12` grows over five ticks.
                let samples = (0..5)
                    .map(|age| {
                        let scale = (0x500 as f32 + age as f32 / 5.0 * 0x5b00 as f32) / 4096.0;
                        pose(TARGET, Quat::IDENTITY, Vec3::splat(scale), 1.0)
                    })
                    .collect();
                effect.start(EffectOperation::Mesh(clip(FLASH, samples)))?;
            }
            250 => {
                // X/Z scale 0x2500; Y mixes four eased passes and linear progress.
                let samples = (0..25)
                    .map(|age| {
                        let progress = age as f32 / 25.0;
                        let eased = (0..4).fold(progress, |value, _| (value * FRAC_PI_2).sin());
                        let height = (eased * 0.375 + progress * 0.625) * 3.3125;
                        let opacity = 1.0 - (age as f32 - 15.0).max(0.0) / 10.0;
                        pose(
                            TARGET,
                            Quat::IDENTITY,
                            Vec3::new(2.3125, height, 2.3125),
                            opacity,
                        )
                    })
                    .collect();
                effect.start(EffectOperation::Mesh(clip(BLAST, samples)))?;
            }
            272 => {
                if let Some(updates) = NonZeroU8::new(10) {
                    effect.start(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                        updates,
                    }))?;
                }
            }
            289 => effect.start(EffectOperation::RemoveModel(ModelSlot(0)))?,
            291 => {
                if let Some(updates) = NonZeroU8::new(8) {
                    effect.start(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                        updates,
                    }))?;
                }
            }
            _ => {}
        }
        // Smoke puffs that start to draw on this tick. Puffs of the orbiting,
        // descending and directed emitters draw from the tick after their
        // emitter update; the radial puffs draw from their birth tick.
        let mut puffs = Vec::new();
        if let Some(orbit) = age.checked_sub(6).filter(|orbit| *orbit < 140) {
            // Emitter update `orbit` births 1, 2, 4 and then 6 puffs.
            let count = match orbit {
                0..10 => 1,
                10..40 => 2,
                40..70 => 4,
                _ => 6,
            };
            puffs.extend(smoke::orbit(&mut context.random, count, h));
        }
        if age.checked_sub(106).is_some_and(|fall| fall < 45) {
            puffs.extend(smoke::descending(&mut context.random, h));
        }
        if age == 179 {
            puffs.extend(smoke::radial(&mut context.random, h));
        }
        if let Some(burst) = age.checked_sub(191).filter(|burst| *burst < 5) {
            // The directed emitter clears its channel countdowns on its first update.
            if burst == 0 {
                self.steer = [Steer::IDLE; 3];
            }
            puffs.extend(smoke::directed(&mut context.random, &mut self.steer, h));
        }
        for (index, puff) in puffs.into_iter().enumerate() {
            context
                .branch(None, index as u32)
                .start(EffectOperation::ParticleBurst(puff))?;
        }
        if age == 215 {
            let paths = energy::paths(&mut context.random);
            context.branch(None, 0).start_all(paths)?;
        }
        if age == 250 {
            let ground = energy::ground(&mut context.random);
            context.branch(None, 0).start(ground)?;
        }
        // Arena fragments A: three per tick for 50 ticks around the receiver.
        if let Some(throw) = age.checked_sub(75).filter(|throw| *throw < 50) {
            // The fragments start relative to Alexander's displayed native Y. The
            // model shows emergence pose `age - 44`; the last pose holds after the
            // emergence ends. Bevy Y converts back to native Y by `-y / 0.01`.
            let poses = emergence();
            let lift = poses
                .get(age.saturating_sub(44) as usize)
                .or(poses.last())
                .map_or(0, |(pose, _)| (-pose.translation.y * 100.0).round() as i32);
            for piece in 0..3u32 {
                let mesh = FRAGMENT + context.random.random_range(0..3);
                let angle = context.random.random_range(0..0xe00) - 0x300;
                let speed = context.random.random_range(0..70) + 80;
                let debris = Debris {
                    position: IVec3::new(
                        TRIG.cos(Angle(angle)).mul(3000),
                        context.random.random_range(0..4000) - 7000 + lift,
                        TRIG.sin(Angle(angle)).mul(1500) - 500,
                    ),
                    velocity: IVec3::new(
                        TRIG.cos(Angle(angle)).mul(speed),
                        0,
                        TRIG.sin(Angle(angle)).mul(speed),
                    ),
                    // The original leaves the rotation bytes of the previous record
                    // (uninitialized values); random bytes stand in for them.
                    rotation: [
                        context.random.random_range(0..=255),
                        context.random.random_range(0..=255),
                        context.random.random_range(0..=255),
                    ],
                    scale: context.random.random_range(0..256) + 80,
                };
                for (index, recipe) in fragment(mesh, debris.thrown(), 10, 5.0)
                    .into_iter()
                    .enumerate()
                {
                    context
                        .branch(None, (throw * 3 + piece) * 2 + index as u32)
                        .start(EffectOperation::Mesh(recipe))?;
                }
            }
        }
        // Arena fragments B: 40 rise from a ring around the target side.
        if age == 250 {
            for piece in 0..40u32 {
                let mesh = FRAGMENT + context.random.random_range(0..3);
                let angle = context.random.random_range(0..4096);
                let radius = context.random.random_range(0..4500) + 500;
                // A 15-bit random value masked by 0xffffff leaves the third byte zero.
                let bytes = rand15(&mut context.random);
                let debris = Debris {
                    position: IVec3::new(
                        TRIG.cos(Angle(angle)).mul(radius),
                        0,
                        (TRIG.sin(Angle(angle)).mul(radius)) + 5000,
                    ),
                    velocity: IVec3::new(0, -(context.random.random_range(0..600) + 200), 0),
                    rotation: [(bytes & 0xff) as u8, (bytes >> 8) as u8, 0],
                    scale: context.random.random_range(0..0x200) + 80,
                };
                for (index, recipe) in fragment(mesh, debris.rising(), 8, 6.0)
                    .into_iter()
                    .enumerate()
                {
                    context
                        .branch(None, piece * 2 + index as u32)
                        .start(EffectOperation::Mesh(recipe))?;
                }
            }
        }
        if let Some(wedges) = age.checked_sub(245).filter(|wedges| *wedges < 3) {
            for index in 0..3u32 {
                let sector = wedges * 3 + index;
                let yaw = (sector as f32 / 9.0) * TAU + context.random.random_range(0.0..0.3);
                let tilt = Angle(context.random.random_range(0..256) + 512).radians();
                let scale = Q12(context.random.random_range(0..0x1000) + 0x1000).to_f32();
                let rotation = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(tilt);
                let position = TARGET + Quat::from_rotation_y(yaw) * Vec3::new(0.0, 0.0, -10.0);
                // X scale grows over five ticks; fade rises over the last five.
                let samples = (0..10)
                    .map(|age| {
                        let width = scale * ((age + 1) as f32 / 5.0).min(1.0);
                        let opacity = 1.0 - (age as f32 - 4.0).max(0.0) / 5.0;
                        pose(position, rotation, Vec3::new(width, 1.0, 1.0), opacity)
                    })
                    .collect();
                context
                    .branch(None, sector)
                    .start(EffectOperation::Mesh(clip(WEDGE, samples)))?;
            }
        }
        // Twelve explosion images, one per tick, at view depth 4096.
        if let Some(image) = age.checked_sub(270).filter(|image| *image < 12) {
            context
                .branch(None, image)
                .start(EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        assets: SpriteChoice::Fixed(SpriteAssetId(EXPLOSION)),
                        playback: SpritePlayback::Hold {
                            frame: SpriteChoice::Fixed(image as usize),
                            ticks: 1,
                        },
                        // The fixed view-space translation is native (0, -296, 4096);
                        // it converts to Bevy view axes (x, -y, -z) * 0.01. The
                        // 320 by 320 pixel images cover the 320 by 240 view, so they
                        // zoom to cover wider and taller windows.
                        anchor: EffectAnchor::view_cover(Vec3::new(0.0, 2.96, -40.96)),
                        // Native Q12 diagonal 0x2800 converts to 2.5.
                        scale: SpriteScale::uniform(2.5),
                        ..SpriteRecipe::DEFAULT
                    },
                    ..ParticleRecipe::DEFAULT
                }))?;
        }
        if age == 291 {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= 291))
    }
}

impl Alexander {
    /// Builds Alexander's 245-tick rise from the pit through event 2 at age 289.
    ///
    /// The poses and black mix weights come from [`emergence`] in frame axes;
    /// the last pose and the neutral shading hold through expiry.
    fn model(&self) -> ModelRecipe {
        let (poses, shades): (Vec<_>, Vec<_>) = emergence()
            .into_iter()
            .map(|(pose, black)| {
                (
                    pose,
                    ModelShade {
                        tint: Vec4::new(0.0, 0.0, 0.0, black),
                        additive: false,
                    },
                )
            })
            .unzip();
        ModelRecipe {
            asset: ModelAssetId(0),
            slot: ModelSlot(0),
            ticks: 245,
            anchor: FRAME,
            poses: Cow::Owned(poses),
            shades: Cow::Owned(shades),
            ..ModelRecipe::DEFAULT
        }
    }
}

/// Builds a frame-anchored mesh clip from per-tick samples.
fn clip(mesh: usize, samples: Vec<MeshSample>) -> MeshRecipe {
    MeshRecipe {
        mesh: MeshAssetId(mesh),
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Holds an arena fragment's native state at birth.
struct Debris {
    /// Native frame-local position.
    position: IVec3,
    /// Native frame-local velocity per update.
    velocity: IVec3,
    /// Native Euler angle bytes; each byte times 16 is a Q12 angle.
    rotation: [u8; 3],
    /// Native Q12 uniform scale.
    scale: i32,
}

impl Debris {
    /// Returns the drawn poses of a fragment thrown around the receiver.
    ///
    /// Each update draws first. Then X and Y add their velocities. While the new
    /// native Y stays below 1, Z adds its velocity, every velocity component
    /// keeps `0xf00 / 0x1000` of itself, Y velocity gains 50 and the angle bytes
    /// add `(8, 16, 32)`. A fragment that reaches native Y 1 stops drawing. The
    /// fragment draws at most 15 updates.
    fn thrown(mut self) -> Vec<Transform> {
        let mut poses = Vec::with_capacity(15);
        for _ in 0..15 {
            poses.push(self.pose());
            self.position.x += self.velocity.x;
            self.position.y += self.velocity.y;
            if self.position.y >= 1 {
                break;
            }
            self.position.z += self.velocity.z;
            self.velocity = Q12(0xf00).mul_ivec3(self.velocity);
            self.velocity.y += 50;
            self.turn([8, 16, 32]);
        }
        poses
    }

    /// Returns the 14 drawn poses of a fragment that rises from the target side.
    ///
    /// Each update draws first. Then Y adds its velocity less 30, the velocity
    /// keeps `0xd00 / 0x1000` of itself and the angle bytes add `(4, 8, 21)`.
    fn rising(mut self) -> Vec<Transform> {
        let mut poses = Vec::with_capacity(14);
        for _ in 0..14 {
            poses.push(self.pose());
            self.position.y += self.velocity.y - 30;
            self.velocity.y = Q12(self.velocity.y).mul(0xd00);
            self.turn([4, 8, 21]);
        }
        poses
    }

    /// Adds wrapping steps to the angle bytes.
    fn turn(&mut self, steps: [u8; 3]) {
        for (byte, step) in self.rotation.iter_mut().zip(steps) {
            *byte = byte.wrapping_add(step);
        }
    }

    /// Converts the current state to a frame-local Bevy transform.
    ///
    /// Native `(x, y, z)` converts to Bevy `(x, -y, -z) * 0.01`. The angle bytes
    /// times 16 feed the `Rx * Ry * Rz` builder, and the Q12 scale divides by
    /// `0x1000`.
    fn pose(&self) -> Transform {
        Transform {
            translation: world(self.position),
            rotation: euler_xyz(IVec3::from_array(self.rotation.map(i32::from)) * 16),
            scale: Vec3::splat(Q12(self.scale).to_f32()),
        }
    }
}

/// Builds the two clips of an arena fragment with `poses` in frame-local Bevy axes.
///
/// The first `solid` poses draw opaque. The later poses draw additively from
/// the paired additive mesh and mix toward black by `(age - solid) / span`,
/// so the fragment fades out. The additive clip draws black, which adds
/// nothing, while the opaque clip shows.
fn fragment(mesh: usize, poses: Vec<Transform>, solid: usize, span: f32) -> [MeshRecipe; 2] {
    let opaque = poses
        .iter()
        .take(solid)
        .map(|transform| MeshSample {
            transform: *transform,
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    let additive = poses
        .into_iter()
        .enumerate()
        .map(|(age, transform)| MeshSample {
            transform,
            display_mix: Vec4::new(
                0.0,
                0.0,
                0.0,
                if age < solid {
                    1.0
                } else {
                    (age - solid) as f32 / span
                },
            ),
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    [
        (mesh, opaque),
        (mesh + FRAGMENT_ADDITIVE - FRAGMENT, additive),
    ]
    .map(|(mesh, samples)| MeshRecipe {
        mesh: MeshAssetId(mesh),
        anchor: FRAME,
        texture: MeshTexture::Capture(CaptureSlot(0)),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}
