//! Defines Ramuh's rising rock, lightning bolts, burst and target sparks.
//!
//! [`Ramuh`] darkens the arena, strikes lightning on a rock that rises from
//! frame 0 while rocks and smoke fly off it, shows the summon model on the rock
//! top, then bursts lightning at the model's staff and sparks on each target.
//! Runtime controllers own the model, meshes, sprites and the arena fade.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Captures frame 0; picks a camera variant; darkens the arena. |
//! | 4 | Strikes the first bolt on the rock anchor for 15 ticks. |
//! | 4, 8, 12, 16 | Starts an eight-tick `SEFFECT3` spark near the bolt anchor. |
//! | 24..=180 | Strikes a three-tick bolt each tick, its axis tilted by random native X and Z angles; every fourth tick also starts a `SEFFECT3` spark. |
//! | 34 | Raises the rock through three poses until 88; rocks and smoke fly off; the camera shakes until 103. |
//! | 103 | Raises the white overlay; it fades from 104 over ten ticks. |
//! | 104 | Shows Ramuh on the rock top. |
//! | 154 | The bolts move to model point 45. |
//! | 184 | Bursts lightning and a glowing disk at the staff. |
//! | 194 | Turns eight lightning arms around the staff through 238; each grows over two ticks and carries a `SEFFECT3` quad at its tip. |
//! | 209 | Removes Ramuh's model; shakes the recipients along world X through 238. |
//! | 239 | Sparks on each recipient and reveals it. |
//! | 259 | Returns; the arena fade clears over four ticks. |
//!
//! The `SEFFECT3` sparks keep their birth X/Z and follow the bolt anchor's
//! height on every tick. The burst table's renderer multiplies the sprite
//! geometry by 32 instead of 8, so the burst uses four times the sprite scale
//! of the ordinary tables. Each rock morph step adds the truncated delta
//! `trunc((target - start) / 15)`, so a pose can stop short of its target.
//! The `JO_C04` viewport sprites of ages 194..238 have no texture and draw
//! nothing, so the definition does not start them.
//!
//! # Differences
//!
//! - The recipient and camera shakes hold while the battle pauses. The
//!   original keeps adding the shake offset on paused updates, so repeated
//!   pauses accumulate displacement (quirk: pause-dependent accumulation).

mod data;

use super::{heading, Summon};
use crate::native::world_float;
use lifestream_battle::authoring::{color, BATTLE_RATE};
use lifestream_fixed::Q12;

