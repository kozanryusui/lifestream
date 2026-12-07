//! Defines Leviathan's water buildup, attached summon camera and travelling wave.
//!
//! [`Leviathan`] gathers water droplets around frame 0, breaks two water shells
//! apart, shows the summon model, follows it with the camera and sends paired
//! waves and the descriptor crest across the arena.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Captures frame 0; picks a camera variant; starts droplets through 44 and the first camera phase. |
//! | 15 | Starts two expanding water shells. |
//! | 60 | Shows Leviathan, starts the pulsing water body through 227 and bursts water; the shells break apart. |
//! | 104 | Follows Leviathan's model point 8 with the camera. |
//! | 149 | Starts the closing camera phase; the waves travel from 150. |
//! | 193 | Removes Leviathan's model. |
//! | 195 | Sweeps the crest across the arena; it bends through the compiled poses over 0..=12 and fades from 33. |
//! | 208 | Plays the closing splash through 227. |
//! | 243 | Returns. |

mod data;

use super::Summon;
use lifestream_battle::authoring::{BATTLE_RATE, BATTLE_SCALE};
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::{angular_rate, spin_rate};
use lifestream_battle::authoring::{
    asset::{
        AtlasSource, AtlasVariant, EffectAsset, MeshMorph, MeshSource, ModelSource, SpriteFrames,
        SpriteSource, SpriteTextures,
    },
    behavior::{births, Branch, EffectBehavior, EffectContext, Flow},
    recipe::{
        AnchorRadial, CameraCommand, CameraMotion, CameraProgramSource, EffectAnchor,
        EffectOperation, FragmentLaunch, FragmentRecipe, FragmentSnapshot, FrameRecipe,
        MeshAnimation, MeshAssetId, MeshKeyframe, MeshRecipe, MeshSample, ModelAssetId,
        ModelRecipe, ModelSlot, ParticleDistribution, ParticleRecipe, PointSelection, RadialBurst,
        SoundRecipe, SoundVoice, SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback,
        SpriteRecipe, SpriteScale, VectorSpread, VisualSlot,
    },
    schema::{EffectScript, EffectScriptEntry},
};
use lifestream_render::model::ModelDepth;

use anyhow::Result;
use bevy::prelude::*;
use lifestream_types::SoundChannel;
use rand::RngExt;
use std::borrow::Cow;
use std::ops::Range;

/// Declares Leviathan's action entry, framed between the invocation and the source actor.
pub(crate) static LEVIATHAN: EffectScript = EffectScript {
    name: "leviathan",
    assets: Leviathan::ASSETS,
    entries: &EffectScriptEntry::start(&Summon::new(Leviathan { alternate: false })),
};

/// Plays Leviathan's water buildup, attached camera and travelling wave.
///
/// Frame 0 projects the invocation onto the world Z axis and faces along the signed
/// world Z direction toward source actor 0. Every placement uses that frame.
#[derive(Clone, Copy)]
pub(crate) struct Leviathan {
    /// Invocation-owned camera variant drawn at age 0; set selects the alternate programs.
    ///
    /// Random bit `0x100` set selects [`OPENING_CAMERA`], [`FOLLOW_CAMERA`] and
    /// [`CLOSING_CAMERA`]; clear selects their alternates.
    pub alternate: bool,
}

