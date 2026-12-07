//! Plays Super Nova's late Sun, flash, ring and explosion requests on main counters 1013..1376.
//!
//! | Main counter | Draws | Element |
//! | --- | --- | --- |
//! | 1013 | 364 | Two `SUN_X` copies at the world origin with native Euler `(32a, 16a, 0)` and `(32a, -32a, 0)`; `CORONA_2` and `CORONA_3` at the camera-space origin turned by camera-local Z `16a` and `-16a` |
//! | 1021 | 8 | `FLASH_1` with Q12 scale `(sin(128a), cos(128a) * 32 >> 12, 0)`, 1000 native units toward the camera; sounds `0x182` on channel 1 and `0x2e7` on channel 2 |
//! | 1023 | 8 | `RING_1` with Q12 scale `sin(128a) * 0x3000 >> 12`, 1000 native units toward the camera |
//! | 1031 | 6 | Age 1: white screen overlay; other ages: `EXP_1, -, EXP_2, EXP_3, EXP_3, EXP_4` at Q12 scale `0x7f00` |
//!
//! `a` is the worker age. The `SUN_X` Q12 scale is
//! `s(a) = 512 + 18 * max(a - 24, 0)` (6614 at age 363); the coronas use
//! `trunc(s(a) * 0xf80 / 0x1000)`.
//!
//! # Color
//!
//! RGB control `k` keeps `k / 255` of the source color and mixes the rest
//! toward the packed tint, which is black. Both `SUN_X` copies, the flash, the
//! ring and the explosions use control 255. The coronas use raw control 64,
//! which converts to control 128. The explosion at age 4 uses control 0, so it
//! draws in the tint.
//!
//! # Coordinate space
//!
//! The `SUN_X` copies use native rotations composed with the battle view at
//! the stage frame's world origin. The other meshes use camera axes at the
//! camera-space position of the world origin; native camera-local angles
//! convert like world angles because both spaces flip Y and Z against Bevy.
//! A native radial offset of -1000 is 10 Bevy units toward the camera.

use super::stage;
use crate::native::{word, wrap};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Trig, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource},
    recipe::{
        EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe,
        MeshSample, SoundRecipe, SoundVoice,
    },
};

use bevy::prelude::*;
use lifestream_types::SoundChannel;

const FLASH_SOUND: u16 = 0x182;
const FLASH_SECOND_SOUND: u16 = 0x2e7;

/// Sine and cosine routine that this module reproduces.
const TRIG: Trig = Trig::F32Trunc;

/// Identifies `SUN_X` (resource `0x26`, additive) in the `0x5000` range of this task.
pub(super) const SUN_X: usize = 0x5026;

/// Identifies `CORONA_2` (resource `0x15`).
const CORONA_2: usize = 0x5015;

/// Identifies `CORONA_3` (resource `0x16`).
const CORONA_3: usize = 0x5016;

/// Identifies `FLASH_1` (resource `0x0b`).
const FLASH: usize = 0x500b;

/// Identifies `RING_1` (resource `0x1b`).
const RING: usize = 0x501b;

/// Identifies `EXP_1` through `EXP_4` (resources `0x17..=0x1a`).
const EXPLOSIONS: [usize; 4] = [0x5017, 0x5018, 0x5019, 0x501a];

/// Declares `SUN_X` (descriptor flags `0x00b1`, additive) with descriptor multiplier 200.
pub(super) const SUN_X_ASSET: EffectAsset = EffectAsset::Mesh(MeshSource {
    scale: 200.0,
    ..MeshSource::new(
        SUN_X,
        "ff7/data/battle/sun_x.rsd",
        MeshBlend::Fixed(EffectBlend::Additive),
    )
});

/// Declares `CORONA_2` (descriptor flags `0x00b1`, additive) with descriptor multiplier 200.
pub(super) const CORONA_2_ASSET: EffectAsset = EffectAsset::Mesh(MeshSource {
    scale: 200.0,
    ..MeshSource::new(
        CORONA_2,
        "ff7/data/battle/corona_2.rsd",
        MeshBlend::Fixed(EffectBlend::Additive),
    )
});