use lifestream_battle::authoring::asset::{palette_row, EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{angular_rate, euler_yxz};
use lifestream_battle::authoring::{
    asset::{
        AnnulusSource, AtlasSource, AtlasVariant, EffectAsset, LmdGeometry, LmdSource, MeshSource,
        ModelSource, ShapeSource, SpriteFrames, SpriteSource, SpriteTableSource, SpriteTextures,
    },
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorRadial, AnchorSlot, ArenaFadeRecipe, ArenaTarget, BasisFrame, CameraCommand,
        CameraMotion, CameraProgramSource, ContinuityKey, EffectAnchor, EffectOperation,
        FrameRecipe, FrameSlot, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample,
        ModelAssetId, ModelRecipe, ModelSlot, OverlayRamp, ParticleDistribution,
        ParticleIntegrator, ParticleRecipe, PointSelection, RadialSample, ScalarCurve, ShakeRecipe,
        SoundRecipe, SoundVoice, SpriteAngle, SpriteAssetId, SpriteBasis, SpriteChoice,
        SpriteColor, SpriteOrientation, SpritePlayback, SpriteRecipe, SpriteSample, SpriteScale,
        SpriteTrack, StageCoincident, StageFollow, StageHinge, StageOrigin, StagePhase,
        StageRecipe, StageSelection, TrackPlane, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use crate::sprite_euler;

use anyhow::Result;
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::{
    borrow::Cow,
    f32::consts::{PI, TAU},
    num::NonZeroU8,
    sync::Arc,
};

/// Builds the recipient X shake over ages 209..238.
///
/// Each update subtracts native 50 from the recipients' world X on even shake
/// ages and adds it back on odd ages, so X alternates between `x - 50` and `x`.
/// Native X converts to Bevy world X at 0.01. The restore at age 239 ends the
/// lease.
fn target_shake() -> StageRecipe {
    StageRecipe {
        selection: StageSelection::Recipients,
        coincident: StageCoincident::Exclude,
        follow: StageFollow::Off,
        anchor: EffectAnchor::INVOCATION,
        origin: StageOrigin::Birth,
        rotation: Quat::IDENTITY,
        hinge: StageHinge {
            axis: Vec3::Y,
            slide_axis: Vec3::X,
            ..StageHinge::DEFAULT
        },
        phases: Cow::Owned(
            (0..30)
                .map(|age| StagePhase {
                    ticks: 1,
                    angle: ScalarCurve::ZERO,
                    slide: ScalarCurve {
                        start: if age % 2 == 0 { -0.5 } else { 0.0 },
                        linear: 0.0,
                        quadratic: 0.0,
                    },
                    ..StagePhase::HOLD
                })
                .collect(),
        ),
    }
}

/// Declares Ramuh's action entry, framed between the invocation and the source actor.
pub(crate) static RAMUH: EffectScript = EffectScript {
    name: "ramuh",
    assets: Ramuh::ASSETS,
    entries: &EffectScriptEntry::start(&ACTION),
};

/// Supplies Ramuh's behavior template.
static ACTION: Summon<Ramuh> = Summon::new(Ramuh {
    wide: false,
    heading: 1.0,
    sparks: [None, None],
    arms: [IVec2::ZERO; 8],
    pending: Vec::new(),
});

/// Plays Ramuh's rock rise, lightning bolts, staff burst and target sparks.
///
/// Frame 0 projects the invocation onto the world Z axis, faces along the signed
/// world Z direction toward source actor 0 and moves 50 world units along that
/// heading. Every placement uses that frame.
#[derive(Clone)]
pub(crate) struct Ramuh {
    /// Invocation-owned camera variant drawn at age 0; set selects the second program.
    pub wide: bool,
    /// Invocation-owned world Z sign of frame forward, sampled at age 0 through [`heading`].
    pub heading: f32,
    /// Invocation-owned `SEFFECT3` sparks by birth age parity of four: birth age and world X/Z jitter in Bevy units.
    ///
    /// Births are four ticks apart and last eight ticks, so at most two sparks live.
    pub sparks: [Option<(u32, Vec3)>; 2],
    /// Invocation-owned lightning arm angles from age 194: native X and Y angles at `0x1000` per turn.
    pub arms: [IVec2; 8],
    /// Invocation-owned additive `STONE_1` clips waiting for their start age, with their branch ordinal.
    pub pending: Vec<(u32, u32, MeshRecipe)>,
}

/// Identifies the rock mesh faces that use palette row 0.
const ROCK_A: usize = 0;
/// Identifies the rock mesh faces that use palette row 4.
const ROCK_B: usize = 1;
/// Identifies the opaque `STONE_1` debris mesh.
const STONE: usize = 2;
/// Identifies the glowing disk.
const DISK: usize = 3;
/// Identifies the additive `STONE_1` debris mesh that a piece switches to while it fades.
const STONE_FADE: usize = 4;
/// Defines the debris ticks drawn with the opaque mesh.
const STONE_SOLID: usize = 8;
/// Defines the debris lifetime in ticks.
const STONE_TICKS: usize = 12;

/// Identifies the bolt sprite bank.
const BOLT: usize = 0;
/// Identifies the `HOUDEN_2` burst and spark bank.
const SPARK: usize = 1;
/// Identifies the `SMOKE_1` smoke bank.
const SMOKE: usize = 2;
/// Identifies the eight-frame lightning arm bank.
const ARM: usize = 3;

/// Identifies the `SEFFECT3` quad atlas of the sparks and arm tips.
const HOST: usize = 4;

/// Defines the lightning arms' lifetime in battle frames.
const ARM_TICKS: u16 = 45;

/// Selects the `SEFFECT3` palette row.
const HOST_PALETTE: u8 = palette_row(0x7d07);

/// Defines a `SEFFECT3` spark's lifetime in battle frames.
const SPARK_TICKS: u32 = 8;

/// Identifies the first of the two anchor slots that keep the live sparks' birth X/Z.
const SPARK_SLOT: usize = 0;
/// Identifies the anchor slot that keeps the bolt anchor's height on the current tick.
const HEIGHT_SLOT: usize = 2;
/// Identifies the anchor slot that keeps the staff position at age 194 for the arm tips.
const ARM_SLOT: usize = 3;

/// Lists the lightning arm colors per arm age.
///
/// Ages 40..44 use the signed byte `-128 + (age - 40) * -128 / 5`, which wraps
/// to the raw grays 128, 103, 77, 52 and 26; raw 128 is the full texture color.
static ARM_COLORS: [Vec4; ARM_TICKS as usize] = {
    let mut colors = [Vec4::ONE; ARM_TICKS as usize];
    let fades = [128, 103, 77, 52, 26];
    let mut age = 0;
    while age < fades.len() {
        let gray = color::modulation(fades[age]);
        colors[40 + age] = Vec4::new(gray, gray, gray, 1.0);
        age += 1;
    }
    colors
};

/// Lists the `SEFFECT3` frames: U advances by 32 texels per spark age; the arm tips use frame 0.
static HOST_VARIANTS: [AtlasVariant; 1] = [AtlasVariant {
    asset: SpriteAssetId(HOST),
    frames: &[
        [0, 0],
        [32, 0],
        [64, 0],
        [96, 0],
        [128, 0],
        [160, 0],
        [192, 0],
        [224, 0],
    ],
}];

impl Ramuh {
    /// Declares the summon model, rock and debris meshes, disk and sprite banks.
    pub(crate) const ASSETS: &'static [EffectAsset] = &[
        EffectAsset::Model(ModelSource {
            asset: ModelAssetId(0),
            prefix: "ff7/data/battle/lamdat",
        }),
        // Packed palettes 0x7888 and 0x7988 select ROCK rows 0 and 4 from its palette origin 482.
        EffectAsset::Lmd(LmdSource {
            asset: MeshAssetId(ROCK_A),
            mesh: LmdGeometry::Table(&data::ROCK_A),
            uv_size: None,
            held_quads: 0,
            texture: Some("ff7/data/battle/rock.tex"),
            shape: Some(ShapeSource::Cycle(&ROCK_SHAPES)),
            scale: 1.0,
            blend: EffectBlend::Opaque,
            depth: ModelDepth::Automatic,
            palette: 0,
        }),
        EffectAsset::Lmd(LmdSource {
            asset: MeshAssetId(ROCK_B),
            mesh: LmdGeometry::Table(&data::ROCK_B),
            uv_size: None,
            held_quads: 0,
            texture: Some("ff7/data/battle/rock.tex"),
            shape: Some(ShapeSource::Cycle(&ROCK_SHAPES)),
            scale: 1.0,
            blend: EffectBlend::Opaque,
            depth: ModelDepth::Automatic,
            palette: 4,
        }),
        // Descriptor parameter 0x19 selects the mesh multiplier. Descriptor 2 draws the
        // debris opaque and descriptor 3 additively.
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            texture_directory: Some("ff7/data/battle"),
            ..MeshSource::new(
                STONE,
                "ff7/data/battle/summon/lamu/stone_1.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 25.0,
            texture_directory: Some("ff7/data/battle"),
            ..MeshSource::new(
                STONE_FADE,
                "ff7/data/battle/summon/lamu/stone_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        // Native radius 1600 converts to 16; packed color 0x3200ffff is yellow at the center.
        EffectAsset::Annulus(AnnulusSource {
            asset: MeshAssetId(DISK),
            radii: Vec2::new(0.0, 16.0),
            segments: 16,
            inner: Vec4::new(1.0, 1.0, 0.0, 1.0),
            outer: Vec4::new(0.0, 0.0, 0.0, 1.0),
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
        }),
        EffectAsset::Sprite(SpriteSource::table(
            BOLT,
            &data::BOLT,
            SpriteTextures::Single("ff7/data/battle/lamu00.tex"),
            SpriteFrames::Range { start: 0, end: 4 },
            EffectBlend::Additive,
        )),
        EffectAsset::Sprite(SpriteSource {
            palette: palette_row(0x7848),
            ..SpriteSource::new(
                SPARK,
                "ff7/data/battle/houden_2.s",
                SpriteTextures::Single("ff7/data/battle/lamu00.tex"),
                SpriteFrames::Range { start: 0, end: 11 },
                EffectBlend::Additive,
            )
        }),
        EffectAsset::Sprite(SpriteSource {
            palette: palette_row(0x7908),
            ..SpriteSource::new(
                SMOKE,
                "ff7/data/battle/summon/lamu/smoke_1.s",
                SpriteTextures::Single("ff7/data/battle/lamu01.tex"),
                SpriteFrames::Range { start: 0, end: 8 },
                EffectBlend::Additive,
            )
        }),
        // Packed palettes 0x78c8 and 0x7948 select rows 3 and 5.
        EffectAsset::Sprite(SpriteSource {
            palette: 3,
            ..SpriteSource::table(
                ARM,
                &data::ARM_A,
                SpriteTextures::Pages(&[
                    (46, "ff7/data/battle/lamu02.tex"),
                    (47, "ff7/data/battle/lamu03.tex"),
                ]),
                SpriteFrames::Appended(&ARM_TABLES),
                EffectBlend::Additive,
            )
        }),
        EffectAsset::Atlas(AtlasSource {
            texture: "ff7/data/battle/seffect3.tex",
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            // Native corner (-16, -16) and extent 31 multiply by 8 * 0.01; Bevy Y points up.
            origin: Vec2::new(-1.28, 1.28),
            size: Vec2::splat(2.48),
            uv_size: Vec2::new(30.0, 30.0),
            variants: &HOST_VARIANTS,
            palettes: &[HOST_PALETTE],
        }),
    ];
}

/// Appends the last four lightning arm groups with palette row 5.
static ARM_TABLES: [(SpriteTableSource, u8); 1] = [(SpriteTableSource::Table(&data::ARM_B), 5)];

/// Defines the number of rock mesh vertices.
const ROCK_VERTICES: usize = 136;

/// Lists the rock shapes in morph order: the initial positions, then the shapes reached toward poses 0, 2 and 3.
///
/// Pose 1 has a zero duration and never supplies deltas.
static ROCK_SHAPES: [&[[i16; 3]]; 4] = [
    &data::ROCK_A_POSITIONS,
    &ROCK_REACHED[0],
    &ROCK_REACHED[1],
    &ROCK_REACHED[2],
];

/// Lists the rock positions at the end of each 15-tick morph toward poses 0, 2 and 3.
///
/// Each morph adds `trunc((target - start) / 15)` per tick on every axis, so it
/// ends at `start + 15 * trunc((target - start) / 15)`. The next morph starts
/// from that position. Native coordinates stay well inside `i16`.
static ROCK_REACHED: [[[i16; 3]; ROCK_VERTICES]; 3] = {
    let targets = [&data::POSES[0], &data::POSES[2], &data::POSES[3]];
    let mut reached = [[[0i16; 3]; ROCK_VERTICES]; 3];
    let mut start = data::ROCK_A_POSITIONS;
    let mut pose = 0;
    while pose < targets.len() {
        let mut vertex = 0;
        while vertex < ROCK_VERTICES {
            let mut axis = 0;
            while axis < 3 {
                let from = start[vertex][axis] as i32;
                let delta = (targets[pose][vertex][axis] as i32 - from) / 15;
                start[vertex][axis] = (from + delta * 15) as i16;
                axis += 1;
            }
            vertex += 1;
        }
        reached[pose] = start;
        pose += 1;
    }
    reached
};

/// Defines the age that starts the rock morph.
const ROCK_AGE: u32 = 34;

/// Defines the number of rock morph updates; phase durations are 15, 5, 0, 0, 15, 5, 15 and 119.
const ROCK_TICKS: u16 = 174;

/// Returns the rock's shape weight at local age `age`.
///
/// Each morph lasts 15 ticks and each hold 5 ticks before the next morph.
fn rock_weight(age: u32) -> f32 {
    let age = age as f32;
    match age {
        _ if age < 15.0 => age / 15.0,
        _ if age < 20.0 => 1.0,
        _ if age < 35.0 => 1.0 + (age - 20.0) / 15.0,
        _ if age < 40.0 => 2.0,
        _ if age < 55.0 => 2.0 + (age - 40.0) / 15.0,
        _ => 3.0,
    }
}

/// Returns a rock vertex in frame-local Bevy units at invocation age `age`.
///
/// Native `(x, y, z)` converts to Bevy `(x, -y, -z) * 0.01`.
fn rock_vertex(vertex: usize, age: u32) -> Vec3 {
    let weight = rock_weight(age.saturating_sub(ROCK_AGE));
    let shape = (weight.floor() as usize).min(3);
    let next = (shape + 1).min(3);
    let fraction = weight - shape as f32;
    let native = |shape: usize| {
        let [x, y, z] = ROCK_SHAPES
            .get(shape)
            .and_then(|positions| positions.get(vertex % ROCK_VERTICES))
            .copied()
            .unwrap_or_default();
        world_float(IVec3::new(i32::from(x), i32::from(y), i32::from(z)))
    };
    native(shape).lerp(native(next), fraction)
}

/// Defines frame 0's origin.
const FRAME: EffectAnchor = EffectAnchor::frame(0, Vec3::ZERO);

/// Defines the bolt anchor on the staff from age 154.
///
/// Native point-local (0, 0, -500) on model point 0x2d converts to joint-frame Bevy `(x, -y, -z) * 0.01`.
const STAFF: EffectAnchor =
    EffectAnchor::model_local(0, PointSelection::Index(45), Vec3::new(0.0, 0.0, 5.0));

/// Defines the first camera program in frame-local Bevy axes.
///
/// Native `(x, y, z)` becomes Bevy `(x, -y, -z)` at scale 0.01.
const CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 258,
    commands: &[
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-120.0, 10.0, -50.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 5.0, 0.0))),
        CameraCommand::eye(CameraMotion::Hold(43)),
        CameraCommand::focus(CameraMotion::Hold(43)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-50.0, 120.0, -15.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(-5.0, 10.0, -5.0))),
        CameraCommand::eye(CameraMotion::Hold(45)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 45,
            target: Vec3::new(-5.0, 40.0, -5.0),
        }),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-20.0, 0.0, -150.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 30.0, 0.0))),
        CameraCommand::eye(CameraMotion::Hold(15)),
        CameraCommand::focus(CameraMotion::Hold(15)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 80,
            target: Vec3::new(0.0, 58.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 80,
            target: Vec3::new(5.0, 48.0, -20.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(10)),
        CameraCommand::eye(CameraMotion::Hold(10)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 5,
            target: Vec3::new(0.0, 0.0, -250.0),
        }),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 5,
            target: Vec3::new(0.0, 30.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Hold(10)),
        CameraCommand::focus(CameraMotion::Hold(10)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-50.0, 200.0, -100.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, -50.0))),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 20,
            target: Vec3::new(-30.0, 160.0, -80.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(30)),
        CameraCommand::eye(CameraMotion::Hold(10)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-150.0, 50.0, 50.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, -50.0))),
        CameraCommand::eye(CameraMotion::Hold(20)),
        CameraCommand::focus(CameraMotion::Hold(20)),
        CameraCommand::End,
    ],
};