impl Leviathan {
    /// Declares the summon model, water meshes, opaque and additive crest morphs, droplet atlas and splash bank.
    pub(crate) const ASSETS: &'static [EffectAsset] = &[
        EffectAsset::Model(ModelSource {
            asset: ModelAssetId(0),
            prefix: "ff7/data/battle/rivadat",
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            ..MeshSource::new(
                0,
                "ff7/data/battle/summon/riva/water_1.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            ..MeshSource::new(
                1,
                "ff7/data/battle/wave_1.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 100.0,
            ..MeshSource::new(
                2,
                "ff7/data/battle/wave_22.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 500.0,
            ..MeshSource::new(
                3,
                "ff7/data/battle/test.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 150.0,
            morph: Some(MeshMorph::Cycle(&CREST_CYCLE)),
            ..MeshSource::new(
                4,
                "ff7/data/battle/108.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 150.0,
            morph: Some(MeshMorph::Cycle(&CREST_CYCLE)),
            ..MeshSource::new(
                5,
                "ff7/data/battle/108.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        EffectAsset::Atlas(AtlasSource {
            texture: "ff7/data/battle/water.tex",
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
            origin: Vec2::new(-3.0, 3.0),
            size: Vec2::splat(6.0),
            uv_size: Vec2::new(48.0, 48.0),
            variants: &[AtlasVariant {
                asset: SpriteAssetId(0),
                frames: &[[128, 0]],
            }],
            // The converted texture supplies the droplet in its sole palette row.
            palettes: &[0],
        }),
        EffectAsset::Sprite(SpriteSource::new(
            1,
            "ff7/data/battle/wavehit.s",
            SpriteTextures::Single("ff7/data/battle/wavehit.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Additive,
        )),
    ];
}

/// Defines frame 0's origin.
const FRAME: EffectAnchor = EffectAnchor::frame(0, Vec3::ZERO);

/// Defines the water center 20 world units above frame 0.
const WATER: EffectAnchor = EffectAnchor::frame(0, Vec3::new(0.0, 20.0, 0.0));

/// Defines the pulsing water body origin 2 world units above frame 0.
///
/// Its fixed matrix holds native translation `(0, -200, 0)`, so Bevy Y is
/// `-(-200) * 0.01 = 2.0`.
const WATER_BODY: EffectAnchor = EffectAnchor::frame(0, Vec3::new(0.0, 2.0, 0.0));

/// Defines the opening camera phase that random bit `0x100` selects, in frame-local Bevy axes.
const OPENING_CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 104,
    commands: &[
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-20.0, 5.0, -150.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 10.0, 0.0))),
        CameraCommand::eye(CameraMotion::Hold(74)),
        CameraCommand::focus(CameraMotion::Hold(74)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-10.0, 25.0, -45.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 24.0, -15.0))),
        CameraCommand::eye(CameraMotion::Hold(20)),
        CameraCommand::focus(CameraMotion::Hold(20)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-100.0, 20.0, 20.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 10.0, -25.0))),
        CameraCommand::eye(CameraMotion::Hold(10)),
        CameraCommand::focus(CameraMotion::Hold(10)),
        CameraCommand::End,
    ],
};

/// Defines the camera phase that follows Leviathan's model point 8 when random bit `0x100` is set.
const FOLLOW_CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: EffectAnchor::model(0, PointSelection::Index(8)),
    follow: true,
    ticks: 45,
    commands: &[
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-100.0, -3.0, 0.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, -3.0, 0.0))),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 30,
            target: Vec3::new(-10.0, -3.0, -30.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(45)),
        CameraCommand::eye(CameraMotion::Hold(15)),
        CameraCommand::End,
    ],
};

/// Defines the closing camera phase that random bit `0x100` selects, in frame-local Bevy axes.
const CLOSING_CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 93,
    commands: &[
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 4.0, -150.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 10.0, 50.0))),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 45,
            target: Vec3::new(0.0, 4.0, -150.0),
        }),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 45,
            target: Vec3::new(0.0, 20.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-30.0, 30.0, 20.0))),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(-10.0, 0.0, -30.0))),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 13,
            target: Vec3::new(-150.0, 100.0, 0.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(13)),
        CameraCommand::eye(CameraMotion::Hold(35)),
        CameraCommand::focus(CameraMotion::Hold(35)),
        CameraCommand::End,
    ],
};

/// Defines the opening camera phase used when random bit `0x100` is clear, in frame-local Bevy axes.
///
/// Native (x, y, z) becomes Bevy (x, -y, -z), scaled by 0.01. The eye moves
/// back from the water's right side.
const ALTERNATE_OPENING_CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 104,
    commands: &[
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 10.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(20.0, 10.0, -50.0))),
        CameraCommand::focus(CameraMotion::Hold(74)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 74,
            target: Vec3::new(40.0, 5.0, -150.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 24.0, -15.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(30.0, 6.0, -25.0))),
        CameraCommand::focus(CameraMotion::Hold(20)),
        CameraCommand::eye(CameraMotion::Hold(20)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 10.0, -25.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-50.0, 5.0, 100.0))),
        CameraCommand::focus(CameraMotion::Hold(10)),
        CameraCommand::eye(CameraMotion::Hold(10)),
        CameraCommand::End,
    ],
};

/// Defines the camera phase that follows Leviathan's model point 8 when random bit `0x100` is clear.
const ALTERNATE_FOLLOW_CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: EffectAnchor::model(0, PointSelection::Index(8)),
    follow: true,
    ticks: 45,
    commands: &[
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, -3.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(100.0, -3.0, 0.0))),
        CameraCommand::focus(CameraMotion::Hold(45)),
        CameraCommand::eye(CameraMotion::Distance {
            ticks: 30,
            target: Vec3::new(30.0, -3.0, -20.0),
        }),
        CameraCommand::eye(CameraMotion::Hold(15)),
        CameraCommand::End,
    ],
};

