//! Defines Titan's arena receivers, ring smoke and auxiliary model timeline.
//!
//! [`Titan`] captures the arena below frame 0 into an image, bends and breaks
//! the original's compiled receivers that carry the image (a flat disc that
//! rises toward its alternate pose, then a solid rock slab with top, sides and
//! underside over a level Gouraud ground), and tilts the result recipients on
//! a hinge. Runtime controllers own the model, meshes, fragments
//! and tails.
//!
//! The action entry plays through [`super::Summon`]; Titan's summon start also
//! fades out the enemies that are neither recipients nor at a recipient's X/Z
//! position, and the party restoration fades them in again.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Captures frame 0; starts the 240-tick camera program. |
//! | 3 | Captures the arena image; receivers can bind it from age 4. |
//! | 4 | Shakes the camera and raises the first receiver. |
//! | 19 | Breaks the first receiver; shows Titan and ring smoke through 59. |
//! | 99 | Stages the targets, starts the second receiver and debris through 162. |
//! | 164 | Breaks the second receiver; ground smoke rises through 169. |
//! | 184 | Reveals result recipients. |
//! | 204 | Removes Titan's model and returns. |

use super::Summon;
use crate::native::acceleration;
use lifestream_battle::authoring::{BATTLE_RATE, BATTLE_SCALE};
use lifestream_fixed::{Angle, Q12};

mod data;

use lifestream_battle::authoring::asset::{palette_row, EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::angular_rate;
use lifestream_battle::authoring::{
    asset::{
        BipyramidSource, EffectAsset, LmdGeometry, LmdSource, MeshSource, ModelSource, ShapeSource,
        SpriteFrames, SpriteSource, SpriteTextures,
    },
    behavior::{births, EffectBehavior, EffectContext, Flow},
    recipe::{
        CameraCommand, CameraMotion, CameraProgramSource, CaptureRecipe, CaptureSlot,
        CaptureSubject, CaptureView, EffectAnchor, EffectOperation, FragmentFade, FragmentFloor,
        FragmentLaunch, FragmentRecipe, FragmentSnapshot, FrameRecipe, MeshAnimation, MeshAssetId,
        MeshBirthPosition, MeshKeyframe, MeshMotion, MeshRecipe, MeshSample, MeshScatter,
        MeshTexture, ModelAssetId, ModelRecipe, ModelSlot, MotionFacing, ParticleDistribution,
        ParticleFacing, ParticleRecipe, ParticleResponse, PointSelection, RadialBurst,
        RotationPath, RotationPhase, ScalarCurve, ShakeRecipe, SoundRecipe, SoundVoice,
        SpriteAssetId, SpriteChoice, SpriteRecipe, SpriteScale, StageCoincident, StageFacing,
        StageFollow, StageHinge, StageOrigin, StagePhase, StageReach, StageRecipe, StageSelection,
        VectorSpread, VisualSlot,
    },
    schema::{EffectScript, EffectScriptEntry},
};
use lifestream_render::model::ModelDepth;

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, f32::consts::TAU};

/// Declares Titan's action entry, framed between the invocation and the source actor.
pub(crate) static TITAN: EffectScript = EffectScript {
    name: "titan",
    assets: Titan::ASSETS,
    entries: &EffectScriptEntry::start(&Summon::with_enemies(Titan)),
};

/// Plays Titan's arena receivers, ring smoke and auxiliary model timeline.
///
/// Frame 0 projects the invocation onto the world Z axis and faces along the signed
/// world Z direction toward source actor 0. Every placement uses that frame.
#[derive(Clone)]
pub(crate) struct Titan;

