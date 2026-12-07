//! Defines Kujata's lightning, ice, fire and closing bomb timeline.
//!
//! [`Kujata`] tints the arena through yellow, blue, red and black while it
//! grows a lightning graph above frame 0, assembles and shatters an ice crystal
//! around the targets, burns them with fire meshes and bouncing explosions,
//! then shows the summon model behind a bomb burst. Runtime controllers own the
//! model, meshes, sprites, ribbons and arena tint.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Captures frame 0; picks a camera variant; tints the arena yellow; flashes white. |
//! | 5..=49 | Grows the lightning graph: two branches start per tick through age 9; short flashes appear on even ages 15..=75. |
//! | 10..=49 | Each branch's tenth segment births a `JO_C01` tip every third tick. |
//! | 49 | Splits the ice crystal's triangles at the graph's segment endpoints. |
//! | 58..=64 | The triangles fly from the graph into the crystal, turning and fading in. |
//! | 65 | Tints the arena blue; assembles the ice crystal, holds it from 80 and shatters it from 100. |
//! | 111..=119 | Draws explosions at the even triangles of the shattering crystal. |
//! | 90 | Starts 15 light lines; the large flash follows at 95. |
//! | 120 | Tints the arena red; explosions converge on the crystal faces through 144. |
//! | 135 | Starts the fire column, fire rings and flashes. |
//! | 165 | Tints the arena black; ten explosion sources bounce toward Kujata through 209. |
//! | 215 | Bursts two bombs and a sonic ring with 20 lines. |
//! | 229 | Shows Kujata; the arena tint clears from 230. |
//! | 260 | Captures the arena from above; every enemy takes the receiver height under it through 333. |
//! | 273..=334 | Lays the captured arena on a radial receiver; a wave runs out from Kujata through 302 and the rings settle. |
//! | 268 | Shakes the camera for 30 ticks. |
//! | 305 | Reveals result recipients. |
//! | 333 | Removes Kujata's model. |
//! | 335 | Returns. |
//!
//! # Differences
//!
//! - The triangles past the original's written endpoint rows keep executable
//!   or previous-cast data; Lifestream leaves them at their centroids. The
//!   original also keeps the lightning pool, its phase records and the launch
//!   angle across casts; Lifestream starts every cast from zero.
//! - Enemies farther than the outer receiver ring take the outer ring's
//!   height; the original reads past its ring table there (memory corruption).

mod data;
mod ice;

use super::Summon;
use crate::native::world_vec;
use lifestream_battle::authoring::{color, BATTLE_SCALE};
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{
        EffectAsset, LmdGeometry, LmdSource, MeshSource, ModelSource, RadialRing, RadialSource,
        SpriteFrames, SpriteSource, SpriteTableSource, SpriteTextures, TextureSource,
    },
    behavior::{births, EffectBehavior, EffectContext, Flow},
    recipe::{
        ActorGroup, AnchorRadial, AnchorSlot, AnchorSource, ArenaFadeRecipe, ArenaTarget,
        CameraCommand, CameraMotion, CameraProgramSource, CaptureRecipe, CaptureSlot,
        CaptureSubject, CaptureView, ContinuityKey, EffectAnchor, EffectOperation, FragmentFade,
        FragmentRecipe, FragmentSnapshot, FragmentSources, FrameRecipe, FrameSlot, LightningRecipe,
        MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample, MeshTexture, ModelAssetId,
        ModelRecipe, ModelSlot, OverlayRamp, ParticleDistribution, ParticleRecipe, PointSelection,
        ScalarCurve, ShakeRecipe, SoundRecipe, SoundVoice, SpriteAssetId, SpriteChoice,
        SpritePlayback, SpriteRecipe, SpriteScale, StageCoincident, StageFollow, StageHinge,
        StageLevel, StageOrigin, StagePhase, StageRecipe, StageRelief, StageSelection,
        TextureAssetId, TextureFrames, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};
use lifestream_render::model::ModelDepth;

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, f32::consts::FRAC_PI_2, num::NonZeroU8};

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F32Round;

/// Declares Kujata's action entry, framed between the invocation and the source actor.
pub(crate) static KUJATA: EffectScript = EffectScript {
    name: "kujata",
    assets: Kujata::ASSETS,
    entries: &EffectScriptEntry::start(&KUJATA_START),
};

/// Supplies the state cloned at each Kujata invocation.
static KUJATA_START: Summon<Kujata> = Summon::new(Kujata {
    wide: false,
    bounces: Vec::new(),
});

/// Plays Kujata's lightning, ice, fire and bomb phases.
///
/// Frame 0 projects the invocation onto the world Z axis and faces along the signed
/// world Z direction toward source actor 0. Every placement uses that frame.
#[derive(Clone)]
pub(crate) struct Kujata {
    /// Invocation-owned camera variant drawn at age 0; set selects the second program.
    pub wide: bool,
    /// Invocation-owned explosion source paths in frame-local Bevy units, one position per tick.
    pub bounces: Vec<Vec<Vec3>>,
}

/// Identifies the `BOMB_1` mesh.
const BOMB: usize = 0;
/// Identifies the `FIRE_1` mesh.
const FIRE_1: usize = 1;
/// Identifies the `FIRE_2` mesh.
const FIRE_2: usize = 2;
/// Identifies the `FLASH_1` mesh.
const FLASH: usize = 3;
/// Identifies the `LINE_1` mesh.
const LINE_1: usize = 4;
/// Identifies the `LINE_2` mesh.
const LINE_2: usize = 5;
/// Identifies the `SONIC_1` mesh.
const SONIC: usize = 6;
/// Identifies the ice crystal mesh.
const ICE: usize = 7;
/// Identifies the ice crystal mesh with the lightning pattern texture coordinates.
const ICE_PATTERN: usize = 8;
/// Identifies the standalone `ICE_1` image that pattern layers bind.
const ICE_IMAGE: TextureAssetId = TextureAssetId(1);
/// Names the `ICE_1` texture.
const ICE_TEXTURE: &str = "ff7/data/battle/summon/kjata/ice_1.tex";