/// Defines the closing camera phase used when random bit `0x100` is clear, in frame-local Bevy axes.
///
/// Native (x, y, z) becomes Bevy (x, -y, -z), scaled by 0.01. The eye ends
/// high behind the arena.
const ALTERNATE_CLOSING_CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 93,
    commands: &[
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 10.0, 50.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-10.0, 4.0, -150.0))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 45,
            target: Vec3::new(0.0, 20.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 45,
            target: Vec3::new(10.0, 4.0, -150.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 10.0, -20.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(20.0, 15.0, -80.0))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 13,
            target: Vec3::new(0.0, 5.0, -60.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 13,
            target: Vec3::new(-20.0, 150.0, -190.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(35)),
        CameraCommand::eye(CameraMotion::Hold(35)),
        CameraCommand::End,
    ],
};

/// Builds the pulsing water body that lasts 168 ticks.
///
/// Native Q12 scale is `0x1000 + (sin((age & 63) << 6) >> 5)`: a 64-tick sine
/// pulse with amplitude `1 / 32`. The sine is a Q12 value of a Q12 angle.
fn water_body() -> MeshRecipe {
    let samples = (0..168)
        .map(|age: i32| {
            let angle = Angle((age & 63) << 6).radians();
            let sine = Q12::from_f32_round(angle.sin()).0;
            MeshSample::scaled(Q12(0x1000 + (sine >> 5)).to_f32())
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: MeshAssetId(3),
        anchor: WATER_BODY,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Defines the water burst when Leviathan appears.
const BURST: ParticleRecipe = ParticleRecipe {
    sprite: SpriteRecipe {
        anchor: WATER,
        scale: SpriteScale::uniform(0.375),
        playback: SpritePlayback::Hold {
            frame: SpriteChoice::Fixed(0),
            ticks: 45,
        },
        color: SpriteColor::Fade {
            from: Vec4::ONE,
            to: Vec4::new(0.0, 0.0, 0.0, 1.0),
            start: 25,
            end: 44,
        },
        ..SpriteRecipe::DEFAULT
    },
    count: 100,
    distribution: ParticleDistribution::Radial(RadialBurst {
        radius: Vec2::new(0.0, 15.0),
        height: Vec2::new(-15.0, 15.0),
        extent: 0.0,
        speed: Vec2::new(30.0, 110.0),
        vertical: Vec2::new(-80.0, 80.0),
    }),
    // Native gravity 12 per update² points down.
    acceleration: Vec3::new(0.0, -12.0 * BATTLE_SCALE * BATTLE_RATE * BATTLE_RATE, 0.0),
    velocity_scale: Vec3::new(0.875, 1.0, 0.875),
    ..ParticleRecipe::DEFAULT
};

/// Defines a pair of droplets that converge on the water center.
const DROPLETS: ParticleRecipe = ParticleRecipe {
    sprite: SpriteRecipe {
        anchor: WATER,
        playback: SpritePlayback::Hold {
            frame: SpriteChoice::Fixed(0),
            ticks: 14,
        },
        scale: SpriteScale::uniform(0.5),
        color: SpriteColor::gray(0.5),
        ..SpriteRecipe::DEFAULT
    },
    count: 2,
    distribution: ParticleDistribution::Radial(RadialBurst {
        radius: Vec2::new(30.0, 45.0),
        height: Vec2::new(-15.0, 15.0),
        extent: 0.0,
        speed: Vec2::new(-100.0, -65.0),
        vertical: Vec2::new(-15.0, 15.0),
    }),
    ..ParticleRecipe::DEFAULT
};

/// Defines an expanding water shell that publishes its pose to a visual slot.
///
/// `slot` selects the visual slot; `sign` mirrors the spin; `scale` is the
/// dimensionless birth and final scale.
fn shell(slot: usize, sign: f32, scale: (f32, f32)) -> MeshRecipe {
    let tint = Vec4::new(0.0, 0.0, 0.0, 0.4);
    MeshRecipe {
        anchor: WATER,
        visual: Some(VisualSlot(slot)),
        // Native X, Y and Z turn by 16, 32 and 64 per update.
        spin: spin_rate(Vec3::new(16.0, 32.0, 64.0) * sign),
        animation: MeshAnimation::Tween {
            ticks: 45,
            from: MeshSample {
                display_mix: tint,
                ..MeshSample::scaled(scale.0)
            },
            to: MeshSample {
                display_mix: tint,
                ..MeshSample::scaled(scale.1)
            },
            color_delay: 0,
        },
        ..MeshRecipe::DEFAULT
    }
}

/// Breaks a water shell's current pose into faces that drift from their centroid.
fn shell_breakup(slot: usize) -> FragmentRecipe {
    let mut breakup = FragmentRecipe::new(0, 20);
    breakup.snapshot = FragmentSnapshot::Visual {
        slot: VisualSlot(slot),
    };
    breakup.motion.launch = FragmentLaunch::Centroid {
        rate: Vec3::splat(15.0),
        shape: None,
        min: Vec3::ZERO,
        max: Vec3::ZERO,
    };
    breakup.release.fade = 20;
    breakup
}

/// Defines a travelling wave that rises from below the arena toward frame 0.
///
/// `mesh` selects the wave mesh, `height` its final frame-local Y and `spin` its
/// X angular velocity in radians per second.
fn wave(mesh: usize, height: f32, spin: f32) -> MeshRecipe {
    MeshRecipe {
        mesh: MeshAssetId(mesh),
        anchor: FRAME,
        spin: Vec3::new(spin, 0.0, 0.0),
        animation: MeshAnimation::Keyframes {
            ticks: 45,
            frames: Cow::Owned(vec![
                MeshKeyframe {
                    tick: 0,
                    sample: MeshSample {
                        transform: Transform::from_xyz(0.0, -40.96, 50.0),
                        ..MeshSample::IDENTITY
                    },
                },
                MeshKeyframe {
                    tick: 44,
                    sample: MeshSample {
                        transform: Transform::from_xyz(0.0, height, 14.8),
                        ..MeshSample::IDENTITY
                    },
                },
            ]),
        },
        ..MeshRecipe::DEFAULT
    }
}

/// Lists the crest's deformation shapes: each compiled pose `1..=7` halfway from pose 0.
///
/// Each shape index moves by `trunc((pose - pose_0) * 0.5)` native units from
/// pose 0. The shapes keep native axes after the descriptor multiplier.
static CREST_SHAPES: [[[i16; 3]; 480]; 7] = {
    let mut shapes = [[[0; 3]; 480]; 7];
    let mut shape = 0;
    while shape < 7 {
        let mut index = 0;
        while index < 480 {
            let mut axis = 0;
            while axis < 3 {
                let base = data::CREST_POSES[0][index][axis] as i32;
                let target = data::CREST_POSES[shape + 1][index][axis] as i32;
                // Integer division truncates toward zero, as the native float-to-short conversion does.
                shapes[shape][index][axis] = (base + (target - base) / 2) as i16;
                axis += 1;
            }
            index += 1;
        }
        shape += 1;
    }
    shapes
};

/// Lists [`CREST_SHAPES`] for the crest mesh's shape cycle.
static CREST_CYCLE: [&[[i16; 3]]; 7] = [
    &CREST_SHAPES[0],
    &CREST_SHAPES[1],
    &CREST_SHAPES[2],
    &CREST_SHAPES[3],
    &CREST_SHAPES[4],
    &CREST_SHAPES[5],
    &CREST_SHAPES[6],
];

/// Builds ages `ages` of the crest that bends and sweeps across the arena over 48 ticks.
///
/// Native placement `(0, -200, -15000 + 500 * age)` with Q12 scale `0x800`
/// converts to Bevy `(0, 2, 150 - 5 * age)` and scale 0.5. Even ages `0..=12`
/// select shape `age / 2` of [`CREST_SHAPES`]; odd ages keep the previous
/// shape and later ages keep the last one. Through age 32 the crest draws
/// opaque with mesh 4; from age 33 mesh 5 draws it additive and fades it out
/// by `(age - 33) * 0x1000 / 15`.
fn crest(mesh: usize, ages: Range<i32>) -> MeshRecipe {
    let samples = ages
        .map(|age: i32| MeshSample {
            transform: Transform::from_xyz(0.0, 2.0, 150.0 - 5.0 * age as f32)
                .with_scale(Vec3::splat(0.5)),
            shape: (age.min(12) / 2) as f32,
            opacity: 1.0 - Q12::ratio((age - 33).max(0), 15).to_f32(),
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: MeshAssetId(mesh),
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

impl EffectBehavior for Leviathan {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            // Random bit 0x100 selects the programs; a coin flip draws them with the same odds.
            self.alternate = context.random.random_bool(0.5);
        }
        let mut effect = context.branch(None, 0);
        if age == 0 {
            // Native center offset 5000 becomes 50 world units along the captured heading.
            effect.start(EffectOperation::CaptureFrame(FrameRecipe::along_z(
                0,
                EffectAnchor::INVOCATION,
                EffectAnchor::source(PointSelection::Index(0)),
                50.0,
            )))?;
        }
        match age {
            0 => effect.start(EffectOperation::Sound {
                voice: SoundVoice::Channel(SoundChannel::Channel3),
                recipe: SoundRecipe::center(19),
            })?,
            105 => {
                effect.start(EffectOperation::sound(SoundRecipe::center(14)))?;
                effect.start(EffectOperation::Sound {
                    voice: SoundVoice::Channel(SoundChannel::Channel2),
                    recipe: SoundRecipe::center(17),
                })?;
            }
            _ => {}
        }
        match age {
            60 => {
                effect.start(EffectOperation::Model(ModelRecipe {
                    asset: ModelAssetId(0),
                    slot: ModelSlot(0),
                    ticks: 133,
                    anchor: FRAME,
                    transform: Transform::from_rotation(Quat::from_xyzw(0.0, 1.0, 0.0, 0.0)),
                    ..ModelRecipe::DEFAULT
                }))?;
                effect.start(EffectOperation::Mesh(water_body()))?;
                for _ in 0..3 {
                    effect.start(EffectOperation::ParticleBurst(BURST))?;
                }
            }
            193 => effect.start(EffectOperation::RemoveModel(ModelSlot(0)))?,
            _ => {}
        }
        if age >= 208 {
            self.splash(context, age - 208)?;
        }
        let mut effect = context.branch(None, 0);
        for birth in births(age, 0, 45, 1) {
            effect
                .birth(birth)
                .start(EffectOperation::ParticleBurst(DROPLETS))?;
        }
        match age {
            15 => {
                effect.start(EffectOperation::Mesh(shell(0, 1.0, (0.375, 1.4707031))))?;
                effect.start(EffectOperation::Mesh(shell(1, -1.0, (0.5, 1.9609375))))?;
            }
            60 => {
                effect.start(EffectOperation::Fragments(shell_breakup(0)))?;
                effect.start(EffectOperation::Fragments(shell_breakup(1)))?;
            }
            150 => {
                effect.start(EffectOperation::Mesh(wave(1, -0.04, angular_rate(-64.0))))?;
                effect.start(EffectOperation::Mesh(wave(2, 0.94, 0.0)))?;
            }
            195 => effect.start(EffectOperation::Mesh(crest(4, 0..33)))?,
            228 => effect.start(EffectOperation::Mesh(crest(5, 33..48)))?,
            _ => {}
        }
        let camera = match (age, self.alternate) {
            (0, false) => Some(OPENING_CAMERA),
            (0, true) => Some(ALTERNATE_OPENING_CAMERA),
            (104, false) => Some(FOLLOW_CAMERA),
            (104, true) => Some(ALTERNATE_FOLLOW_CAMERA),
            (149, false) => Some(CLOSING_CAMERA),
            (149, true) => Some(ALTERNATE_CLOSING_CAMERA),
            _ => None,
        };
        if let Some(camera) = camera {
            effect.start(EffectOperation::WordCamera(camera.load()?))?;
        }
        Ok(Flow::until(age >= 243))
    }
}

impl Leviathan {
    /// Plays the closing splash at splash age `age`, one burst per tick for 20 ticks.
    ///
    /// Splash age 0 reveals each result recipient.
    fn splash(&self, context: &mut EffectContext, age: u32) -> Result<()> {
        for recipient in 0..context.recipients {
            let mut branch = context.branch(Some(recipient), 0);
            if age == 0 {
                branch.start(EffectOperation::RevealRecipient)?;
            }
            for birth in births(age, 0, 20, 1) {
                splash(&mut branch, birth)?;
            }
        }
        Ok(())
    }
}

/// Starts a splash burst toward the camera on a six-unit ring eight units above the recipient's attachment point.
fn splash(branch: &mut Branch<'_>, birth: u32) -> Result<()> {
    branch
        .birth(birth)
        .start(EffectOperation::ParticleBurst(ParticleRecipe {
            sprite: SpriteRecipe {
                assets: SpriteChoice::Fixed(SpriteAssetId(1)),
                anchor: EffectAnchor {
                    radial: AnchorRadial::Fixed { distance: -5.0 },
                    ..EffectAnchor::recipient(PointSelection::Attachment(0))
                },
                scale: SpriteScale::uniform(2.0),
                ..SpriteRecipe::DEFAULT
            },
            distribution: ParticleDistribution::Independent {
                position: VectorSpread::HorizontalRing {
                    radius: 6.0,
                    step: 0.0,
                    height: 8.0,
                },
                velocity: VectorSpread::Fixed { value: Vec3::ZERO },
            },
            ..ParticleRecipe::DEFAULT
        }))
}