impl Titan {
    /// Declares the compiled receivers and ground, the debris, the rock mesh, the model and the smoke banks.
    pub(crate) const ASSETS: &'static [EffectAsset] = &[
        EffectAsset::Lmd(LmdSource {
            asset: MeshAssetId(0),
            mesh: LmdGeometry::Table(&data::FIRST),
            uv_size: Some(CAPTURE_SIZE),
            held_quads: 0,
            texture: None,
            shape: Some(ShapeSource::Positions(&data::RAISED_POSE)),
            scale: 1.0,
            blend: EffectBlend::Opaque,
            depth: ModelDepth::Automatic,
            palette: 0,
        }),
        EffectAsset::Lmd(LmdSource {
            asset: MeshAssetId(1),
            mesh: LmdGeometry::Table(&data::SECOND),
            uv_size: Some(CAPTURE_SIZE),
            held_quads: 0,
            texture: None,
            shape: None,
            scale: 1.0,
            blend: EffectBlend::Opaque,
            depth: ModelDepth::Automatic,
            palette: 0,
        }),
        EffectAsset::Lmd(LmdSource {
            asset: MeshAssetId(2),
            mesh: LmdGeometry::Table(&data::GROUND),
            uv_size: None,
            held_quads: 0,
            texture: None,
            shape: None,
            scale: 1.0,
            blend: EffectBlend::Opaque,
            depth: ModelDepth::Automatic,
            palette: 0,
        }),
        EffectAsset::Bipyramid(BipyramidSource {
            asset: MeshAssetId(4),
            size: Vec3::new(6.0, 3.0, 6.0),
            blend: EffectBlend::Opaque,
            depth: ModelDepth::Automatic,
        }),
        EffectAsset::Mesh(MeshSource::new(
            3,
            "ff7/data/battle/ground_3.rsd",
            MeshBlend::Fixed(EffectBlend::Additive),
        )),
        EffectAsset::Model(ModelSource {
            asset: ModelAssetId(0),
            prefix: "ff7/data/battle/titandat",
        }),
        EffectAsset::Sprite(SpriteSource {
            palette: palette_row(0x7a07),
            ..SpriteSource::new(
                0,
                "ff7/data/battle/summon/taitan/kemu_1.s",
                SpriteTextures::Single("ff7/data/battle/seffect1.tex"),
                SpriteFrames::Range { start: 0, end: 8 },
                EffectBlend::Additive,
            )
        }),
        EffectAsset::Sprite(SpriteSource {
            // Packed palette 0x7808 selects native palette Y 480, row 0.
            palette: 0,
            ..SpriteSource::new(
                1,
                "ff7/data/battle/summon/taitan/smoke_1.s",
                SpriteTextures::Single("ff7/data/battle/titan.tex"),
                SpriteFrames::Range { start: 0, end: 16 },
                EffectBlend::Additive,
            )
        }),
    ];
}

/// Defines the arena capture size in pixels that the receivers' texture coordinates address.
const CAPTURE_SIZE: UVec2 = UVec2::new(192, 256);

/// Defines frame 0's origin.
const FRAME: EffectAnchor = EffectAnchor::frame(0, Vec3::ZERO);

/// Defines the receiver and debris origin 50 world units ahead of frame 0.
const RECEIVER_OFFSET: Vec3 = Vec3::new(0.0, 0.0, -50.0);

/// Defines the summon camera in frame-local Bevy axes.
///
/// Camera positions use Bevy (x, -y, -z) axes at 0.01 world units per native unit.
const CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 240,
    commands: &[
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 10.0, 100.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::ZERO)),
        CameraCommand::eye(CameraMotion::Hold(13)),
        CameraCommand::focus(CameraMotion::Hold(13)),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 20,
            target: Vec3::new(-25.0, 2.0, -40.0),
        }),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 20,
            target: Vec3::new(0.0, 10.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Hold(10)),
        CameraCommand::focus(CameraMotion::Hold(10)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(50.0, 30.0, -100.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 10.0, 0.0))),
        CameraCommand::eye(CameraMotion::Hold(20)),
        CameraCommand::focus(CameraMotion::Hold(20)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 10,
            target: Vec3::new(20.0, 10.0, -40.0),
        }),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 10,
            target: Vec3::ZERO,
        }),
        CameraCommand::eye(CameraMotion::Hold(5)),
        CameraCommand::focus(CameraMotion::Hold(5)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 10.0, 20.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 10.0, 0.0))),
        CameraCommand::eye(CameraMotion::Hold(10)),
        CameraCommand::focus(CameraMotion::Hold(10)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 10.0, -20.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 10.0, 0.0))),
        CameraCommand::eye(CameraMotion::Hold(10)),
        CameraCommand::focus(CameraMotion::Hold(10)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-60.0, 0.0, -40.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 10.0, 0.0))),
        CameraCommand::eye(CameraMotion::Hold(35)),
        CameraCommand::focus(CameraMotion::Hold(35)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 0.0, -130.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 10.0, -50.0))),
        CameraCommand::eye(CameraMotion::Hold(15)),
        CameraCommand::focus(CameraMotion::Hold(15)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-50.0, 0.0, -40.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 10.0, -50.0))),
        CameraCommand::eye(CameraMotion::Hold(10)),
        CameraCommand::focus(CameraMotion::Hold(10)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 10.0, -130.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 8.0, -50.0))),
        CameraCommand::eye(CameraMotion::Hold(5)),
        CameraCommand::focus(CameraMotion::Hold(20)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 15,
            target: Vec3::new(0.0, 40.0, -200.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(20)),
        CameraCommand::eye(CameraMotion::Hold(20)),
        CameraCommand::End,
    ],
};