/// Defines the second camera program in frame-local Bevy axes.
const WIDE_CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 258,
    commands: &[
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-100.0, 5.0, -30.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 5.0, 0.0))),
        CameraCommand::eye(CameraMotion::Hold(18)),
        CameraCommand::focus(CameraMotion::Hold(18)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-100.0, 5.0, -30.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 5.0, 0.0))),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 25,
            target: Vec3::new(-120.0, 15.0, -60.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(25)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(20.0, 120.0, -50.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(-5.0, 10.0, -5.0))),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 45,
            target: Vec3::new(20.0, -10.0, -150.0),
        }),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 45,
            target: Vec3::new(0.0, 30.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(20.0, -10.0, -150.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 30.0, 0.0))),
        CameraCommand::eye(CameraMotion::Hold(15)),
        CameraCommand::focus(CameraMotion::Hold(15)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 80,
            target: Vec3::new(0.0, 58.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 80,
            target: Vec3::new(-5.0, 48.0, -20.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(10)),
        CameraCommand::eye(CameraMotion::Hold(10)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 5,
            target: Vec3::new(0.0, 0.0, -250.0),
        }),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 5,
            target: Vec3::new(0.0, 30.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Hold(10)),
        CameraCommand::focus(CameraMotion::Hold(10)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(50.0, 100.0, -100.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, -50.0))),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 20,
            target: Vec3::new(30.0, 200.0, -80.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(30)),
        CameraCommand::eye(CameraMotion::Hold(10)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-150.0, 50.0, 50.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, -50.0))),
        CameraCommand::eye(CameraMotion::Hold(20)),
        CameraCommand::focus(CameraMotion::Hold(20)),
        CameraCommand::End,
    ],
};