/// Identifies the radial receiver that carries the captured arena.
const WAVE: usize = 9;

/// Identifies the `EXP1..EXP16` explosion bank.
const EXPLOSION: usize = 0;
/// Identifies the `JO_C01` lightning tip bank.
const TIP: usize = 1;
/// Defines the `seffect3.tex` palette row of the lightning tips.
const TIP_PALETTE: u8 = 20;

/// Defines the receiver's lifetime in receiver ages: it draws ages 13..=74.
const WAVE_AGES: u16 = 75;

/// Defines the receiver's first drawn age.
const WAVE_DRAW: u16 = 13;

/// Defines the main age that starts the receiver and the enemy lift.
const WAVE_AGE: u32 = 260;

/// Defines the native distance between the receiver's evenly spaced rings.
const WAVE_SPACING: i32 = 0x180;

/// Defines the number of receiver rings, including the outer ring.
const WAVE_RINGS: usize = 33;

/// Returns the native height that the receiver writes to its center ring at receiver age `age`.
///
/// On ages 13..=42, with `p = (age - 13) * 0x1000 / 30` and
/// `h = (p * -1000 >> 12) + 1000`, the height is
/// `(-((sin(5 * p) + 0x1000) / 2) * h) >> 12`; other ages write zero.
fn wave_center(age: i32) -> i32 {
    if !(13..43).contains(&age) {
        return 0;
    }
    let progress = Q12::ratio(age - 13, 30).0;
    let height = Q12(progress).mul(-1000) + 1000;
    Q12(-((TRIG.sin(Angle(5 * progress)).0 + 0x1000) / 2)).mul(height)
}

/// Builds the wave rings around native Z -5000: rings 0..=31 lie
/// [`WAVE_SPACING`] apart and ring 32 at `0x2fa0`; the image radius grows by
/// 4 pixels per ring around (128, 128) up to 127.
fn wave_rings() -> Vec<RadialRing> {
    (0..=32)
        .map(|ring: i32| RadialRing {
            radius: if ring < 32 {
                ring * WAVE_SPACING
            } else {
                0x2fa0
            },
            uv_radius: (ring * 4).min(127) as f32,
            shade: 1.0,
        })
        .collect()
}

/// Returns the receiver's native ring height at receiver age `age`.
///
/// Every age shifts the ring heights outward by a ring and writes a new
/// center height, so ring `k` holds the center height written `k` ages earlier.
fn wave_height(age: u16, ring: usize) -> i32 {
    wave_center(i32::from(age) - ring as i32)
}

/// Defines the first path slot of the lightning tips; root `n` uses slot `TIP_PATHS + n`.
const TIP_PATHS: usize = 0;

/// Defines the drawn ages of a lightning tip, one per `JO_C01` group.
const TIP_TICKS: u16 = 8;

impl Kujata {
    /// Declares the summon model, fire and flash meshes, ice crystal, ribbon texture, arena receiver, explosion and tip banks.
    pub(crate) const ASSETS: &'static [EffectAsset] = &[
        EffectAsset::Model(ModelSource {
            asset: ModelAssetId(0),
            prefix: "ff7/data/battle/kujatada",
        }),
        // Descriptor parameter 0xc8 selects the mesh multiplier 200.
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                BOMB,
                "ff7/data/battle/summon/kjata/bomb_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                FIRE_1,
                "ff7/data/battle/summon/kjata/fire_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                FIRE_2,
                "ff7/data/battle/summon/kjata/fire_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                FLASH,
                "ff7/data/battle/summon/kjata/flash_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                LINE_1,
                "ff7/data/battle/summon/kjata/line_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                LINE_2,
                "ff7/data/battle/summon/kjata/line_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                SONIC,
                "ff7/data/battle/summon/kjata/sonic_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        // Packets 0x26 are semi-transparent: every crystal layer draws additively.
        EffectAsset::Lmd(LmdSource {
            asset: MeshAssetId(ICE),
            mesh: LmdGeometry::Table(&data::ICE),
            uv_size: None,
            held_quads: 0,
            texture: Some(ICE_TEXTURE),
            shape: None,
            scale: 1.0,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            palette: 0,
        }),
        EffectAsset::Lmd(LmdSource {
            asset: MeshAssetId(ICE_PATTERN),
            mesh: LmdGeometry::Table(&data::ICE_PATTERN),
            uv_size: None,
            held_quads: 0,
            texture: Some("ff7/data/battle/kujata00.tex"),
            shape: None,
            scale: 1.0,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            palette: 0,
        }),
        EffectAsset::Texture(TextureSource {
            asset: ICE_IMAGE,
            texture: ICE_TEXTURE,
            palette: 0,
        }),
        EffectAsset::Texture(TextureSource {
            asset: TextureAssetId(0),
            texture: "ff7/data/battle/kujata00.tex",
            palette: 0,
        }),
        EffectAsset::Radial(RadialSource {
            asset: MeshAssetId(WAVE),
            rings: wave_rings,
            segments: 16,
            center_z: -5000,
            uv_center: 128.0,
            uv_size: 256.0,
            poses: WAVE_AGES,
            height: wave_height,
            blend: EffectBlend::Opaque,
            depth: ModelDepth::Automatic,
        }),
        // The table draws from the hit page. The tip request overrides the
        // table's packed palette 0x7807 with word 0x0500, so 0x0500 >> 6 = 20
        // selects the white-to-blue row 20.
        EffectAsset::Sprite(SpriteSource {
            palette: TIP_PALETTE,
            ..SpriteSource::new(
                TIP,
                "ff7/data/battle/summon/kjata/jo_c01.s",
                SpriteTextures::Single("ff7/data/battle/seffect3.tex"),
                SpriteFrames::Range { start: 0, end: 8 },
                EffectBlend::Additive,
            )
        }),
        // Packed palettes 0x7848 + 0x40 * n select rows 1..16 across both pages.
        EffectAsset::Sprite(SpriteSource {
            palette: 1,
            ..SpriteSource::new(
                EXPLOSION,
                "ff7/data/battle/exp1.s",
                SpriteTextures::Pages(&[
                    (44, "ff7/data/battle/kujata00.tex"),
                    (45, "ff7/data/battle/kujata01.tex"),
                ]),
                SpriteFrames::Appended(&[
                    (SpriteTableSource::File("ff7/data/battle/exp2.s"), 2),
                    (SpriteTableSource::File("ff7/data/battle/exp3.s"), 3),
                    (SpriteTableSource::File("ff7/data/battle/exp4.s"), 4),
                    (SpriteTableSource::File("ff7/data/battle/exp5.s"), 5),
                    (SpriteTableSource::File("ff7/data/battle/exp6.s"), 6),
                    (SpriteTableSource::File("ff7/data/battle/exp7.s"), 7),
                    (SpriteTableSource::File("ff7/data/battle/exp8.s"), 8),
                    (SpriteTableSource::File("ff7/data/battle/exp9.s"), 9),
                    (SpriteTableSource::File("ff7/data/battle/exp10.s"), 10),
                    (SpriteTableSource::File("ff7/data/battle/exp11.s"), 11),
                    (SpriteTableSource::File("ff7/data/battle/exp12.s"), 12),
                    (SpriteTableSource::File("ff7/data/battle/exp13.s"), 13),
                    (SpriteTableSource::File("ff7/data/battle/exp14.s"), 14),
                    (SpriteTableSource::File("ff7/data/battle/exp15.s"), 15),
                    (SpriteTableSource::File("ff7/data/battle/exp16.s"), 16),
                ]),
                EffectBlend::Additive,
            )
        }),
    ];
}