/// Defines the other summon camera (script `008c9430`) in frame-local Bevy axes.
///
/// Setup picks it when random bit `0x100` is clear, otherwise [`CAMERA`]
/// (script `008c9320`). Camera positions use Bevy (x, -y, -z) axes at 0.01
/// world units per native unit.
const CAMERA_ALTERNATE: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 240,
    commands: &[
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 10.0, 100.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 0.0, 0.0))),
        CameraCommand::eye(CameraMotion::Hold(13)),
        CameraCommand::focus(CameraMotion::Hold(13)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-30.0, 60.0, -30.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 5.0, 0.0))),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 30,
            target: Vec3::new(-35.0, 40.0, -45.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(30)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-40.0, 30.0, -100.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 10.0, 0.0))),
        CameraCommand::eye(CameraMotion::Hold(20)),
        CameraCommand::focus(CameraMotion::Hold(20)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 10,
            target: Vec3::new(20.0, 10.0, -40.0),
        }),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 10,
            target: Vec3::new(0.0, 0.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Hold(5)),
        CameraCommand::focus(CameraMotion::Hold(5)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 10.0, 30.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 10.0, 0.0))),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 10,
            target: Vec3::new(0.0, 10.0, 20.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(10)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 10.0, -25.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 10.0, 0.0))),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 10,
            target: Vec3::new(0.0, 10.0, -20.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(10)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-60.0, 0.0, -40.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 10.0, 0.0))),
        CameraCommand::eye(CameraMotion::Hold(35)),
        CameraCommand::focus(CameraMotion::Hold(35)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 0.0, -130.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 10.0, -50.0))),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 15,
            target: Vec3::new(10.0, 0.0, -100.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(15)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(10.0, 0.0, -100.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 10.0, -50.0))),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 10,
            target: Vec3::new(20.0, 20.0, -160.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(10)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(20.0, 20.0, -160.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 8.0, -50.0))),
        CameraCommand::eye(CameraMotion::Hold(5)),
        CameraCommand::focus(CameraMotion::Hold(20)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 15,
            target: Vec3::new(30.0, 30.0, -200.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(20)),
        CameraCommand::eye(CameraMotion::Hold(20)),
        CameraCommand::End,
    ],
};

/// Defines the arena capture through the original's top view of frame 0.
///
/// The source rotation `[0x1000,0,0; 0,0,-0x1000; 0,0x1000,0]` with
/// translation `(0, 0, 10000)` (offset table `008c96a0`) gives the view
/// `(x, -z, y + 10000)` in frame-local native units: straight down at view
/// depth 10000. The 256-pixel image height spans `2 * atan(128 / 512)`.
const ARENA: CaptureRecipe = CaptureRecipe {
    slot: CaptureSlot(0),
    view: CaptureView::Native {
        anchor: FRAME,
        matrix: Mat3::from_cols(
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(0.0, -1.0, 0.0),
        ),
        translation: Vec3::new(0.0, 0.0, 10000.0),
        fov: 0.489_957,
    },
    subject: CaptureSubject::Arena(0),
    key: false,
    size: CAPTURE_SIZE,
    ticks: 240,
};

/// Defines a constant 0.1-world-unit shake amplitude.
const LIGHT_SHAKE: ScalarCurve = ScalarCurve {
    start: 0.1,
    linear: 0.0,
    quadratic: 0.0,
};

/// Defines a shape-weight keyframe of the raised receiver.
const fn rise(tick: u16, weight: f32) -> MeshKeyframe {
    MeshKeyframe {
        tick,
        sample: MeshSample {
            shape: weight / 4096.0,
            ..MeshSample::IDENTITY
        },
    }
}