/// Returns the arena darkening weight for an invocation age.
///
/// Native fade `0x800` is reached over four updates and clears over four
/// updates from age 259.
fn darkness(age: u32) -> f32 {
    let rise = ((age + 1) as f32 / 4.0).min(1.0);
    let fall = (1.0 - age.saturating_sub(258) as f32 / 4.0).max(0.0);
    color::stage_weight(0x800) * rise.min(fall)
}

/// Defines a lightning bolt sprite lasting `ticks` at `anchor` whose up axis follows Euler `angles`.
///
/// Native Q12 scale 0x4000 converts to 4. The bolt keeps the frame 0 and
/// Euler image of its up axis and turns about it toward the camera.
fn bolt(anchor: EffectAnchor, ticks: u16, angles: VectorSpread) -> ParticleRecipe {
    ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(SpriteAssetId(BOLT)),
            playback: SpritePlayback::Cycle { ticks },
            anchor,
            scale: SpriteScale::uniform(4.0),
            orientation: SpriteOrientation::Euler {
                basis: SpriteBasis::Axis(BasisFrame::Slot(FrameSlot(0))),
                angles,
                rates: VectorSpread::Fixed { value: Vec3::ZERO },
            },
            ..SpriteRecipe::DEFAULT
        },
        ..ParticleRecipe::DEFAULT
    }
}

