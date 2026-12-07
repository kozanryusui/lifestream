//! Defines Fat Chocobo's fall, ground shadow, impact ring, smoke and camera shake.
//!
//! [`FatChocobo`] plays Choco/Mog's alternate outcome. The summon model drops
//! from above the recipients onto frame 0 while its shadow grows on the ground.
//! The landing starts a ring, a smoke burst and a camera shake. Runtime
//! controllers own the model, meshes, sprites, camera and backdrop.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Captures frame 0; starts the camera program, which ends at 105. |
//! | 1 | Sounds; starts the ground shadow through 90. |
//! | 30 | Shows the model 100 units above frame 0. |
//! | 31 | The model falls through 45; a black viewport rectangle hides everything beyond native view depth 8389 through 42. |
//! | 46 | Starts the ring through 60, smoke bursts through 51 and the shake through 75. |
//! | 76 | The model fades out; it is removed after 90. |
//! | 91 | Reveals result recipients and returns. |
//!
//! The ground shadow is the stage host's shadow mesh with black vertices of
//! alpha `0x60` under half-alpha blending. It only grows in X/Z: the game's fade
//! word scales black vertex RGB and leaves it unchanged.

use super::Summon;
use lifestream_battle::authoring::{color, BATTLE_RATE, BATTLE_SCALE};
use lifestream_fixed::Q12;

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::{
    asset::{
        EffectAsset, MeshSource, ModelSource, SpriteFrames, SpriteSource, SpriteTableSource,
        SpriteTextures,
    },
    behavior::{births, EffectBehavior, EffectContext, Flow},
    recipe::{
        ArenaFadeRecipe, ArenaTarget, CameraCommand, CameraMotion, CameraOffset,
        CameraProgramSource, CameraRecipe, EffectAnchor, EffectOperation, FrameRecipe,
        MeshAnimation, MeshAssetId, MeshRecipe, MeshSample, ModelAssetId, ModelRecipe, ModelShade,
        ModelSlot, MotionFacing, MotionPath, MotionPhase, ParticleDistribution, ParticleIntegrator,
        ParticleRecipe, PointSelection, RadialBurst, SoundRecipe, SoundVoice, SpriteRecipe,
        SpriteScale,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;
use std::borrow::Cow;

/// Declares Fat Chocobo's action entry, framed between the invocation and the source actor.
pub(crate) static FAT_CHOCOBO: EffectScript = EffectScript {
    name: "fat-chocobo",
    assets: FatChocobo::ASSETS,
    entries: &EffectScriptEntry::start(&Summon::new(FatChocobo {})),
};

/// Plays Fat Chocobo's fall, shadow, ring, smoke and camera shake.
///
/// Frame 0 projects the invocation onto the world Z axis and faces along the signed
/// world Z direction toward source actor 0. Every placement uses that frame.
#[derive(Clone)]
pub(crate) struct FatChocobo {}

/// Defines the view distance of the black rectangle in Bevy units.
///
/// The rectangle uses screen depth `0x3f795810` (0.974005). The battle
/// projection with near plane `n = 250` and far plane `f = 64000` maps view
/// distance `d` to depth `f / (f - n) * (1 - n / d)`, so
/// `d = f * n / (f - 0.974005 * (f - n))`, about 8389 native units or 83.89
/// Bevy units. The mapping assumes the standard perspective depth range.
const OVERLAY_DEPTH: f32 = 83.89;

/// Identifies the impact ring mesh.
const RING: MeshAssetId = MeshAssetId(0);

/// Identifies the ground shadow mesh.
const SHADOW: MeshAssetId = MeshAssetId(1);

impl FatChocobo {
    /// Declares the summon model, the ring and shadow meshes and the smoke bank.
    pub(crate) const ASSETS: &'static [EffectAsset] = &[
        EffectAsset::Model(ModelSource {
            asset: ModelAssetId(0),
            prefix: "ff7/data/battle/debcyoda",
        }),
        // Descriptor parameter 0xc8 scales the ring geometry by 200.
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                RING.0,
                "ff7/data/battle/summon/choco2/ring_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Shadow(SHADOW),
        // Each smoke table draws its group with the next palette row, rows 0 through 15.
        EffectAsset::Sprite(SpriteSource::new(
            0,
            "ff7/data/battle/summon/choco2/smoke_x1.s",
            SpriteTextures::Single("ff7/data/battle/debucho.tex"),
            SpriteFrames::Appended(&[
                (
                    SpriteTableSource::File("ff7/data/battle/summon/choco2/smoke_x2.s"),
                    1,
                ),
                (
                    SpriteTableSource::File("ff7/data/battle/summon/choco2/smoke_x3.s"),
                    2,
                ),
                (
                    SpriteTableSource::File("ff7/data/battle/summon/choco2/smoke_x4.s"),
                    3,
                ),
                (
                    SpriteTableSource::File("ff7/data/battle/summon/choco2/smoke_x5.s"),
                    4,
                ),
                (
                    SpriteTableSource::File("ff7/data/battle/summon/choco2/smoke_x6.s"),
                    5,
                ),
                (
                    SpriteTableSource::File("ff7/data/battle/summon/choco2/smoke_x7.s"),
                    6,
                ),
                (
                    SpriteTableSource::File("ff7/data/battle/summon/choco2/smoke_x8.s"),
                    7,
                ),
                (
                    SpriteTableSource::File("ff7/data/battle/summon/choco2/smoke_x9.s"),
                    8,
                ),
                (
                    SpriteTableSource::File("ff7/data/battle/summon/choco2/smoke_10.s"),
                    9,
                ),
                (
                    SpriteTableSource::File("ff7/data/battle/summon/choco2/smoke_11.s"),
                    10,
                ),
                (
                    SpriteTableSource::File("ff7/data/battle/summon/choco2/smoke_12.s"),
                    11,
                ),
                (
                    SpriteTableSource::File("ff7/data/battle/summon/choco2/smoke_13.s"),
                    12,
                ),
                (
                    SpriteTableSource::File("ff7/data/battle/summon/choco2/smoke_14.s"),
                    13,
                ),
                (
                    SpriteTableSource::File("ff7/data/battle/summon/choco2/smoke_15.s"),
                    14,
                ),
                (
                    SpriteTableSource::File("ff7/data/battle/summon/choco2/smoke_16.s"),
                    15,
                ),
            ]),
            EffectBlend::Additive,
        )),
    ];
}

/// Defines frame 0's origin.
const FRAME: EffectAnchor = EffectAnchor::frame(0, Vec3::ZERO);

/// Defines the model's appearance point 100 units above frame 0.
///
/// Native effect Y -10000 converts to Bevy local Y 100 at scale 0.01.
const DROP: Vec3 = Vec3::new(0.0, 100.0, 0.0);

/// Defines the model's landing point after fifteen falls of 666.
///
/// Native Y `-10000 + 15 * 666 = -10` converts to Bevy local Y 0.1.
const LANDING: Vec3 = Vec3::new(0.0, 0.1, 0.0);

/// Defines the camera program in frame-local Bevy axes, lasting 105 ticks.
///
/// Native `(x, y, z)` becomes Bevy `(x, -y, -z)` at scale 0.01. The views
/// change at ticks 0, 30, 42 and 90. A set keeps the lane clock that a hold
/// started, so the eye and focus lanes change view in alternate commands. The
/// program opens with a zero-duration publication wait on each lane, which
/// leaves both lanes unchanged and is omitted.
const CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 105,
    commands: &[
        CameraCommand::focus(CameraMotion::Set(Vec3::ZERO)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-40.0, 40.0, 40.0))),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 30,
            target: Vec3::new(-80.0, 80.0, 80.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(30)),
        CameraCommand::eye(CameraMotion::Hold(30)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 100.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-50.0, 0.0, 25.0))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 12,
            target: Vec3::new(0.0, 80.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Hold(12)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 10.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(130.0, 150.0, 130.0))),
        CameraCommand::focus(CameraMotion::Hold(48)),
        CameraCommand::eye(CameraMotion::Hold(48)),
        CameraCommand::focus(CameraMotion::Set(Vec3::ZERO)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-100.0, 50.0, 50.0))),
        CameraCommand::focus(CameraMotion::Hold(15)),
        CameraCommand::eye(CameraMotion::Hold(15)),
        CameraCommand::End,
    ],
};