/// Defines the number of even ice triangles that carry explosion sprites.
const ICE_CENTERS: usize = 140;

/// Applies the repeated-sine progress shaping that `shape` selects to `progress` in `0..=1`.
///
/// Each 0x100 of the magnitude adds a quarter-sine pass, the low byte blends
/// the shaped value with the linear one by `(low + 1) / 256`, and a nonpositive
/// shape mirrors the curve.
fn shape(progress: f32, shape: i32) -> f32 {
    let magnitude = shape.abs();
    let mut shaped = if shape <= 0 { 1.0 - progress } else { progress };
    for _ in 0..(magnitude >> 8) {
        shaped = (shaped * FRAC_PI_2).sin();
    }
    if shape <= 0 {
        shaped = 1.0 - shaped;
    }
    let blend = ((magnitude & 0xff) + 1) as f32 / 256.0;
    progress * (1.0 - blend) + shaped * blend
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
fn clip(mesh: usize, samples: Vec<MeshSample>) -> MeshRecipe {
    MeshRecipe {
        mesh: MeshAssetId(mesh),
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Defines frame 0's origin.
const FRAME: EffectAnchor = EffectAnchor::frame(0, Vec3::ZERO);

/// Defines Kujata's position: native effect-local (0, 0, -5000).
const KUJATA_POINT: Vec3 = Vec3::new(0.0, 0.0, 50.0);

/// Defines the first camera program in frame-local Bevy axes.
///
/// Native `(x, y, z)` becomes Bevy `(x, -y, -z)` at scale 0.01.
const CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 334,
    commands: &[
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 100.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 0.0, 20.0))),
        CameraCommand::focus(CameraMotion::Hold(9)),
        CameraCommand::eye(CameraMotion::Hold(9)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 10,
            target: Vec3::new(0.0, 5.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 10,
            target: Vec3::new(0.0, 30.0, 100.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 5.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 30.0, 100.0))),
        CameraCommand::focus(CameraMotion::Hold(30)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 30,
            target: Vec3::new(100.0, 10.0, 50.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 5.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(100.0, 10.0, 50.0))),
        CameraCommand::focus(CameraMotion::Hold(15)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 15,
            target: Vec3::new(80.0, 150.0, -150.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 5.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(80.0, 150.0, -150.0))),
        CameraCommand::focus(CameraMotion::Hold(15)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 15,
            target: Vec3::new(50.0, 150.0, -150.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 5.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(50.0, 150.0, -150.0))),
        CameraCommand::focus(CameraMotion::Hold(20)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 20,
            target: Vec3::new(60.0, 200.0, -150.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 5.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(60.0, 200.0, -150.0))),
        CameraCommand::focus(CameraMotion::Hold(20)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 20,
            target: Vec3::new(-30.0, 80.0, 200.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 5.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-30.0, 80.0, 200.0))),
        CameraCommand::focus(CameraMotion::Hold(15)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 15,
            target: Vec3::new(-50.0, 30.0, 140.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 5.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-50.0, 30.0, 140.0))),
        CameraCommand::focus(CameraMotion::Hold(30)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 30,
            target: Vec3::new(-40.0, 10.0, 130.0),
        }),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 25,
            target: Vec3::new(0.0, 0.0, 50.0),
        }),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 25,
            target: Vec3::new(-20.0, 30.0, -120.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(25)),
        CameraCommand::eye(CameraMotion::Hold(25)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, 50.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-20.0, 30.0, -120.0))),
        CameraCommand::focus(CameraMotion::Hold(15)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 15,
            target: Vec3::new(-40.0, 60.0, -160.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 30.0, 40.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-50.0, 0.0, -50.0))),
        CameraCommand::focus(CameraMotion::Hold(30)),
        CameraCommand::eye(CameraMotion::Hold(30)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-80.0, 50.0, 140.0))),
        CameraCommand::focus(CameraMotion::Hold(45)),
        CameraCommand::eye(CameraMotion::Hold(45)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, 40.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-100.0, 80.0, -120.0))),
        CameraCommand::focus(CameraMotion::Hold(30)),
        CameraCommand::eye(CameraMotion::Hold(30)),
        CameraCommand::End,
    ],
};