/// Defines the first receiver, which raises the captured ground over 15 ticks.
///
/// Draw age zero uses the baseline; the weight at age t is
/// `(t * 0x500 - 0x94 * t * (t - 1) / 2) / 0x1000`.
const RAISED: MeshRecipe = MeshRecipe {
    anchor: FRAME,
    texture: MeshTexture::Capture(CaptureSlot(0)),
    animation: MeshAnimation::Keyframes {
        ticks: 15,
        frames: Cow::Borrowed(&[
            rise(0, 0.0),
            rise(1, 1280.0),
            rise(2, 2412.0),
            rise(3, 3396.0),
            rise(4, 4232.0),
            rise(5, 4920.0),
            rise(6, 5460.0),
            rise(7, 5852.0),
            rise(8, 6096.0),
            rise(9, 6192.0),
            rise(10, 6140.0),
            rise(14, 6140.0),
        ]),
    },
    ..MeshRecipe::DEFAULT
};

/// Defines the second receiver's hinge rotation, which trails the staged actors by a tick.
const HINGE_ROTATION: RotationPath = RotationPath {
    axis: Vec3::X,
    phases: &[
        RotationPhase {
            ticks: 10,
            angle: ScalarCurve {
                start: 0.0,
                linear: -17.6 * Angle::RADIANS_PER_UNIT,
                quadratic: 0.0,
            },
        },
        RotationPhase {
            ticks: 20,
            angle: ScalarCurve {
                start: -176.0 * Angle::RADIANS_PER_UNIT,
                linear: 0.0,
                quadratic: 0.0,
            },
        },
        RotationPhase {
            ticks: 35,
            angle: ScalarCurve {
                start: -176.0 * Angle::RADIANS_PER_UNIT,
                linear: 0.0,
                quadratic: -1.5 * Angle::RADIANS_PER_UNIT,
            },
        },
    ],
};

/// Defines the staged actors' hinge phases.
///
/// Native pitch 0xb0 / 10 = 17.6 converts Q12 turns by TAU / 4096. Native slide
/// 100 per tick converts by 0.01 along Bevy negative Z.
const STAGE_PHASES: &[StagePhase] = &[
    StagePhase {
        ticks: 10,
        angle: ScalarCurve {
            start: -17.6 * Angle::RADIANS_PER_UNIT,
            linear: -17.6 * Angle::RADIANS_PER_UNIT,
            quadratic: 0.0,
        },
        slide: ScalarCurve::ZERO,
        ..StagePhase::HOLD
    },
    StagePhase {
        ticks: 20,
        angle: ScalarCurve {
            start: -176.0 * Angle::RADIANS_PER_UNIT,
            linear: 0.0,
            quadratic: 0.0,
        },
        slide: ScalarCurve::ZERO,
        ..StagePhase::HOLD
    },
    // Pitch -(1.5 * (q + 1)² + 176) expands to -177.5 - 3q - 1.5q².
    StagePhase {
        ticks: 35,
        angle: ScalarCurve {
            start: -177.5 * Angle::RADIANS_PER_UNIT,
            linear: -3.0 * Angle::RADIANS_PER_UNIT,
            quadratic: -1.5 * Angle::RADIANS_PER_UNIT,
        },
        slide: ScalarCurve {
            start: 0.0,
            linear: 1.0,
            quadratic: 0.0,
        },
        ..StagePhase::HOLD
    },
];

/// Defines the first breakup's RGB scale for each frame after a face's release.
///
/// The fade word is `99 * (e + 1)` on frame `e`. From `0x800` (frame 20) the
/// face draws additively and its RGB mixes toward black by `fade / 4096`; at
/// `0x1000` (frame 41) it stops drawing.
const FIRST_BREAKUP_INTENSITY: [f32; 41] = [
    1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0,
    1.0, 0.4924, 0.4683, 0.4441, 0.4199, 0.3958, 0.3716, 0.3474, 0.3232, 0.2991, 0.2749, 0.2507,
    0.2266, 0.2024, 0.1782, 0.1541, 0.1299, 0.1057, 0.0815, 0.0574, 0.0332, 0.009,
];

/// Defines the second breakup's RGB scale for each frame after the split.
///
/// The fade word is `0x111 * (k + 1)` on frame `k`. From frame 7 (`0x888`) the
/// face draws additively with RGB scaled by `1 - fade / 4096`.
const SECOND_BREAKUP_INTENSITY: [f32; 15] = [
    1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.4668, 0.4001, 0.3335, 0.2668, 0.2002, 0.1335, 0.0669,
    0.0002,
];