/// Declares `CORONA_3` (descriptor flags `0x00b1`, additive) with descriptor multiplier 200.
pub(super) const CORONA_3_ASSET: EffectAsset = EffectAsset::Mesh(MeshSource {
    scale: 200.0,
    texture_directory: Some("ff7/data/battle"),
    ..MeshSource::new(
        CORONA_3,
        "ff7/data/battle/corona_3.rsd",
        MeshBlend::Fixed(EffectBlend::Additive),
    )
});

/// Declares `FLASH_1` (descriptor flags `0x00b1`, additive) with descriptor multiplier 100.
pub(super) const FLASH_ASSET: EffectAsset = EffectAsset::Mesh(MeshSource {
    scale: 100.0,
    texture_directory: Some("ff7/data/battle"),
    ..MeshSource::new(
        FLASH,
        "ff7/data/battle/weapon/s_nova/flash_1.rsd",
        MeshBlend::Fixed(EffectBlend::Additive),
    )
});

/// Declares `RING_1` (descriptor flags `0x40b1`, additive).
pub(super) const RING_ASSET: EffectAsset = EffectAsset::Mesh(MeshSource {
    scale: 25.0,
    texture_directory: Some("ff7/data/battle"),
    cull: false,
    ..MeshSource::new(
        RING,
        "ff7/data/battle/weapon/s_nova/ring_1.rsd",
        MeshBlend::Fixed(EffectBlend::Additive),
    )
});

/// Declares `EXP_1` (descriptor flags `0x00b1`, additive).
pub(super) const EXP_1_ASSET: EffectAsset = explosion(0, "ff7/data/battle/weapon/s_nova/exp_1.rsd");

/// Declares `EXP_2` (descriptor flags `0x00b1`, additive).
pub(super) const EXP_2_ASSET: EffectAsset = explosion(1, "ff7/data/battle/weapon/s_nova/exp_2.rsd");

/// Declares `EXP_3` (descriptor flags `0x00b1`, additive).
pub(super) const EXP_3_ASSET: EffectAsset = explosion(2, "ff7/data/battle/weapon/s_nova/exp_3.rsd");

/// Declares `EXP_4` (descriptor flags `0x00b1`, additive).
pub(super) const EXP_4_ASSET: EffectAsset = explosion(3, "ff7/data/battle/exp_4.rsd");

/// Defines the main counter of the four-mesh worker.
const SUN_COUNTER: u32 = 1013;

/// Defines the draw count of the four-mesh worker.
const SUN_DRAWS: i32 = 364;

/// Defines the main counter of the flash.
const FLASH_COUNTER: u32 = 1021;

/// Defines the main counter of the ring.
const RING_COUNTER: u32 = 1023;

/// Defines the draw count of the flash and the ring.
const BURST_DRAWS: i32 = 8;

/// Defines the main counter of the explosion worker.
const EXPLOSION_COUNTER: u32 = 1031;

/// Lists the explosion mesh of each explosion age; age 1 draws the white overlay.
const EXPLOSION_AGES: [Option<usize>; 6] = [Some(0), None, Some(1), Some(2), Some(2), Some(3)];

/// Defines the explosion age that draws in the packed tint.
const TINTED_AGE: u32 = 4;

/// Defines the camera-ray offset of the flash and the ring in Bevy units: native -1000 at 0.01.
const TOWARD_CAMERA: f32 = -10.0;

/// Defines the corona display mix of raw control 64, which keeps `128 / 255` of the source color.
const CORONA_MIX: Vec4 = color::keep(color::modulation(64));

/// Declares explosion mesh `index` of [`EXPLOSIONS`] from its descriptor path.
const fn explosion(index: usize, descriptor: &'static str) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        texture_directory: Some("ff7/data/battle"),
        ..MeshSource::new(
            EXPLOSIONS[index],
            descriptor,
            MeshBlend::Fixed(EffectBlend::Additive),
        )
    })
}