/// Defines the second camera program in frame-local Bevy axes.
const WIDE_CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 334,
    commands: &[
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 100.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 0.0, 20.0))),
        CameraCommand::focus(CameraMotion::Hold(9)),
        CameraCommand::eye(CameraMotion::Hold(9)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 10,
            target: Vec3::new(0.0, 5.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 10,
            target: Vec3::new(0.0, 80.0, -120.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 5.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 80.0, -120.0))),
        CameraCommand::focus(CameraMotion::Hold(30)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 30,
            target: Vec3::new(80.0, 40.0, -40.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 5.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(100.0, 40.0, -50.0))),
        CameraCommand::focus(CameraMotion::Hold(15)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 15,
            target: Vec3::new(80.0, 130.0, 200.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 5.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(80.0, 130.0, 200.0))),
        CameraCommand::focus(CameraMotion::Hold(15)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 15,
            target: Vec3::new(50.0, 150.0, 200.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 5.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(50.0, 150.0, 200.0))),
        CameraCommand::focus(CameraMotion::Hold(20)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 20,
            target: Vec3::new(20.0, 50.0, 200.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 5.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(20.0, 50.0, 200.0))),
        CameraCommand::focus(CameraMotion::Hold(20)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 20,
            target: Vec3::new(0.0, 200.0, 200.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 5.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 200.0, 200.0))),
        CameraCommand::focus(CameraMotion::Hold(15)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 15,
            target: Vec3::new(-30.0, 150.0, 150.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 5.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-30.0, 150.0, 150.0))),
        CameraCommand::focus(CameraMotion::Hold(30)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 30,
            target: Vec3::new(-50.0, 50.0, 100.0),
        }),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 25,
            target: Vec3::new(0.0, 0.0, 50.0),
        }),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 25,
            target: Vec3::new(-50.0, 30.0, -150.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(25)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 25,
            target: Vec3::new(-80.0, 30.0, -50.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, 50.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-80.0, 30.0, -50.0))),
        CameraCommand::focus(CameraMotion::Hold(15)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 15,
            target: Vec3::new(-50.0, 30.0, -180.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 30.0, 40.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-80.0, 0.0, 20.0))),
        CameraCommand::focus(CameraMotion::Hold(30)),
        CameraCommand::eye(CameraMotion::Hold(30)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-40.0, 25.0, -110.0))),
        CameraCommand::focus(CameraMotion::Hold(45)),
        CameraCommand::eye(CameraMotion::Hold(45)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, 40.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(100.0, 80.0, -120.0))),
        CameraCommand::focus(CameraMotion::Hold(30)),
        CameraCommand::eye(CameraMotion::Hold(30)),
        CameraCommand::End,
    ],
};

/// Packs a ribbon pattern from four packed U/V corner words.
const fn pattern(a: u16, b: u16, c: u16, d: u16) -> [[u16; 2]; 4] {
    [
        [a & 0xff, a >> 8],
        [b & 0xff, b >> 8],
        [c & 0xff, c >> 8],
        [d & 0xff, d >> 8],
    ]
}

/// Lists the second-row ribbon patterns repeated across the last sixteen frames.
const ROW_TWO: [[[u16; 2]; 4]; 4] = [
    pattern(16384, 16447, 32512, 32575),
    pattern(16448, 16511, 32576, 32639),
    pattern(16512, 16575, 32640, 32703),
    pattern(16576, 16639, 32704, 32767),
];

/// Lists the 32 ribbon UV patterns in record phase order.
const RIBBONS: [[[u16; 2]; 4]; 32] = [
    pattern(0, 63, 16128, 16191),
    pattern(64, 127, 16192, 16255),
    pattern(128, 191, 16256, 16319),
    pattern(192, 255, 16320, 16383),
    pattern(63, 1, 16191, 16129),
    pattern(127, 65, 16255, 16193),
    pattern(191, 129, 16319, 16257),
    pattern(255, 193, 16383, 16321),
    pattern(16128, 16191, 256, 319),
    pattern(16192, 16255, 320, 383),
    pattern(16256, 16319, 384, 447),
    pattern(16320, 16383, 448, 511),
    pattern(16191, 16129, 319, 257),
    pattern(16255, 16193, 383, 321),
    pattern(16319, 16257, 447, 385),
    pattern(16383, 16321, 511, 449),
    ROW_TWO[0],
    ROW_TWO[1],
    ROW_TWO[2],
    ROW_TWO[3],
    ROW_TWO[0],
    ROW_TWO[1],
    ROW_TWO[2],
    ROW_TWO[3],
    ROW_TWO[0],
    ROW_TWO[1],
    ROW_TWO[2],
    ROW_TWO[3],
    ROW_TWO[0],
    ROW_TWO[1],
    ROW_TWO[2],
    ROW_TWO[3],
];

/// Returns the arena tint weight and color for an invocation age.
///
/// Stage fade `0xa00` rises over five updates and falls over
/// ten from age 230. Each color change blends by `819 / 4096` per update.
fn tint(age: u32) -> (f32, Vec3) {
    let rise = ((age + 1) as f32 / 5.0).min(1.0);
    let fall = (1.0 - age.saturating_sub(229) as f32 / 10.0).max(0.0);
    // Raw stage RGB bytes convert to normalized color by 1 / 255.
    let colors = [
        (0, Vec3::new(64.0, 64.0, 0.0)),
        (65, Vec3::new(0.0, 48.0, 128.0)),
        (120, Vec3::new(128.0, 0.0, 0.0)),
        (165, Vec3::ZERO),
    ];
    let mut color = colors[0].1;
    for (start, target) in colors.iter().skip(1) {
        if let Some(step) = age.checked_sub(*start) {
            let amount = ((step + 1) as f32 * 819.0 / 4096.0).min(1.0);
            color = color.lerp(*target, amount);
        }
    }
    (color::stage_weight(0xa00) * rise.min(fall), color / 255.0)
}