/// Builds a debris piece that falls from a second-receiver vertex on hinge tick `tick`.
///
/// The vertex turns with the slab's native pitch on that tick: `-(t * 0xb0 / 10)`
/// through tick 9, `-0xb0` through tick 29, then `-((q * q * 3) / 2 + 0xb0)` with
/// `q = t - 30`. The piece starts at rest, falls with native gravity 20 per update²,
/// reflects from the frame ground at a quarter of its speed and draws opaque for 15 ticks.
fn debris(tick: u32) -> MeshRecipe {
    // Pieces spawn on ticks 0..64.
    let tick = tick.min(63) as i32;
    let pitch = match tick {
        0..10 => -(tick * 0xb0 / 10),
        10..30 => -0xb0,
        _ => -((tick - 30) * (tick - 30) * 3 / 2 + 0xb0),
    };
    MeshRecipe {
        mesh: MeshAssetId(4),
        anchor: FRAME,
        texture: MeshTexture::Capture(CaptureSlot(0)),
        scatter: Some(MeshScatter {
            position: MeshBirthPosition::Vertices {
                source: MeshAssetId(1),
                // Native pitch about X keeps its sign as a Bevy angle about X.
                rotation: Quat::from_rotation_x(pitch as f32 * Angle::RADIANS_PER_UNIT),
                offset: RECEIVER_OFFSET,
            },
            // Native Q12 scales 0x400..0xfff convert to dimensionless 0.25..0.99975.
            scale: Vec2::new(0.25, Q12(4095).to_f32()),
            rotation: VectorSpread::BoxRange {
                min: Vec3::ZERO,
                max: Vec3::splat(TAU * 255.0 / 256.0),
            },
            // Rotation byte increments 0..15 become Q12 turns after shifting left 4.
            spin: VectorSpread::BoxRange {
                min: Vec3::ZERO,
                max: Vec3::splat(angular_rate(15.0 * 16.0)),
            },
        }),
        motion: Some(MeshMotion::Ballistic {
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
            facing: MotionFacing::Fixed,
            // Native Y gravity 20 per update² points down.
            acceleration: acceleration(IVec3::new(0, 20, 0)),
            response: ParticleResponse::Plane {
                height: 0.0,
                restitution: 0.25,
            },
        }),
        animation: MeshAnimation::hold(15),
        ..MeshRecipe::DEFAULT
    }
}