/// Returns the late Sun operations that start on a main counter.
pub(super) fn operations(counter: u32) -> Vec<EffectOperation> {
    match counter {
        SUN_COUNTER => {
            let scale = |age: i32| 512 + 18 * (age - 24).max(0);
            let corona = |sign: i32| {
                (0..SUN_DRAWS)
                    .map(|age| MeshSample {
                        transform: Transform {
                            rotation: euler_yxz(IVec3::new(0, 0, word(sign * 16 * age))),
                            scale: Vec3::splat(
                                f32::from(Q12(scale(age)).mul(0xf80) as i16) / 4096.0,
                            ),
                            ..Transform::IDENTITY
                        },
                        display_mix: CORONA_MIX,
                        ..MeshSample::IDENTITY
                    })
                    .collect::<Vec<_>>()
            };
            vec![
                world_mesh(
                    SUN_X,
                    (0..SUN_DRAWS)
                        .map(|age| (IVec3::new(32 * age, 16 * age, 0), scale(age)))
                        .collect(),
                ),
                world_mesh(
                    SUN_X,
                    (0..SUN_DRAWS)
                        .map(|age| (IVec3::new(32 * age, -32 * age, 0), scale(age)))
                        .collect(),
                ),
                camera_mesh(CORONA_2, corona(1)),
                camera_mesh(CORONA_3, corona(-1)),
            ]
        }
        FLASH_COUNTER => {
            let samples = (0..BURST_DRAWS)
                .map(|age| MeshSample {
                    transform: Transform {
                        scale: Vec3::new(
                            TRIG.sin(Angle(age * 128)).0 as f32,
                            TRIG.cos(Angle(age * 128)).mul(32) as f32,
                            0.0,
                        ) / 4096.0,
                        ..Transform::IDENTITY
                    },
                    radial: TOWARD_CAMERA,
                    ..MeshSample::IDENTITY
                })
                .collect();
            vec![
                // Mode 0x28 plays on channel 1 and mode 0x29 on channel 2.
                EffectOperation::Sound {
                    voice: SoundVoice::Channel(SoundChannel::Channel1),
                    recipe: SoundRecipe::center(FLASH_SOUND),
                },
                EffectOperation::Sound {
                    voice: SoundVoice::Channel(SoundChannel::Channel2),
                    recipe: SoundRecipe::center(FLASH_SECOND_SOUND),
                },
                camera_mesh(FLASH, samples),
            ]
        }
        RING_COUNTER => {
            let samples = (0..BURST_DRAWS)
                .map(|age| MeshSample {
                    transform: Transform::from_scale(Vec3::splat(
                        f32::from(TRIG.sin(Angle(age * 128)).mul(0x3000) as i16) / 4096.0,
                    )),
                    radial: TOWARD_CAMERA,
                    ..MeshSample::IDENTITY
                })
                .collect();
            vec![camera_mesh(RING, samples)]
        }
        _ => {
            let Some(age) = counter.checked_sub(EXPLOSION_COUNTER) else {
                return Vec::new();
            };
            match EXPLOSION_AGES.get(age as usize) {
                Some(Some(index)) => {
                    let Some(asset) = EXPLOSIONS.get(*index) else {
                        return Vec::new();
                    };
                    let tint = if age == TINTED_AGE { 1.0 } else { 0.0 };
                    vec![camera_mesh(
                        *asset,
                        vec![MeshSample {
                            // Q12 scale 0x7f00 is 7.9375.
                            transform: Transform::from_scale(Vec3::splat(Q12(0x7f00).to_f32())),
                            display_mix: Vec4::new(0.0, 0.0, 0.0, tint),
                            ..MeshSample::IDENTITY
                        }],
                    )]
                }
                Some(None) => vec![EffectOperation::ScreenColors(vec![Vec3::ONE].into())],
                None => Vec::new(),
            }
        }
    }
}

/// Builds a mesh at the stage frame's world origin from native Euler angles and Q12 scales per draw.
fn world_mesh(asset: usize, draws: Vec<(IVec3, i32)>) -> EffectOperation {
    let samples = draws
        .into_iter()
        .map(|(angles, scale)| MeshSample {
            transform: Transform {
                // Angles narrow to signed words.
                rotation: euler_yxz(wrap(angles)),
                scale: Vec3::splat(Q12(scale).to_f32()),
                ..Transform::IDENTITY
            },
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(asset),
        anchor: EffectAnchor::frame(stage::FRAME, Vec3::ZERO),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds a mesh in camera axes at the camera-space position of the world origin.
fn camera_mesh(asset: usize, samples: Vec<MeshSample>) -> EffectOperation {
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(asset),
        anchor: EffectAnchor::frame(stage::FRAME, Vec3::ZERO),
        motion: Some(MeshMotion::Camera),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    })
}