impl EffectBehavior for Kujata {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            self.wide = context.random.random_bool(0.5);
        }
        let mut effect = context.branch(None, 0);
        if age < 240 {
            let (weight, color) = tint(age);
            effect.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(vec![weight]),
                    color,
                },
                target: ArenaTarget::Mix,
            })?;
        }
        match age {
            0 => {
                effect.start(EffectOperation::CaptureFrame(FrameRecipe::along_z(
                    0,
                    EffectAnchor::INVOCATION,
                    EffectAnchor::source(PointSelection::Index(0)),
                    0.0,
                )))?;
                let camera = if self.wide { WIDE_CAMERA } else { CAMERA };
                effect.start(EffectOperation::WordCamera(camera.load()?))?;
                if let Some(updates) = NonZeroU8::new(7) {
                    effect.start(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                        updates,
                    }))?;
                }
            }
            10 => {
                for sound in [623, 624, 625] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
            }
            12 => {
                if let Some(updates) = NonZeroU8::new(10) {
                    effect.start(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                        updates,
                    }))?;
                }
            }
            // The split samples the graph after its last update, before it retires at 50.
            ice::SPLIT_AGE => {
                for (mesh, texture, layer) in [
                    (ICE_PATTERN, MeshTexture::Source, &ice::GRAPH_PATTERN),
                    (ICE, MeshTexture::Image(TextureAssetId(0)), &ice::GRAPH_MESH),
                    (ICE, MeshTexture::Source, &ice::CRYSTAL),
                    (
                        ICE_PATTERN,
                        MeshTexture::Image(ICE_IMAGE),
                        &ice::CRYSTAL_PATTERN,
                    ),
                ] {
                    effect.start(EffectOperation::Fragments(crystal(mesh, texture, layer)))?;
                }
            }
            90 => {
                for sound in [626, 627, 628] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
            }
            95 => effect.start(EffectOperation::Mesh(clip(
                FLASH,
                (0..10)
                    .map(|age| {
                        // Native Q12 scale `0x800 + (age * 4096 / 5) * 0x5800 >> 12` holds 0x6000 from age 5.
                        let (scale, opacity) = if age < 5 {
                            (0.5 + age as f32 / 5.0 * 5.5, 1.0)
                        } else {
                            (6.0, 1.0 - (age - 5) as f32 / 5.0)
                        };
                        pose(
                            world_vec(Vec3::new(0.0, -1000.0, 0.0)),
                            Quat::IDENTITY,
                            Vec3::splat(scale),
                            opacity,
                        )
                    })
                    .collect(),
            )))?,
            135 => effect.start(EffectOperation::Mesh(clip(
                FIRE_1,
                (0..40)
                    .map(|age| {
                        let age = age as f32;
                        // Native scale grows to 0x1200 over ten ticks; yaw adds 0x50 per tick.
                        let scale = 1.125 * (age / 10.0).min(1.0);
                        let opacity = if age < 10.0 {
                            age / 10.0
                        } else if age < 30.0 {
                            1.0
                        } else {
                            1.0 - (age - 30.0) / 10.0
                        };
                        pose(
                            Vec3::ZERO,
                            euler_yxz(Vec3::new(0.0, age * 80.0, 0.0)),
                            Vec3::splat(scale),
                            opacity,
                        )
                    })
                    .collect(),
            )))?,
            180 => {
                for sound in [629, 630, 631] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
            }
            215 => {
                for (mesh, spin, half) in [
                    (BOMB, 64.0, false),
                    (BOMB, -64.0, true),
                    (SONIC, 0.0, false),
                ] {
                    effect.start(EffectOperation::Mesh(clip(mesh, bomb(spin, half))))?;
                }
            }
            229 => effect.start(EffectOperation::Model(ModelRecipe {
                asset: ModelAssetId(0),
                slot: ModelSlot(0),
                ticks: 104,
                anchor: EffectAnchor::frame(0, KUJATA_POINT),
                // Native auxiliary scale 0x0d00 converts to 0.8125.
                transform: Transform {
                    rotation: Quat::from_xyzw(0.0, 1.0, 0.0, 0.0),
                    scale: Vec3::splat(0.8125),
                    ..Transform::IDENTITY
                },
                ..ModelRecipe::DEFAULT
            }))?,
            WAVE_AGE => {
                // The fixed capture rows (0x400, 0, 0), (0, 0, -0x400) and (0, 0x400, 0)
                // with translation (0, -1250, 12288) look down on native Z -5000. The
                // 256-pixel image uses the focal length 0x200: fov `2 * atan(128 / 512)`.
                effect.start(EffectOperation::CaptureImage(CaptureRecipe {
                    slot: CaptureSlot(0),
                    view: CaptureView::Native {
                        anchor: FRAME,
                        matrix: Mat3::from_cols(
                            Vec3::new(0.25, 0.0, 0.0),
                            Vec3::new(0.0, 0.0, 0.25),
                            Vec3::new(0.0, -0.25, 0.0),
                        ),
                        translation: Vec3::new(0.0, -1250.0, 12288.0),
                        fov: 2.0 * (128.0_f32 / 512.0).atan(),
                    },
                    subject: CaptureSubject::Arena(0),
                    // The request's color-key flag keeps the area the arena
                    // does not cover transparent on the receiver.
                    key: true,
                    size: UVec2::splat(256),
                    // The cap outlasts the return at 335 and the visual tails after it;
                    // visual drainage frees the image earlier.
                    ticks: 200,
                }))?;
                // Every enemy takes the ring height under it for 74 ticks, then its
                // birth height returns. The placement weight -1 cancels the birth height.
                effect.start(EffectOperation::StageActors(StageRecipe {
                    selection: StageSelection::Group(ActorGroup::Enemies),
                    coincident: StageCoincident::Exclude,
                    anchor: EffectAnchor::frame(0, KUJATA_POINT),
                    origin: StageOrigin::Birth,
                    rotation: Quat::IDENTITY,
                    hinge: StageHinge::DEFAULT,
                    follow: StageFollow::Off,
                    phases: Cow::Owned(vec![StagePhase {
                        ticks: WAVE_AGES - 1,
                        level: StageLevel {
                            placement: ScalarCurve {
                                start: -1.0,
                                linear: 0.0,
                                quadratic: 0.0,
                            },
                            relief: Some(StageRelief::Rings {
                                spacing: WAVE_SPACING,
                                rings: WAVE_RINGS,
                                height: wave_height,
                            }),
                            ..StageLevel::NONE
                        },
                        ..StagePhase::HOLD
                    }]),
                }))?;
            }
            // Receiver ages 13..=74 draw ring height pose `age`.
            273 => effect.start(EffectOperation::Mesh(MeshRecipe {
                texture: MeshTexture::Capture(CaptureSlot(0)),
                ..clip(
                    WAVE,
                    (WAVE_DRAW..WAVE_AGES)
                        .map(|age| MeshSample {
                            shape: f32::from(age),
                            ..MeshSample::IDENTITY
                        })
                        .collect(),
                )
            }))?,
            268 => {
                for sound in [632, 633, 634] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
                // Native scene Y amplitude 120 holds 20 ticks, then decays over ten; the
                // camera moves the other way, so the first frame lowers it by 1.2.
                effect.start(EffectOperation::Camera(
                    ShakeRecipe {
                        ticks: 20,
                        axis: Vec3::Y,
                        amplitude: ScalarCurve {
                            start: 1.2,
                            linear: 0.0,
                            quadratic: 0.0,
                        },
                    }
                    .sample()?,
                ))?;
            }
            288 => effect.start(EffectOperation::Camera(
                ShakeRecipe {
                    ticks: 10,
                    axis: Vec3::Y,
                    amplitude: ScalarCurve {
                        start: 1.2,
                        linear: -0.12,
                        quadratic: 0.0,
                    },
                }
                .sample()?,
            ))?,
            333 => effect.start(EffectOperation::RemoveModel(ModelSlot(0)))?,
            _ => {}
        }
        // Each branch marks its tenth segment in the graph pass of its fifth
        // frame. Branches start two per frame from age 5 and grow two segments
        // per frame, so branch `n` births a tip sprite at age `10 + n / 2` and
        // every third graph pass after it while the graph draws.
        for root in 0..10_u32 {
            let first = 10 + root / 2;
            if age < first || age >= 50 || !(age - first).is_multiple_of(3) {
                continue;
            }
            let slot = AnchorSlot(TIP_PATHS + root as usize);
            // Native Q12 scale `(rand & 0xfff) + 0x6000`.
            let scale = Q12(context.random.random_range(0..0x1000) + 0x6000).to_f32();
            let mut branch = context.branch(None, root);
            branch.start(EffectOperation::CaptureLightning {
                slot,
                branch: root as usize,
                ticks: TIP_TICKS,
            })?;
            branch.start(EffectOperation::Sprite(SpriteRecipe {
                assets: SpriteChoice::Fixed(SpriteAssetId(TIP)),
                palettes: SpriteChoice::Fixed(TIP_PALETTE),
                // Native sight-ray displacement -1000 converts to 10 world units toward the camera.
                anchor: EffectAnchor {
                    source: AnchorSource::Path(slot),
                    radial: AnchorRadial::Fixed { distance: -10.0 },
                    ..EffectAnchor::default()
                },
                scale: SpriteScale::uniform(scale),
                ..SpriteRecipe::DEFAULT
            }))?;
        }
        // The graph starts ten branches, two per frame, and draws until age 49.
        if age == 5 {
            context
                .branch(None, 0)
                .start(EffectOperation::Lightning(LightningRecipe {
                    frame: FrameSlot(0),
                    texture: Some(TextureAssetId(0)),
                    uv: TextureFrames::Quads(&RIBBONS),
                    blend: EffectBlend::Additive,
                    depth: ModelDepth::Automatic,
                }))?;
        }
        // A short flash on each even emitter age, main ages 15..=75, at camera-space depth 512.
        if (15..=75).contains(&age) && age % 2 == 1 {
            let x = context.random.random_range(-200..200) as f32 * BATTLE_SCALE;
            let y = context.random.random_range(-200..200) as f32 * BATTLE_SCALE;
            let scale = Q12(context.random.random_range(32..128)).to_f32();
            context
                .branch(None, (age - 15) / 2)
                .start(EffectOperation::Mesh(MeshRecipe {
                    motion: Some(MeshMotion::Eye),
                    ..clip(
                        FLASH,
                        vec![
                            pose(Vec3::new(x, -y, -5.12), Quat::IDENTITY, Vec3::ZERO, 1.0),
                            pose(
                                Vec3::new(x, -y, -5.12),
                                Quat::IDENTITY,
                                Vec3::splat(scale),
                                1.0,
                            ),
                            pose(
                                Vec3::new(x, -y, -5.12),
                                Quat::IDENTITY,
                                Vec3::splat(scale),
                                0.5,
                            ),
                        ],
                    )
                }))?;
        }
        // Three light lines per tick for five ticks.
        if let Some(line) = age.checked_sub(90).filter(|line| *line < 5) {
            for index in 0..3 {
                let pitch = ((context.random.random_range(0..0x400)) + 0x100) as f32;
                let yaw = context.random.random_range(0..0x1000) as f32;
                let rotation = euler_yxz(Vec3::new(pitch, yaw, 0.0));
                let samples = (0..6)
                    .map(|age| {
                        // Q12 X scale `((age << 12) / 3) * 4` through age 2, then
                        // `0x4000`; the fade `((age - 3) << 12) / 3` starts at age 3.
                        let width = if age < 3 {
                            Q12(Q12::ratio(age, 3).0 * 4).to_f32()
                        } else {
                            4.0
                        };
                        let opacity = 1.0 - Q12::ratio((age - 3).max(0), 3).to_f32();
                        pose(
                            world_vec(Vec3::new(0.0, -1000.0, 0.0)),
                            rotation,
                            Vec3::new(width, 4.0, 4.0),
                            opacity,
                        )
                    })
                    .collect();
                context
                    .branch(None, line * 3 + index)
                    .start(EffectOperation::Mesh(clip(LINE_1, samples)))?;
            }
        }
        // While the crystal shatters, its fade `2q - 0x1000` draws an explosion at
        // every even triangle with Q12 scale `2 * fade`, q = (age - 100) * 0x1000 / 20.
        if let Some(shatter) = age.checked_sub(100).filter(|shatter| *shatter < 20) {
            let progress = Q12::ratio(shatter as i32, 20).0;
            let fade = (2 * progress - 0x1000).max(0);
            let factor = shape(Q12(progress).to_f32(), 0x2ff);
            if fade > 0 {
                for (index, face) in data::ICE_FACES.iter().enumerate() {
                    let [x, y, z, nx, ny, nz] = face.map(f32::from);
                    let point =
                        world_vec(Vec3::new(x + nx * factor, y + ny * factor, z + nz * factor));
                    context
                        .branch(None, shatter * ICE_CENTERS as u32 + index as u32)
                        .start(EffectOperation::ParticleBurst(ParticleRecipe {
                            continuity: Some(ContinuityKey(SHATTER_KEY + index as u16)),
                            ..explosion(
                                EffectAnchor::frame(0, point),
                                2.0 * Q12(fade).to_f32(),
                                true,
                            )
                        }))?;
                }
            }
        }
        // Explosions start at the even ice faces moved out along their normals
        // and collapse to frame 0 over 25 ticks: `(center + normal) * factor`.
        if let Some(burst) = age.checked_sub(120).filter(|burst| *burst < 25) {
            let factor = 1.0 - shape(burst as f32 / 25.0, -0x180);
            for (index, face) in data::ICE_FACES.iter().enumerate() {
                let [x, y, z, nx, ny, nz] = face.map(f32::from);
                let point = world_vec(Vec3::new(x + nx, y + ny, z + nz) * factor);
                context
                    .branch(None, burst * ICE_CENTERS as u32 + index as u32)
                    .start(EffectOperation::ParticleBurst(ParticleRecipe {
                        continuity: Some(ContinuityKey(BURST_KEY + index as u16)),
                        ..explosion(EffectAnchor::frame(0, point), 2.0, true)
                    }))?;
            }
        }
        // Fire rings on even ages 135..163 and flashes beside them.
        for ring in births(age, 135, 15, 2) {
            let angle = context.random.random_range(0..4096) as f32 * Angle::RADIANS_PER_UNIT;
            let radius = (context.random.random_range(0..500) + 1000) as f32 * BATTLE_SCALE;
            let position = Vec3::new(radius * angle.cos(), 0.0, radius * angle.sin());
            let samples = (0..15)
                .map(|age| {
                    let age = age as f32;
                    let grown = age / 14.0;
                    let opacity = if age < 5.0 {
                        age / 5.0
                    } else if age < 10.0 {
                        1.0
                    } else {
                        1.0 - (age - 10.0) / 5.0
                    };
                    // Native X/Z scale grows toward 0x2000 and Y toward 0x1800.
                    pose(
                        position,
                        euler_yxz(Vec3::new(0.0, age * 80.0, 0.0)),
                        Vec3::new(2.0 * grown, 1.5 * grown, 2.0 * grown),
                        opacity,
                    )
                })
                .collect();
            context
                .branch(None, ring)
                .start(EffectOperation::Mesh(clip(FIRE_2, samples)))?;
            let angle = context.random.random_range(0..4096) as f32 * Angle::RADIANS_PER_UNIT;
            let radius = (context.random.random_range(0..1000) + 500) as f32 * BATTLE_SCALE;
            let height = context.random.random_range(0..1000) as f32 * BATTLE_SCALE;
            let scale = Q12(context.random.random_range(0..0xe00) + 0x200).to_f32();
            let position = Vec3::new(radius * angle.cos(), height, radius * angle.sin());
            let samples = (0..6)
                .map(|age| {
                    let grown = scale * ((age + 1) as f32 / 2.0).min(1.0);
                    let opacity = 1.0 - (age as f32 - 1.0).max(0.0) / 4.0;
                    pose(position, Quat::IDENTITY, Vec3::splat(grown), opacity)
                })
                .collect();
            context
                .branch(None, ring)
                .start(EffectOperation::Mesh(clip(FLASH, samples)))?;
        }
        // Ten explosion sources start one per tick and bounce toward Kujata.
        if (165..175).contains(&age) {
            let angle = context.random.random_range(0..0x1000);
            let heights = [(); 3].map(|_| context.random.random_range(0..1000) + 2000);
            self.bounces.push(bounce(angle, &heights));
        }
        for (index, path) in self.bounces.iter().enumerate() {
            let Some(position) = (age as usize)
                .checked_sub(165 + index)
                .and_then(|step| path.get(step))
            else {
                continue;
            };
            let mut body = context.branch(None, age * 10 + index as u32);
            // The source draws EXP1 at Q12 scale 0x2800; each update also leaves a rising trail.
            body.start(EffectOperation::ParticleBurst(ParticleRecipe {
                continuity: Some(ContinuityKey(BOUNCE_KEY + index as u16)),
                ..explosion(EffectAnchor::frame(0, *position), 2.5, true)
            }))?;
            body.start(EffectOperation::ParticleBurst(explosion(
                EffectAnchor::frame(0, *position),
                2.5,
                false,
            )))?;
        }
        // Twenty lines grow outward with the bomb.
        if let Some(line) = age.checked_sub(215).filter(|line| *line < 20) {
            let yaw = context.random.random_range(0..4096) as f32;
            let samples = (0..8u32)
                .map(|step| {
                    // Native radius 0x111c scales with the bomb, then shifts to Kujata.
                    let reach = 0x111c as f32 * BATTLE_SCALE * bomb_scale(line + step);
                    let direction = euler_yxz(Vec3::new(0.0, yaw, 0.0)) * Vec3::NEG_Z;
                    // Q12 X scale `((step << 12) / 3) * 2` through step 2, then
                    // `0x2000`; the fade `((step - 3) << 12) / 5` starts at step 3.
                    let width = if step < 3 {
                        Q12(Q12::ratio(step as i32, 3).0 * 2).to_f32()
                    } else {
                        2.0
                    };
                    let opacity = 1.0 - Q12::ratio(step.saturating_sub(3) as i32, 5).to_f32();
                    pose(
                        KUJATA_POINT + direction * reach,
                        euler_yxz(Vec3::new(-256.0, yaw, 0.0)),
                        Vec3::new(width, 2.0, 2.0),
                        opacity,
                    )
                })
                .collect();
            context
                .branch(None, line)
                .start(EffectOperation::Mesh(clip(LINE_2, samples)))?;
        }
        if age == 305 {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= 335))
    }
}