impl EffectBehavior for Ramuh {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            self.wide = context.random.random_bool(0.5);
            self.heading = heading(context);
        }
        // The bolts follow rock vertex 27 until the staff anchor takes over at 154.
        let anchor = if age < 154 {
            EffectAnchor::frame(0, rock_vertex(27, age))
        } else {
            STAFF
        };
        let mut effect = context.branch(None, 0);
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
                effect.start(EffectOperation::ArenaFade {
                    recipe: ArenaFadeRecipe {
                        samples: Cow::Owned((0..263).map(darkness).collect()),
                        color: Vec3::ZERO,
                    },
                    target: ArenaTarget::Mix,
                })?;
            }
            4 => {
                for sound in [314, 315, 316] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
                effect.start(EffectOperation::ParticleBurst(bolt(
                    anchor.clone(),
                    15,
                    VectorSpread::Fixed { value: Vec3::ZERO },
                )))?;
            }
            24 => {
                for sound in [317, 318, 319] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
            }
            34 => {
                effect.start(EffectOperation::Camera(
                    ShakeRecipe::linear(10, Vec3::X, 50.0 * BATTLE_SCALE, 0.0).sample()?,
                ))?;
                for rock in [ROCK_A, ROCK_B] {
                    effect.start(EffectOperation::Mesh(MeshRecipe {
                        mesh: MeshAssetId(rock),
                        anchor: FRAME,
                        animation: MeshAnimation::Samples(
                            (0..u32::from(ROCK_TICKS))
                                .map(|age| MeshSample {
                                    shape: rock_weight(age),
                                    ..MeshSample::IDENTITY
                                })
                                .collect::<Vec<_>>()
                                .into(),
                        ),
                        ..MeshRecipe::DEFAULT
                    }))?;
                }
            }
            44 => effect.start(EffectOperation::Camera(
                ShakeRecipe::linear(45, Vec3::X, 30.0 * BATTLE_SCALE, 0.0).sample()?,
            ))?,
            89 => effect.start(EffectOperation::Camera(
                ShakeRecipe::linear(15, Vec3::X, 10.0 * BATTLE_SCALE, 0.0).sample()?,
            ))?,
            103 => effect.start(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                updates: NonZeroU8::MIN,
            }))?,
            104 => {
                if let Some(updates) = NonZeroU8::new(10) {
                    effect.start(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                        updates,
                    }))?;
                }
                for sound in [320, 321, 322] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
                // The model stands at frame X/Z zero on the rock anchor's height.
                let height = rock_vertex(27, age).y;
                effect.start(EffectOperation::Model(ModelRecipe {
                    asset: ModelAssetId(0),
                    slot: ModelSlot(0),
                    ticks: 105,
                    anchor: EffectAnchor::frame(0, Vec3::new(0.0, height, 0.0)),
                    transform: Transform::from_rotation(Quat::from_xyzw(0.0, 1.0, 0.0, 0.0)),
                    ..ModelRecipe::DEFAULT
                }))?;
            }
            114 => {
                for sound in [323, 324, 325] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
            }
            184 => {
                for sound in [326, 327, 328] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
                effect.start(EffectOperation::Mesh(MeshRecipe {
                    mesh: MeshAssetId(DISK),
                    anchor: STAFF,
                    motion: Some(MeshMotion::Camera),
                    animation: MeshAnimation::Samples(
                        (0..15)
                            .map(|age| {
                                // Native scale `age * 0x800 / 5` holds 0x2000 from age 10;
                                // ages 10..14 lower R/G by 255 / 5 per tick.
                                let scale = if age < 10 { age as f32 * 0.1 } else { 2.0 };
                                let dark = (age as f32 - 9.0).max(0.0) / 5.0;
                                MeshSample {
                                    display_mix: Vec4::new(0.0, 0.0, 0.0, dark.min(1.0)),
                                    ..MeshSample::scaled(scale)
                                }
                            })
                            .collect::<Vec<_>>()
                            .into(),
                    ),
                    ..MeshRecipe::DEFAULT
                }))?;
            }
            209 => {
                effect.start(EffectOperation::RemoveModel(ModelSlot(0)))?;
                effect.start(EffectOperation::StageActors(target_shake()))?;
            }
            _ => {}
        }
        // A three-tick bolt per tick, whose axis tilts by native X and Z angles of -512..511 each.
        if (24..181).contains(&age) {
            context
                .branch(None, age - 24)
                .start(EffectOperation::ParticleBurst(bolt(
                    anchor.clone(),
                    3,
                    VectorSpread::BoxRange {
                        min: sprite_euler(Vec3::new(-512.0, 0.0, 511.0)),
                        max: sprite_euler(Vec3::new(511.0, 0.0, -512.0)),
                    },
                )))?;
        }
        // Three rocks and three smoke puffs per tick leave the rising rock.
        if let Some(rise) = age.checked_sub(ROCK_AGE).filter(|rise| *rise < 55) {
            for piece in 0..3 {
                let vertex = context.random.random_range(0..ROCK_VERTICES);
                let position = rock_vertex(vertex, age);
                // Native X/Z velocity `coordinate * random byte / 0x1000` and Y
                // -200..-299 per update convert by 0.01 * 30 with Y and Z flipped.
                let spread = Q12(context.random.random_range(0..256)).to_f32();
                let rise_speed =
                    context.random.random_range(200..300) as f32 * BATTLE_SCALE * BATTLE_RATE;
                let velocity = Vec3::new(
                    position.x * 100.0 * spread * BATTLE_SCALE * BATTLE_RATE,
                    rise_speed,
                    position.z * 100.0 * spread * BATTLE_SCALE * BATTLE_RATE,
                );
                let (solid, fading) = debris(&mut context.random, position, velocity);
                context
                    .branch(None, rise * 3 + piece)
                    .start(EffectOperation::Mesh(solid))?;
                self.pending
                    .push((age + STONE_SOLID as u32, rise * 3 + piece, fading));
            }
            context
                .branch(None, rise)
                .start(EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        assets: SpriteChoice::Fixed(SpriteAssetId(SMOKE)),
                        palettes: SpriteChoice::Fixed(4),
                        // Native ray offset -1000 converts to 10 units toward the camera.
                        anchor: EffectAnchor {
                            radial: AnchorRadial::Fixed { distance: -10.0 },
                            ..FRAME
                        },
                        // Native Q12 scale 0x1000..0x3fff converts to 1..4.
                        scale: SpriteScale::UniformRange {
                            min: Q12(0x1000).to_f32(),
                            max: Q12(0x3fff).to_f32(),
                        },
                        ..SpriteRecipe::DEFAULT
                    },
                    count: 3,
                    // Native radius 2500 converts to 25.
                    distribution: ParticleDistribution::Independent {
                        position: VectorSpread::HorizontalRing {
                            radius: 25.0,
                            step: 0.0,
                            height: 0.0,
                        },
                        velocity: VectorSpread::Fixed { value: Vec3::ZERO },
                    },
                    ..ParticleRecipe::DEFAULT
                }))?;
        }
        let mut effect = context.branch(None, 0);
        // The staff burst grows by native Q12 `age * 0x800 / 5` over five ticks.
        if let Some(burst) = age.checked_sub(184).filter(|burst| *burst < 5) {
            effect
                .birth(burst)
                .start(EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        assets: SpriteChoice::Fixed(SpriteAssetId(SPARK)),
                        palettes: SpriteChoice::Fixed(1),
                        playback: SpritePlayback::Hold {
                            frame: SpriteChoice::Fixed(burst as usize),
                            ticks: 1,
                        },
                        anchor: STAFF,
                        // The burst renderer multiplies sprite geometry by 32 instead of 8: 32 / 8 = 4.
                        scale: SpriteScale::uniform(4.0 * burst as f32 * 0.1),
                        ..SpriteRecipe::DEFAULT
                    },
                    continuity: Some(ContinuityKey(0)),
                    ..ParticleRecipe::DEFAULT
                }))?;
        }
        if age == 194 {
            // Native Q12 scale `age * 0x7000 / 2` grows over two frames, then holds 0x7000.
            let samples: Arc<[SpriteSample]> = (0..ARM_TICKS)
                .map(|age| SpriteSample {
                    offset: Vec2::ZERO,
                    scale: Vec2::splat(f32::from(age.min(2)) / 2.0),
                    roll: 0.0,
                    radial: RadialSample::Offset { distance: 0.0 },
                })
                .collect();
            // The staff position stays fixed from here; the arm tips sample it on later ticks.
            context
                .branch(None, 0)
                .start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(ARM_SLOT),
                    anchor: STAFF,
                })?;
            for arm in 0..8u32 {
                // Native yaw `arm * 0x1000 / 8 + random byte` advances by 0x50 per update.
                // The native pitch `random % 0x1b0 - 0x600` tips the arm's axis past horizontal.
                let yaw = arm as i32 * 512 + context.random.random_range(0..256);
                let pitch = context.random.random_range(0..0x1b0) - 0x600;
                if let Some(angles) = self.arms.get_mut(arm as usize) {
                    *angles = IVec2::new(pitch, yaw);
                }
                context
                    .branch(None, arm)
                    .start(EffectOperation::ParticleBurst(ParticleRecipe {
                        sprite: SpriteRecipe {
                            assets: SpriteChoice::Fixed(SpriteAssetId(ARM)),
                            palettes: SpriteChoice::Fixed(3),
                            playback: SpritePlayback::Cycle { ticks: ARM_TICKS },
                            color: SpriteColor::Steps(&ARM_COLORS),
                            anchor: STAFF,
                            // Native Q12 scale 0x7000 converts to 7.
                            scale: SpriteScale::uniform(7.0),
                            // The arm keeps the Euler image of its up axis and turns about it
                            // toward the camera while the yaw advances.
                            orientation: SpriteOrientation::Euler {
                                basis: SpriteBasis::Axis(BasisFrame::Slot(FrameSlot(0))),
                                angles: VectorSpread::Fixed {
                                    value: sprite_euler(Vec3::new(pitch as f32, yaw as f32, 0.0)),
                                },
                                rates: VectorSpread::Fixed {
                                    value: sprite_euler(Vec3::new(0.0, 0x50 as f32, 0.0)),
                                },
                            },
                            track: Some(Arc::new(SpriteTrack {
                                samples: samples.clone(),
                                orientation: SpriteAngle::Fixed { angle: 0.0 },
                                plane: TrackPlane::Camera,
                            })),
                            ..SpriteRecipe::DEFAULT
                        },
                        ..ParticleRecipe::DEFAULT
                    }))?;
            }
        }
        // One quad per arm follows the arm tip for the arm's lifetime, so it
        // moves smoothly between battle frames.
        if age == 194 {
            // Frame 0 turns a half turn about world Y when its forward points along world -Z.
            let frame = if self.heading < 0.0 {
                Quat::from_rotation_y(PI)
            } else {
                Quat::IDENTITY
            };
            let mut effect = context.branch(None, 0);
            for angles in &self.arms {
                let tips: Arc<[Vec3]> = (0..i32::from(ARM_TICKS))
                    .map(|arm_age| {
                        // The native arm scale is 0, 0x3800, then 0x7000 in Q12.
                        let scale = arm_age.min(2) as f32 * 3.5;
                        let rotation =
                            frame * euler_yxz(IVec3::new(angles.x, angles.y + 0x50 * arm_age, 0));
                        // Native arm-local tip (0, -1984, 0) scales with the arm; native -Y is Bevy +Y at 0.01.
                        rotation * Vec3::new(0.0, 19.84 * scale, 0.0)
                    })
                    .collect();
                let mut quad = host_quad(
                    EffectAnchor::saved(ARM_SLOT).unshifted(),
                    tips.first().cloned().unwrap_or(Vec3::ZERO),
                    0,
                    // Native Q12 scale 0x6000 in view axes converts to 6.
                    6.0,
                    ARM_TICKS,
                );
                quad.integrator = ParticleIntegrator::Path(tips);
                effect.start(EffectOperation::ParticleBurst(quad))?;
            }
        }
        // The sparks start on ages 4, 8, 12, 16 and on every fourth age of 24..=180.
        if age.is_multiple_of(4) && ((4..=16).contains(&age) || (24..=180).contains(&age)) {
            // Native frame-local jitter -50..49 on X and Z converts to Bevy frame-local
            // (x, 0, -z) * 0.01; the frame's half turn flips both world axes.
            let x = context.random.random_range(-50..50) as f32;
            let z = context.random.random_range(-50..50) as f32;
            let jitter = Vec3::new(x, 0.0, -z) * self.heading * BATTLE_SCALE;
            let parity = (age / 4 % 2) as usize;
            if let Some(spark) = self.sparks.get_mut(parity) {
                *spark = Some((age, jitter));
            }
            context
                .branch(None, 0)
                .start(EffectOperation::CaptureAnchor {
                    slot: AnchorSlot(SPARK_SLOT + parity),
                    anchor: anchor.clone(),
                })?;
        }
        for spark in &mut self.sparks {
            if spark
                .as_ref()
                .is_some_and(|(birth, _)| age - birth >= SPARK_TICKS)
            {
                *spark = None;
            }
        }
        if self.sparks.iter().any(Option::is_some) {
            // Each tick redraws the sparks at the bolt anchor's current height.
            let mut effect = context.branch(None, 0);
            effect.start(EffectOperation::CaptureAnchor {
                slot: AnchorSlot(HEIGHT_SLOT),
                anchor: anchor.clone(),
            })?;
            for (birth, jitter) in self.sparks.iter().flatten() {
                effect.start(EffectOperation::ParticleBurst(host_quad(
                    // Native ray offset -128 converts to 1.28 units toward the camera.
                    EffectAnchor {
                        radial: AnchorRadial::Fixed { distance: -1.28 },
                        ..EffectAnchor::split(SPARK_SLOT + (birth / 4 % 2) as usize, HEIGHT_SLOT)
                    },
                    *jitter,
                    (age - birth) as usize,
                    // Native Q12 scale 0x4000 converts to 4.
                    4.0,
                    1,
                )))?;
            }
        }
        if age == 239 {
            for recipient in 0..context.recipients {
                let mut branch = context.branch(Some(recipient), 0);
                branch.start(EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        assets: SpriteChoice::Fixed(SpriteAssetId(SPARK)),
                        palettes: SpriteChoice::Fixed(1),
                        playback: SpritePlayback::Cycle { ticks: 20 },
                        // Native ray offset -500 converts to 5 units toward the camera.
                        anchor: EffectAnchor {
                            radial: AnchorRadial::Fixed { distance: -5.0 },
                            ..EffectAnchor::recipient(PointSelection::Attachment(0))
                        },
                        scale: SpriteScale::uniform(4.0),
                        ..SpriteRecipe::DEFAULT
                    },
                    ..ParticleRecipe::DEFAULT
                }))?;
                branch.start(EffectOperation::RevealRecipient)?;
            }
        }
        let (due, waiting): (Vec<_>, Vec<_>) = self
            .pending
            .drain(..)
            .partition(|(start, _, _)| *start == age);
        self.pending = waiting;
        for (_, ordinal, fading) in due {
            context
                .branch(None, ordinal)
                .start(EffectOperation::Mesh(fading))?;
        }
        Ok(Flow::until(age >= 259))
    }
}