impl EffectBehavior for FatChocobo {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut effect = context.branch(None, 0);
        match age {
            0 => {
                effect.start(EffectOperation::CaptureFrame(FrameRecipe::along_z(
                    0,
                    EffectAnchor::INVOCATION,
                    EffectAnchor::source(PointSelection::Index(0)),
                    0.0,
                )))?;
                effect.start(EffectOperation::WordCamera(CAMERA.load()?))?;
            }
            1 => {
                for sound in [507, 508, 509] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
                effect.start(EffectOperation::Mesh(shadow()))?;
            }
            30 => effect.start(EffectOperation::Model(model()))?,
            31 => effect.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Borrowed(&[1.0; 12]),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Backdrop {
                    extent: ArenaTarget::VIEWPORT,
                    depth: Some(OVERLAY_DEPTH),
                },
            })?,
            46 => {
                // Ring scale `0x1000 + ((age * 0x1000 / 15) * 0x5000 >> 12)` grows
                // linearly; the fade stays zero for ten ticks and rises over five.
                let ring = (0..15u8)
                    .map(f32::from)
                    .map(|age| MeshSample {
                        transform: Transform::from_scale(Vec3::splat(1.0 + 5.0 * (age / 15.0))),
                        opacity: 1.0 - ((age - 9.0) / 5.0).max(0.0),
                        ..MeshSample::IDENTITY
                    })
                    .collect::<Vec<_>>();
                effect.start(EffectOperation::Mesh(MeshRecipe {
                    mesh: RING,
                    anchor: FRAME,
                    animation: MeshAnimation::Samples(ring.into()),
                    ..MeshRecipe::DEFAULT
                }))?;
                // Even ticks raise eye and focus by `500 - age * 500 / 30` native
                // units; odd ticks leave them unchanged. Native -Y is Bevy +Y.
                let samples = (0..30u16)
                    .map(|age| {
                        let lift = if age % 2 == 0 {
                            f32::from(500 - age * 500 / 30) * BATTLE_SCALE
                        } else {
                            0.0
                        };
                        CameraOffset {
                            eye: Vec3::new(0.0, lift, 0.0),
                            focus: Vec3::new(0.0, lift, 0.0),
                            turn: Quat::IDENTITY,
                        }
                    })
                    .collect::<Vec<_>>();
                effect.start(EffectOperation::Camera(CameraRecipe {
                    ticks: 30,
                    samples: Cow::Owned(samples),
                }))?;
            }
            _ => {}
        }
        // Fifteen puffs per tick spread outward from a 35-unit circle around frame 0.
        for birth in births(age, 46, 6, 1) {
            effect
                .birth(birth)
                .start(EffectOperation::ParticleBurst(ParticleRecipe {
                    sprite: SpriteRecipe {
                        anchor: FRAME,
                        // Native Q12 scale 0x4000..0x7fff converts to 4..8.
                        scale: SpriteScale::UniformRange {
                            min: Q12(0x4000).to_f32(),
                            max: Q12(0x7fff).to_f32(),
                        },
                        ..SpriteRecipe::DEFAULT
                    },
                    count: 15,
                    distribution: ParticleDistribution::Radial(RadialBurst {
                        // Native radius 3500 converts to 35.
                        radius: Vec2::splat(35.0),
                        height: Vec2::ZERO,
                        extent: 0.0,
                        // Native radial speed 100..299 and rise 50..149 per update
                        // convert by 0.01 * 30; native -Y is Bevy +Y.
                        speed: Vec2::new(100.0, 299.0) * BATTLE_SCALE * BATTLE_RATE,
                        vertical: Vec2::new(50.0, 149.0) * BATTLE_SCALE * BATTLE_RATE,
                    }),
                    // Native damping 0xf00 / 0x1000 and rise gain 0x1100 / 0x1000 follow each move.
                    velocity_scale: Vec3::new(
                        Q12(0xf00).to_f32(),
                        Q12(0x1100).to_f32(),
                        Q12(0xf00).to_f32(),
                    ),
                    integrator: ParticleIntegrator::PositionFirst,
                    ..ParticleRecipe::DEFAULT
                }))?;
        }
        if age == 91 {
            context.reveal_recipients()?;
            return Ok(Flow::Return);
        }
        Ok(Flow::Running)
    }
}