/// Builds an ice crystal layer that splits the crystal at frame 0 and receives the lightning endpoints.
fn crystal(mesh: usize, texture: MeshTexture, layer: &'static ice::IceLayer) -> FragmentRecipe {
    let mut recipe = FragmentRecipe::new(mesh, ice::ICE_TICKS);
    recipe.texture = texture;
    recipe.snapshot = FragmentSnapshot::Geometry {
        anchor: FRAME,
        offset: Vec3::ZERO,
        shape: 0.0,
    };
    recipe.motion.path = Some(layer);
    recipe.release.mode = FragmentFade::Constant;
    recipe.sources = Some(FragmentSources::Lightning);
    recipe
}

/// Returns the shared bomb scale at bomb age `age`: `shape(age / 30, 0x2ff) * 0x1400`.
fn bomb_scale(age: u32) -> f32 {
    shape((age as f32 / 30.0).min(1.0), 0x2ff) * 1.25
}

/// Builds a bomb or sonic ring clip at Kujata's position over 30 ticks.
///
/// `spin` is the native yaw step per tick; `half` selects the second bomb's
/// fade `fade / 2 + 0x800`. Fade rises over ages 20..29.
fn bomb(spin: f32, half: bool) -> Vec<MeshSample> {
    (0..30u32)
        .map(|age| {
            let fade = (age as f32 - 19.0).max(0.0) / 10.0;
            let fade = if half { fade / 2.0 + 0.5 } else { fade };
            pose(
                KUJATA_POINT,
                euler_yxz(Vec3::new(0.0, spin * age as f32, 0.0)),
                Vec3::splat(bomb_scale(age)),
                1.0 - fade,
            )
        })
        .collect()
}