/// Defines a smoke sprite burst at second-receiver vertices.
///
/// The bank, palette row, count, scale and world-unit jitter vary between the
/// rising and the breakup smoke.
const fn receiver_smoke(
    asset: usize,
    palette: u8,
    count: u16,
    scale: SpriteScale,
    jitter: Vec3,
) -> ParticleRecipe {
    ParticleRecipe {
        sprite: SpriteRecipe {
            assets: SpriteChoice::Fixed(SpriteAssetId(asset)),
            palettes: SpriteChoice::Fixed(palette),
            anchor: FRAME,
            scale,
            ..SpriteRecipe::DEFAULT
        },
        count,
        distribution: ParticleDistribution::MeshVertices {
            asset: MeshAssetId(2),
            offset: RECEIVER_OFFSET,
            jitter,
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    }
}

impl EffectBehavior for Titan {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        // Random bit 0x100 selects between the two camera scripts at age 0.
        let alternate = age == 0 && context.random.random::<u16>() & 0x100 == 0;
        let mut effect = context.branch(None, 0);
        if age == 0 {
            // Native center offset 3000 maps to 30 world units along the captured heading.
            effect.start(EffectOperation::CaptureFrame(FrameRecipe::along_z(
                0,
                EffectAnchor::INVOCATION,
                EffectAnchor::source(PointSelection::Index(0)),
                30.0,
            )))?;
        }
        match age {
            0 => {
                let program = if alternate {
                    &CAMERA_ALTERNATE
                } else {
                    &CAMERA
                };
                effect.start(EffectOperation::WordCamera(program.load()?))?
            }
            // Receivers bind the captured image from the following tick.
            3 => effect.start(EffectOperation::CaptureImage(ARENA))?,
            4 => {
                effect.start(EffectOperation::Camera(
                    ShakeRecipe {
                        ticks: 10,
                        axis: Vec3::NEG_Y,
                        amplitude: LIGHT_SHAKE,
                    }
                    .sample()?,
                ))?;
                for sound in [0x149, 0x14a, 0x14b] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
                effect.start(EffectOperation::Mesh(RAISED))?;
            }
            19 => {
                let mut breakup = FragmentRecipe::new(0, 60);
                breakup.texture = MeshTexture::Capture(CaptureSlot(0));
                breakup.snapshot = FragmentSnapshot::Geometry {
                    anchor: FRAME,
                    offset: Vec3::ZERO,
                    shape: Q12(6140).to_f32(),
                };
                // Reversed face winding negates native normal speed -200.
                breakup.motion.launch = FragmentLaunch::Normal {
                    speed: 200.0 * BATTLE_SCALE * BATTLE_RATE,
                    shape: Some(1.0),
                };
                // Native gravity 50 per update² points down.
                breakup.motion.acceleration = acceleration(IVec3::new(0, 50, 0));
                // Q12 increments 0..255 per update convert to radians per second.
                breakup.motion.spin_max = Vec3::splat(angular_rate(255.0));
                // Pieces land on the frame ground, not at their birth height.
                breakup.motion.floor = Some(FragmentFloor::Ground(0.0));
                breakup.release.groups = 4;
                breakup.release.fade = 41;
                // The opaque capture changes to the additive one at main age 39.
                breakup.release.mode = FragmentFade::Switched {
                    additive: 20,
                    intensities: &FIRST_BREAKUP_INTENSITY,
                };
                effect.start(EffectOperation::Fragments(breakup))?;
                for sound in [0x14c, 0x14d, 0x14e] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
                effect.start(EffectOperation::Model(ModelRecipe {
                    asset: ModelAssetId(0),
                    slot: ModelSlot(0),
                    ticks: 200,
                    anchor: FRAME,
                    transform: Transform::from_rotation(Quat::from_xyzw(0.0, 1.0, 0.0, 0.0)),
                    ..ModelRecipe::DEFAULT
                }))?;
                effect.start(EffectOperation::Mesh(MeshRecipe {
                    mesh: MeshAssetId(3),
                    anchor: FRAME,
                    animation: MeshAnimation::hold(60),
                    ..MeshRecipe::DEFAULT
                }))?;
            }
            74 => effect.start(EffectOperation::Camera(
                ShakeRecipe {
                    ticks: 35,
                    axis: Vec3::NEG_Y,
                    amplitude: LIGHT_SHAKE,
                }
                .sample()?,
            ))?,
            _ => {}
        }
        for birth in births(age, 19, 41, 1) {
            effect
                .birth(birth)
                .start(EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        anchor: FRAME,
                        palettes: SpriteChoice::Fixed(8),
                        // Native Q12 smoke scale 0x3000..0x7fff converts to dimensionless 3..7.99975.
                        scale: SpriteScale::UniformRange {
                            min: Q12(0x3000).to_f32(),
                            max: Q12(0x7fff).to_f32(),
                        },
                        ..SpriteRecipe::DEFAULT
                    },
                    count: 5,
                    distribution: ParticleDistribution::Radial(RadialBurst {
                        radius: Vec2::new(5.0, 19.99),
                        height: Vec2::ZERO,
                        extent: 0.0,
                        speed: Vec2::ZERO,
                        vertical: Vec2::ZERO,
                    }),
                    ..ParticleRecipe::DEFAULT
                }))?;
        }
        match age {
            99 => {
                effect.start(EffectOperation::ParticleBurst(receiver_smoke(
                    0,
                    8,
                    30,
                    // Native Q12 scale 0x2000..0x2fff converts to dimensionless 2..2.99975.
                    SpriteScale::UniformRange {
                        min: Q12(0x2000).to_f32(),
                        max: Q12(0x2fff).to_f32(),
                    },
                    Vec3::ZERO,
                )))?;
                effect.start(EffectOperation::StageActors(StageRecipe {
                    selection: StageSelection::Recipients,
                    coincident: StageCoincident::Own,
                    follow: StageFollow::Off,
                    anchor: FRAME,
                    origin: StageOrigin::Birth,
                    rotation: Quat::IDENTITY,
                    // Native hinge Z 5000 maps to Bevy world Z -50 through scale 0.01.
                    hinge: StageHinge {
                        pivot: RECEIVER_OFFSET,
                        // Enemies face the attacker, so the slab's pitch turns them with it.
                        facing: StageFacing::Follow,
                        reach: StageReach::BehindPlane,
                        ..StageHinge::DEFAULT
                    },
                    phases: Cow::Borrowed(STAGE_PHASES),
                }))?;
                let tilted = MeshSample {
                    transform: Transform::from_translation(RECEIVER_OFFSET),
                    ..MeshSample::IDENTITY
                };
                effect.start(EffectOperation::Mesh(MeshRecipe {
                    mesh: MeshAssetId(1),
                    anchor: FRAME,
                    texture: MeshTexture::Capture(CaptureSlot(0)),
                    visual: Some(VisualSlot(1)),
                    motion: Some(MeshMotion::Rotation(HINGE_ROTATION)),
                    animation: MeshAnimation::Tween {
                        ticks: 65,
                        from: tilted.clone(),
                        to: tilted.clone(),
                        color_delay: 0,
                    },
                    ..MeshRecipe::DEFAULT
                }))?;
                // The Gouraud ground stays level while the receiver pitches.
                effect.start(EffectOperation::Mesh(MeshRecipe {
                    mesh: MeshAssetId(2),
                    anchor: FRAME,
                    animation: MeshAnimation::Tween {
                        ticks: 81,
                        from: tilted.clone(),
                        to: tilted,
                        color_delay: 0,
                    },
                    ..MeshRecipe::DEFAULT
                }))?;
            }
            134 => {
                for sound in [0x14f, 0x150, 0x151] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
            }
            164 => {
                // Native amplitude 100 and decay 6 convert at scale 0.01 into 1.0 and 0.06 per tick.
                let decay = ScalarCurve {
                    start: 1.0,
                    linear: -0.06,
                    quadratic: 0.0,
                };
                effect.start(EffectOperation::Camera(
                    ShakeRecipe {
                        ticks: 40,
                        axis: Vec3::NEG_Y,
                        amplitude: decay,
                    }
                    .sample()?,
                ))?;
                for sound in [0x152, 0x153, 0x154] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
                let mut breakup = FragmentRecipe::new(1, 15);
                breakup.texture = MeshTexture::Capture(CaptureSlot(0));
                breakup.snapshot = FragmentSnapshot::Visual {
                    slot: VisualSlot(1),
                };
                // Native triangle X/Z velocity divides by 32; per-update rates convert to per second.
                // Centroids provide radial launch after source quads split into triangles.
                breakup.motion.launch = FragmentLaunch::Radial {
                    rate: BATTLE_RATE / 32.0,
                    vertical: Vec2::new(
                        -199.0 * BATTLE_SCALE * BATTLE_RATE,
                        -10.0 * BATTLE_SCALE * BATTLE_RATE,
                    ),
                };
                breakup.motion.velocity_scale = Vec3::splat(Q12(3840).to_f32());
                breakup.motion.spin_max = Vec3::splat(angular_rate(255.0));
                breakup.release.fade = 15;
                breakup.release.mode = FragmentFade::Switched {
                    additive: 7,
                    intensities: &SECOND_BREAKUP_INTENSITY,
                };
                effect.start(EffectOperation::Fragments(breakup))?;
            }
            204 => effect.start(EffectOperation::RemoveModel(ModelSlot(0)))?,
            _ => {}
        }
        // Two debris pieces fall per tick from age 99 through 162.
        if (99..163).contains(&age) {
            for piece in 0..2 {
                effect
                    .birth((age - 99) * 2 + piece)
                    .start(EffectOperation::Mesh(debris(age - 99)))?;
            }
        }
        for birth in births(age, 164, 6, 1) {
            effect
                .birth(birth)
                .start(EffectOperation::ParticleBurst(ParticleRecipe {
                    facing: Some(ParticleFacing {
                        origin: RECEIVER_OFFSET,
                        axes: Vec3::new(1.0, 0.0, -1.0),
                        // Native tilt -(0x200..0x3ff) converts Q12 turns by TAU / 4096.
                        tilt: Vec2::new(
                            -1023.0 * Angle::RADIANS_PER_UNIT,
                            -512.0 * Angle::RADIANS_PER_UNIT,
                        ),
                    }),
                    ..receiver_smoke(
                        1,
                        0,
                        10,
                        // Native Q12 scale 0x2800..0x4fff converts to dimensionless 2.5..4.99975.
                        SpriteScale::UniformRange {
                            min: Q12(0x2800).to_f32(),
                            max: Q12(0x4fff).to_f32(),
                        },
                        Vec3::new(3.0, 0.0, 3.0),
                    )
                }))?;
        }
        if age == 184 {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= 204))
    }
}