/// Builds the ground shadow that grows under the falling model for ninety ticks.
///
/// Ticks 0..44 grow the X/Z scale `0x1000 + (age * 0x1000 / 45) * 0x6000 >> 12`;
/// ticks 45..89 hold scale `0x6000`. The game's fade word only scales vertex
/// RGB, and the shadow vertices are black, so the shadow keeps its vertex
/// alpha throughout. Its Y scale is zero, but every vertex lies at Y zero.
fn shadow() -> MeshRecipe {
    let samples = (0..90i32)
        .map(|age| {
            let scale = if age < 45 {
                0x1000 + Q12::ratio(age, 45).mul(0x6000)
            } else {
                0x6000
            };
            let scale = Q12(scale).to_f32();
            MeshSample {
                transform: Transform::from_scale(Vec3::new(scale, 1.0, scale)),
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: SHADOW,
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds the summon model's drop, fifteen-tick fall and closing fade.
///
/// The model appears at age 30 and falls 666 native units per update from age
/// 31. The 61-tick lifetime ends after age 90. From age 76 the model draws
/// additively and fades by `n * 0x1000 / 15`, `n = age - 76`; the fade reaches
/// `14 / 15` on age 90.
fn model() -> ModelRecipe {
    let shades = (0..61)
        .map(|age: i32| {
            if age < 46 {
                return ModelShade {
                    tint: Vec4::ZERO,
                    additive: false,
                };
            }
            let fade = Q12::ratio(age - 46, 15).0;
            // Native fade control is 255 - (fade >> 4), the color level the model keeps.
            ModelShade {
                tint: color::keep(color::inverse_level(fade)),
                additive: true,
            }
        })
        .collect::<Vec<_>>();
    ModelRecipe {
        asset: ModelAssetId(0),
        slot: ModelSlot(0),
        ticks: 61,
        anchor: EffectAnchor::frame(0, DROP),
        motion: Some(MotionPath {
            target: EffectAnchor::frame(0, LANDING),
            offset: Vec3::ZERO,
            facing: MotionFacing::Fixed,
            phases: Cow::Owned(vec![
                MotionPhase {
                    ticks: 1,
                    travel: 0.0,
                    velocity: Vec3::ZERO,
                    acceleration: Vec3::ZERO,
                },
                MotionPhase {
                    ticks: 15,
                    travel: 1.0 / 15.0,
                    velocity: Vec3::ZERO,
                    acceleration: Vec3::ZERO,
                },
                MotionPhase {
                    ticks: 45,
                    travel: 0.0,
                    velocity: Vec3::ZERO,
                    acceleration: Vec3::ZERO,
                },
            ]),
        }),
        shades: Cow::Owned(shades),
        ..ModelRecipe::DEFAULT
    }
}