/// Continuity keys of the shatter explosions, one per ice face.
const SHATTER_KEY: u16 = 0;
/// Continuity keys of the collapsing explosions, one per ice face.
const BURST_KEY: u16 = 0x100;
/// Continuity keys of the bounce sources.
const BOUNCE_KEY: u16 = 0x200;

/// Builds an explosion sprite at `anchor` with dimensionless scale `scale`.
///
/// `still` draws the first explosion group for one tick; otherwise the sprite
/// plays all 16 groups while rising by native 50 per update.
fn explosion(anchor: EffectAnchor, scale: f32, still: bool) -> ParticleRecipe {
    ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(SpriteAssetId(EXPLOSION)),
            palettes: SpriteChoice::Fixed(1),
            playback: if still {
                SpritePlayback::Hold {
                    frame: SpriteChoice::Fixed(0),
                    ticks: 1,
                }
            } else {
                SpritePlayback::Bank
            },
            anchor,
            scale: SpriteScale::uniform(scale),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            // Native Y -50 per update converts to 0.5 * 30 upward.
            velocity: VectorSpread::Fixed {
                value: if still {
                    Vec3::ZERO
                } else {
                    Vec3::new(0.0, 15.0, 0.0)
                },
            },
        },
        ..ParticleRecipe::DEFAULT
    }
}