/// Builds a camera-facing `SEFFECT3` quad that shows atlas `frame` at `anchor` plus world `offset` for `ticks`.
///
/// `offset` uses Bevy world units; `scale` is the Q12 quad scale divided by
/// `0x1000`. The request gray 128 doubles to the full texture color.
fn host_quad(
    anchor: EffectAnchor,
    offset: Vec3,
    frame: usize,
    scale: f32,
    ticks: u16,
) -> ParticleRecipe {
    ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(SpriteAssetId(HOST)),
            palettes: SpriteChoice::Fixed(HOST_PALETTE),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(frame),
                ticks,
            },
            anchor,
            scale: SpriteScale::uniform(scale),
            ..SpriteRecipe::DEFAULT
        },
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: offset },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    }
}

/// Builds a `STONE_1` piece that flies from a rock vertex: an opaque clip for
/// ages 0 to 7 and an additive clip that fades over ages 8 to 11.
///
/// `position` and `velocity` use frame-local Bevy units and units per second.
/// The random scale, rotation and spin are drawn once, so the additive clip,
/// which starts 8 ticks later, continues the opaque clip's pose.
fn debris(random: &mut SmallRng, position: Vec3, velocity: Vec3) -> (MeshRecipe, MeshRecipe) {
    // Native Q12 scale 0x1000..0x1fff converts to 1..2.
    let amount: f32 = random.random();
    let scale = 1.0 + (Q12(8191).to_f32() - 1.0) * amount;
    let mut angle = || random.random_range(0.0..=TAU * 255.0 / 256.0);
    let rotation = Quat::from_euler(EulerRot::XYZ, angle(), angle(), angle());
    // Signed byte increments -8..7 per update become Q12 turns after shifting left 4.
    let mut rate = || random.random_range(angular_rate(-8.0 * 16.0)..=angular_rate(7.0 * 16.0));
    let spin = Vec3::new(rate(), rate(), rate());
    let samples: Vec<MeshSample> = (0..STONE_TICKS)
        .map(|age| {
            let time = age as f32 / BATTLE_RATE;
            let radians = spin * time;
            let turn = radians.try_normalize().map_or(Quat::IDENTITY, |axis| {
                Quat::from_axis_angle(axis, radians.length())
            });
            MeshSample {
                transform: Transform {
                    translation: velocity * time,
                    rotation: rotation * turn,
                    scale: Vec3::splat(scale),
                },
                // Fade `(age - 8) * 0x1000 / 4` scales the additive color toward black.
                display_mix: Vec4::new(0.0, 0.0, 0.0, age.saturating_sub(STONE_SOLID) as f32 / 4.0),
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    let (solid, fading) = samples.split_at(STONE_SOLID);
    let anchor = EffectAnchor::frame(0, position);
    (
        MeshRecipe {
            mesh: MeshAssetId(STONE),
            anchor: anchor.clone(),
            animation: MeshAnimation::Samples(solid.to_vec().into()),
            ..MeshRecipe::DEFAULT
        },
        MeshRecipe {
            mesh: MeshAssetId(STONE_FADE),
            anchor,
            animation: MeshAnimation::Samples(fading.to_vec().into()),
            ..MeshRecipe::DEFAULT
        },
    )
}