/// Builds the 36-tick path of an explosion source in frame-local Bevy units.
///
/// The source starts at the frame origin with the Q12 direction
/// `(sin a, 0, cos a)`. Each 12-tick jump `c` first blends the direction
/// toward the Q12 unit vector to Kujata at native `(0, 0, -5000)` by
/// `w = c * 0x1000 / 2`, without normalizing, and sets the per-tick speed
/// `(((d * (0x2000 - w)) >> 12) * (0x1000 / (3 - c)) / 10) >> 12` for the
/// remaining native distance `d`. Ticks 0..9 of a jump move X and Z by
/// `(direction * speed) >> 12` and set Y to `(-height * sin(phase * 0x1000 / 20)) >> 12`;
/// ticks 10 and 11 set Y to zero. The source draws after each move. Native
/// `(x, y, z)` converts to Bevy `(x, -y, -z) * 0.01`.
fn bounce(angle: i32, heights: &[i32; 3]) -> Vec<Vec3> {
    let mut position = IVec3::ZERO;
    let mut direction = IVec3::new(
        TRIG.sin(Angle(angle)).0,
        0,
        TRIG.sin(Angle(angle + 0x400)).0,
    );
    let mut path = Vec::with_capacity(36);
    for (jump, height) in heights.iter().enumerate() {
        let jump = jump as i32;
        let weight = Q12::ratio(jump, 2).0;
        let toward = Vec3::new(-position.x as f32, 0.0, (-5000 - position.z) as f32);
        let distance = toward.length();
        // Components truncate toward zero; a zero vector keeps a zero unit.
        let unit = if distance > 0.0 {
            (toward * 4096.0 / distance).as_ivec3()
        } else {
            IVec3::ZERO
        };
        direction = Q12(weight).lerp_ivec3(direction, unit);
        let speed =
            Q12(Q12(0x2000 - weight).mul(distance as i32) * (0x1000 / (3 - jump)) / 10).floor();
        for phase in 0..12 {
            if phase < 10 {
                position.x += Q12(direction.x).mul(speed);
                position.y = TRIG.sin(Angle(Q12::ratio(phase, 20).0)).mul(-height);
                position.z += Q12(direction.z).mul(speed);
            } else {
                position.y = 0;
            }
            path.push(world_vec(Vec3::new(
                position.x as f32,
                position.y as f32,
                position.z as f32,
            )));
        }
    }
    path
}
