//! Defines Neo Bahamut's lifted arena, sky, descent, breath and collapse.
//!
//! [`NeoBahamut`] captures the arena into an image, lifts a receiver that
//! carries the image into the sky together with the enemies, opens the sky
//! around them and lowers the summon model. The model breathes onto the
//! receiver, which breaks apart while the enemies fall back. Runtime
//! controllers own the model, meshes, fragments, staged enemies, camera and
//! arena fade.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Captures frame 0; starts the 579-tick camera program. |
//! | 4 | Captures the arena image. |
//! | 5 | Sounds; shakes the camera for 20 ticks; starts dark electrical sprites on the receiver rim through 49. |
//! | 10 | Darkens the arena to half black over 25 ticks. |
//! | 25 | Lifts the receiver and the enemies; shakes the camera for 45 ticks; starts 16 smoke sprites on the rim over 25..28 and early rocks below the receiver through 144. The receiver brightens from the arena darkening over 45 ticks. |
//! | 68 | Hides the stage through 558; the background shows black. |
//! | 69 | The camera narrows to focal length 96, widens to 256 at 169 and returns to 512 at 224. |
//! | 70 | Shows `SKY_C` through 114 and the camera-local `MASK` ring through 169. |
//! | 85 | Opens four `SKY_A` copies, two opaque and two additive, and the blue sky rectangle behind them through 169. |
//! | 100 | Starts eleven light lines through 153. |
//! | 150 | Raises the white overlay over 10 ticks; reverses it at 170 over 15. |
//! | 160 | Clears the arena darkening. |
//! | 170 | Sounds; shows the opaque cloud floor `SKY_B` through 429, the blue background rectangle through 539 and the two background strips through 519; the rectangle and the strips darken over 388..429 and return over 430..444. |
//! | 207 | Lowers the model; it backs away over 429..443 and is removed after 517. |
//! | 388 | Sounds; grows `FLASH_1` at the mouth through 449; starts three charging balls per tick around the mouth through 409. |
//! | 389..=413 | Starts a charging spike at the mouth on every second tick. |
//! | 430 | Starts the breath through 538; it extends over its first four ticks and starts two `SONIC_1` rings per tick over 430..433. |
//! | 445 | Starts an inward rock per tick through 484, flying toward the mouth. |
//! | 490 | Breaks the receiver into faces that leave by their native Z; the receiver tilts over 30 ticks, then the debris shrinks into the sky. |
//! | 520 | Sounds; expands `FLASH_2` and drops 60 rocks; enemies fall back and drift sideways by a quarter of their height. |
//! | 520..=559 | Starts a spike at the `FLASH_2` center per tick. |
//! | 540 | Raises the white overlay over 10 ticks; reverses it at 560 over 10. |
//! | 561 | Reveals result recipients. |
//! | 580 | Returns after the camera program ends. |
//!
//! # Differences
//!
//! - Random values come from the invocation's generator, so the sprites, the
//!   rocks, the balls and the ring rolls take other values than the original's
//!   generator gives (randomness exemption).
//! - The inward rocks share a rotation that starts at zero for each cast. The
//!   original keeps the shared rotation of the previous cast (shared-buffer
//!   exemption). Within a tick the rocks draw in birth order; the original
//!   draws them in callback slot order, which depends on the free slots.
//! - The screen mask and the skies stretch horizontally to the window width in
//!   windows wider than 4:3, so their side edges do not show (widescreen
//!   difference).

mod data;
mod particles;
mod screen;

use super::{
    bahamut::ease,
    heading,
    spike::{self, SpikeFrame},
    Summon,
};
use crate::native::{world_float, world_vec};
use crate::random::rand15;
use lifestream_battle::authoring::{color, BATTLE_RATE};
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{
        EffectAsset, LmdGeometry, LmdSource, MeshSource, ModelSource, SpriteFrames, SpriteSource,
        SpriteTextures,
    },
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ActorGroup, ArenaFadeRecipe, ArenaTarget, CameraCommand, CameraMotion, CameraProgramSource,
        CaptureRecipe, CaptureSlot, CaptureSubject, CaptureView, EffectAnchor, EffectOperation,
        FragmentFace, FragmentFade, FragmentPath, FragmentPose, FragmentRecipe, FragmentSnapshot,
        FrameRecipe, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample, MeshSizing,
        MeshTexture, ModelAssetId, ModelRecipe, ModelSlot, MotionFacing, MotionPath, MotionPhase,
        OverlayRamp, PointSelection, ScalarCurve, ShakeRecipe, SoundRecipe, SoundVoice,
        StageCoincident, StageFollow, StageHinge, StageOrigin, StagePhase, StageRecipe,
        StageSelection, StageShadow, HISTORY_SIZE,
    },
    schema::{EffectScript, EffectScriptEntry},
    table::TexturedFace,
    BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use anyhow::{ensure, Context as ContextExt, Result};
use bevy::prelude::*;
use rand::{rngs::SmallRng, RngExt};
use std::{borrow::Cow, f32::consts::PI, iter, num::NonZeroU8};

/// Declares Neo Bahamut's action entry, framed between the invocation and the source actor.
pub(crate) static NEO_BAHAMUT: EffectScript = EffectScript {
    name: "neo_bahamut",
    assets: NeoBahamut::ASSETS,
    entries: &EffectScriptEntry::start(&Summon::new(NeoBahamut {
        heading: 1.0,
        spike_roll: 0,
        inward: [particles::InwardBirth::ZERO; particles::INWARD_ROCKS],
    })),
};

/// Plays Neo Bahamut's lifted arena, sky, descent, breath and collapse.
///
/// Frame 0 projects the invocation onto the world Z axis and faces along the signed
/// world Z direction toward source actor 0. Every placement uses that frame.
#[derive(Clone)]
pub(crate) struct NeoBahamut {
    /// Invocation-owned world Z sign of frame forward, sampled at age 0 through [`heading`].
    pub heading: f32,
    /// Invocation-owned native roll of the latest charging spike, in `0x1000` units per turn.
    pub spike_roll: i32,
    /// Invocation-owned random birth values of the inward rocks, drawn at age 445.
    inward: [particles::InwardBirth; particles::INWARD_ROCKS],
}

/// Defines the view distance of the spikes: the projection distance `0x200` native units.
const SPIKE_DISTANCE: f32 = 512.0 * BATTLE_SCALE;

/// Builds a charging spike at the mouth with the next roll after `roll`.
///
/// The roll turns by `0x400 + (rand & 0x7ff)` per birth and by a speed of
/// `32..=63`, with a random sign, per tick. The base half width is
/// `50 * w / 0x1000` pixels at 400 pixels from the apex; `w` grows by fifths
/// of `0x800..=0x17ff` over ages 0..=4, holds on 5..=10 and shrinks over
/// 11..=14. The apex is raw gray 128 and the base raw `(64, 128, 128)`.
fn charging_spike(random: &mut SmallRng, roll: &mut i32) -> EffectOperation {
    *roll = (*roll + 0x400 + random.random_range(0..0x800)) & 0xfff;
    let mut speed = random.random_range(0..32) + 32;
    if rand15(random) & 0x800 != 0 {
        speed = -speed;
    }
    let size = random.random_range(0..0x1000) + 0x800;
    let frames = (0..15)
        .map(|age: i32| {
            // 819 is 0x1000 / 5; the shrinking factors add one.
            let factor = match age {
                0..5 => age * 819,
                5..11 => 0x1000,
                _ => (15 - age) * 819 + 1,
            };
            SpikeFrame {
                roll: *roll + age * speed,
                half_width: 50.0 * Q12(Q12(factor).mul(size)).to_f32(),
                length: 400.0,
            }
        })
        .collect::<Vec<_>>();
    spike::pool(
        EffectAnchor::frame(0, ATTACK),
        false,
        SPIKE_DISTANCE,
        vec![spike::spike(&frames, [128, 128, 128], [64, 128, 128])],
    )
}

/// Builds the final spike born `local` ticks after age 520 at the `FLASH_2` center.
///
/// The roll is `(rand & 0x7ff) - 0x200` and stays fixed; `w` grows by fifths
/// of `0x800..=0x17ff` over ages 0..=4 and shrinks over 5..=9. Every spike
/// stops after age 559. The apex is raw gray 128 and the base raw `(128, 128, 32)`.
fn final_spike(random: &mut SmallRng, local: i32) -> EffectOperation {
    let roll = random.random_range(0..0x800) - 0x200;
    let size = random.random_range(0..0x1000) + 0x800;
    let frames = (0..=9.min(39 - local))
        .map(|age: i32| {
            let factor = match age {
                0..5 => age * 819,
                _ => 0x1000 - (age - 5) * 819,
            };
            SpikeFrame {
                roll,
                half_width: 50.0 * Q12(Q12(factor).mul(size)).to_f32(),
                length: 400.0,
            }
        })
        .collect::<Vec<_>>();
    spike::pool(
        // Native (-5000, -20000, 0) converts to Bevy (-50, 200, 0) in frame 0.
        EffectAnchor::frame(0, Vec3::new(-50.0, 200.0, 0.0)),
        false,
        SPIKE_DISTANCE,
        vec![spike::spike(&frames, [128, 128, 128], [128, 128, 32])],
    )
}

/// Identifies the captured arena receiver.
const RECEIVER: MeshAssetId = MeshAssetId(0);
/// Identifies the breath tube.
const BRESS: MeshAssetId = MeshAssetId(1);
/// Identifies the mouth flash.
const FLASH_1: MeshAssetId = MeshAssetId(2);
/// Identifies the closing flash.
const FLASH_2: MeshAssetId = MeshAssetId(3);
/// Identifies the light line.
const LINE: MeshAssetId = MeshAssetId(4);
/// Identifies the first of the three opaque rock meshes.
const ROCK: usize = 5;
/// Identifies the first of the three additive rock meshes that early rocks draw while they fade.
const ROCK_FADED: usize = 13;
/// Identifies the opaque opening sky copies.
const SKY_A: MeshAssetId = MeshAssetId(8);
/// Identifies the additive opening sky copies.
const SKY_A_ADDITIVE: MeshAssetId = MeshAssetId(16);
/// Identifies the cloud floor.
const SKY_B: MeshAssetId = MeshAssetId(9);
/// Identifies the first sky.
const SKY_C: MeshAssetId = MeshAssetId(10);

/// Declares a summon-directory mesh at a descriptor multiplier.
const fn mesh(asset: MeshAssetId, descriptor: &'static str, scale: f32, cull: bool) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale,
        texture_directory: Some("ff7/data/battle"),
        cull,
        ..MeshSource::new(asset.0, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares a rock mesh at a descriptor multiplier with a blend equation.
///
/// Descriptor flags `0x00b4` draw the mesh opaque;
/// flags `0x00b1` select additive blending.
const fn rock_mesh(
    asset: usize,
    descriptor: &'static str,
    scale: f32,
    blend: MeshBlend,
) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale,
        texture_directory: Some("ff7/data/battle"),
        ..MeshSource::new(asset, descriptor, blend)
    })
}

impl NeoBahamut {
    /// Declares the summon model, the receiver and the effect meshes.
    ///
    /// Descriptor parameters `0xc8` and `0x1f4` select the multipliers 200 and 500.
    pub(crate) const ASSETS: &'static [EffectAsset] = &[
        EffectAsset::Model(ModelSource {
            asset: ModelAssetId(0),
            prefix: "ff7/data/battle/bahamrda",
        }),
        EffectAsset::Lmd(LmdSource {
            asset: RECEIVER,
            mesh: LmdGeometry::Table(&data::RECEIVER),
            uv_size: Some(UVec2::new(128, 256)),
            held_quads: 0,
            texture: None,
            shape: None,
            scale: 1.0,
            blend: EffectBlend::Opaque,
            depth: ModelDepth::Automatic,
            palette: 0,
        }),
        mesh(
            BRESS,
            "ff7/data/battle/summon/vahamut2/bress_1.rsd",
            200.0,
            false,
        ),
        mesh(
            FLASH_1,
            "ff7/data/battle/summon/vahamut2/flash_1.rsd",
            200.0,
            false,
        ),
        mesh(
            FLASH_2,
            "ff7/data/battle/summon/vahamut2/flash_2.rsd",
            200.0,
            false,
        ),
        mesh(
            LINE,
            "ff7/data/battle/summon/vahamut2/line_1.rsd",
            500.0,
            false,
        ),
        rock_mesh(
            ROCK,
            "ff7/data/battle/summon/vahamut2/rock_1.rsd",
            200.0,
            MeshBlend::Fixed(EffectBlend::Opaque),
        ),
        rock_mesh(
            ROCK + 1,
            "ff7/data/battle/summon/vahamut2/rock_2.rsd",
            200.0,
            MeshBlend::Fixed(EffectBlend::Opaque),
        ),
        rock_mesh(
            ROCK + 2,
            "ff7/data/battle/summon/vahamut2/rock_3.rsd",
            200.0,
            MeshBlend::Fixed(EffectBlend::Opaque),
        ),
        rock_mesh(
            ROCK_FADED,
            "ff7/data/battle/summon/vahamut2/rock_1.rsd",
            200.0,
            MeshBlend::Fixed(EffectBlend::Additive),
        ),
        // The second additive rock's descriptor parameter 0x19 selects the multiplier 25.
        rock_mesh(
            ROCK_FADED + 1,
            "ff7/data/battle/summon/vahamut2/rock_2.rsd",
            25.0,
            MeshBlend::Fixed(EffectBlend::Additive),
        ),
        rock_mesh(
            ROCK_FADED + 2,
            "ff7/data/battle/summon/vahamut2/rock_3.rsd",
            200.0,
            MeshBlend::Fixed(EffectBlend::Additive),
        ),
        mesh(
            particles::SONIC_1,
            "ff7/data/battle/summon/vahamut2/sonic_1.rsd",
            200.0,
            true,
        ),
        // Descriptor flags 0x2a38 and 0x2a3c select alpha blending; each image has a single palette.
        EffectAsset::Sprite(SpriteSource::new(
            particles::ELECTRICAL.0,
            "ff7/data/battle/summon/vahamut2/elec_1.s",
            SpriteTextures::Single("ff7/data/battle/vaha2_1.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Half,
        )),
        EffectAsset::Sprite(SpriteSource::new(
            particles::ELECTRICAL_GLOW.0,
            "ff7/data/battle/summon/vahamut2/elec_1.s",
            SpriteTextures::Single("ff7/data/battle/vaha2_n.tex"),
            SpriteFrames::Range { start: 0, end: 8 },
            EffectBlend::Opaque,
        )),
        // Descriptor flags 0x2a39 select additive blending.
        EffectAsset::Sprite(SpriteSource::new(
            particles::BALL.0,
            "ff7/data/battle/summon/vahamut2/tama1.s",
            SpriteTextures::Single("ff7/data/battle/vaha2_00.tex"),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )),
        // The smoke draws over the common `SEFFECT1` atlas; its request word 0x200 selects palette row 8.
        EffectAsset::Sprite(SpriteSource {
            palette: 8,
            ..SpriteSource::new(
                particles::SMOKE.0,
                "ff7/data/battle/summon/vahamut2/smoke.s",
                SpriteTextures::Single("ff7/data/battle/seffect1.tex"),
                SpriteFrames::Range { start: 0, end: 8 },
                EffectBlend::Additive,
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 500.0,
            ..MeshSource::new(
                SKY_A.0,
                "ff7/data/battle/summon/vahamut2/sky_a.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 500.0,
            ..MeshSource::new(
                SKY_A_ADDITIVE.0,
                "ff7/data/battle/summon/vahamut2/sky_a.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        // The archive holds the `SKY_B` geometry and `KUMO_1` image beside the battle
        // models. Descriptor 13 has flags 0x00b4.
        EffectAsset::Mesh(MeshSource {
            scale: 500.0,
            geometry_directory: Some("ff7/data/battle"),
            texture_directory: Some("ff7/data/battle"),
            ..MeshSource::new(
                SKY_B.0,
                "ff7/data/battle/summon/vahamut2/sky_b.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 500.0,
            cull: false,
            ..MeshSource::new(
                SKY_C.0,
                "ff7/data/battle/summon/vahamut2/sky_c.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        // Descriptor parameter 0xdc selects the multiplier 220; the mesh lies in the battle root.
        EffectAsset::Mesh(MeshSource {
            scale: 220.0,
            cull: false,
            ..MeshSource::new(
                screen::MASK.0,
                "ff7/data/battle/mask.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
    ];
}

/// Defines frame 0's origin.
const FRAME: EffectAnchor = EffectAnchor::frame(0, Vec3::ZERO);

/// Defines the attack origin before the model backs away.
///
/// Native `(0, -1500, -7500)` converts to Bevy local `(0, 15, 75)`.
const ATTACK: Vec3 = Vec3::new(0.0, 15.0, 75.0);

/// Defines the attack origin before the model backs away in native frame-local units.
const ATTACK_NATIVE: IVec3 = IVec3::new(0, -1500, -7500);

/// Defines the camera program in frame-local Bevy axes, lasting 579 ticks from age 0.
///
/// Native `(x, y, z)` becomes Bevy `(x, -y, -z)` at scale 0.01. The opening
/// four-tick yields keep the battle camera. The focal length is 96 over ticks
/// 69..168 and 256 over 169..223, then returns to 512. Both random programs are
/// identical.
const CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 580,
    commands: &[
        CameraCommand::focus(CameraMotion::Yield(4)),
        CameraCommand::eye(CameraMotion::Yield(4)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 10.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-100.0, 50.0, 100.0))),
        CameraCommand::focus(CameraMotion::Hold(20)),
        CameraCommand::eye(CameraMotion::Hold(20)),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 25,
            target: Vec3::new(0.0, 20.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Hold(25)),
        CameraCommand::focus(CameraMotion::Set(Vec3::ZERO)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-80.0, 300.0, 100.0))),
        CameraCommand::focus(CameraMotion::Hold(20)),
        CameraCommand::eye(CameraMotion::Hold(20)),
        CameraCommand::Focal(96),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 100.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 0.0, -50.0))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 100,
            target: Vec3::new(0.0, 150.0, 0.0),
        }),
        CameraCommand::eye(CameraMotion::Hold(100)),
        CameraCommand::Focal(256),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(50.0, -80.0, 0.0))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 55,
            target: Vec3::new(10.0, 10.0, 20.0),
        }),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-30.0, 30.0, -30.0))),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 55,
            target: Vec3::new(-50.0, 100.0, 60.0),
        }),
        CameraCommand::Focal(512),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, -20.0, 300.0))),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 93,
            target: Vec3::new(0.0, 0.0, 50.0),
        }),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(50.0, 10.0, 0.0))),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 93,
            target: Vec3::new(-150.0, 80.0, -250.0),
        }),
        CameraCommand::focus(CameraMotion::Set(ATTACK)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(150.0, -35.0, -75.0))),
        CameraCommand::focus(CameraMotion::Hold(70)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 70,
            target: Vec3::new(20.0, 15.0, 60.0),
        }),
        CameraCommand::focus(CameraMotion::Set(ATTACK)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(20.0, 15.0, 60.0))),
        CameraCommand::focus(CameraMotion::Hold(42)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 42,
            target: Vec3::new(-30.0, 5.0, 45.0),
        }),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 50,
            target: Vec3::new(0.0, 5.0, -25.0),
        }),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 50,
            target: Vec3::new(-45.0, -2.0, -125.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, -10.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-300.0, 20.0, -100.0))),
        CameraCommand::focus(CameraMotion::Hold(40)),
        CameraCommand::eye(CameraMotion::Hold(40)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 200.0, 30.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::ZERO)),
        CameraCommand::focus(CameraMotion::Hold(40)),
        CameraCommand::eye(CameraMotion::Hold(40)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 10.0, 0.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-130.0, 80.0, 150.0))),
        CameraCommand::focus(CameraMotion::Hold(20)),
        CameraCommand::eye(CameraMotion::Hold(20)),
        CameraCommand::End,
    ],
};

/// Returns the arena darkening weight at an effect age.
///
/// Native fade `0x800` is half black. Age 160 clears the fade.
fn darkness(age: u32) -> f32 {
    match age {
        0..10 => 0.0,
        10..35 => color::stage_weight(0x800) * (age - 9) as f32 / 25.0,
        35..160 => color::stage_weight(0x800),
        _ => 0.0,
    }
}

/// Defines the background rectangle color, packed bytes `(0x00, 0x20, 0x80)`.
const BACKGROUND: Vec3 = color::flat_rgb(IVec3::new(0x00, 0x20, 0x80));

/// Returns the background rectangle weights over its 370 ticks from age 170.
///
/// The color mixes toward black by `w = (n * 0x1000 / 42) * 0xc00 >> 12` on
/// local ages `218 + n` for `n` in 0..42, returns by
/// `w = (0x1000 - n * 0x1000 / 15) * 0xc00 >> 12` on `260 + n` for `n` in
/// 0..15 and shows the full color again from 275. The weight is `1 - w / 0x1000`.
fn background() -> Vec<f32> {
    (0..370)
        .map(|age: i32| {
            let darkening = match age {
                218..260 => Q12::ratio(age - 218, 42).mul(0xc00),
                260..275 => Q12(0x1000 - Q12::ratio(age - 260, 15).0).mul(0xc00),
                _ => 0,
            };
            1.0 - Q12(darkening).to_f32()
        })
        .collect()
}

/// Returns the native Y lift of the receiver at a receiver age.
///
/// The lift rises 111 per tick over 0..44, restarts at zero and rises 200 per
/// tick over 45..144, then drops back to zero.
fn lift(age: u32) -> f32 {
    match age {
        0..45 => -111.0 * age as f32,
        45..145 => -200.0 * (age - 45) as f32,
        _ => 0.0,
    }
}

/// Builds the receiver that carries the arena image through receiver age 464.
///
/// Native Y lift converts to Bevy Y at -0.01. Ages 420..464 shake X by native
/// `±30`, which converts to `±0.3`. Over receiver ages 0..=44 the polygon
/// colors mix toward black by the stage fade times `1 - (age * 0x1000 / 45) / 0x1000`,
/// so the receiver matches the darkened arena and brightens as it rises.
fn receiver() -> MeshRecipe {
    let samples = (0..465u32)
        .map(|age| {
            let fade = if age < 45 {
                darkness(25 + age) * Q12(0x1000 - Q12::ratio(age as i32, 45).0).to_f32()
            } else {
                0.0
            };
            let x = if (420..465).contains(&age) {
                if age % 2 == 0 {
                    0.3
                } else {
                    -0.3
                }
            } else {
                0.0
            };
            MeshSample {
                transform: Transform::from_translation(Vec3::new(
                    x,
                    -lift(age) * BATTLE_SCALE,
                    0.0,
                )),
                display_mix: Vec4::new(0.0, 0.0, 0.0, fade),
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: RECEIVER,
        anchor: FRAME,
        texture: MeshTexture::Capture(CaptureSlot(0)),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Defines the enemy age, from receiver age 0, that starts the fall.
const FALL_AGE: u32 = 495;

/// Defines the enemy age, from receiver age 0, that restores the birth placement.
const RESTORE_AGE: u32 = 535;

/// Returns the native enemy height over enemy ages 0..495.
///
/// Native Y is `(age * 0x1000 / 45) * -5000 >> 12` over 0..44 and
/// `((age - 45) * 0x1000 / 100) * -20000 >> 12` over 45..144, which restarts
/// near zero. Age 145 sets zero, which holds.
fn rise(age: u32) -> i32 {
    let age = age as i32;
    match age {
        0..45 => Q12::ratio(age, 45).mul(-5000),
        45..145 => Q12::ratio(age - 45, 100).mul(-20000),
        _ => 0,
    }
}

/// Returns the native enemy X offset and height over enemy ages 495..535.
///
/// Age 495 lifts native Y by -20000 with velocity zero. While Y is negative,
/// each tick adds the velocity, sets velocity `(v * 0xfc0 >> 12) + 60` and
/// sets frame-local X to `(Y * -5000) / -20000`, which truncates `Y / 4`
/// toward zero. A later tick with nonnegative Y sets Y to zero; X keeps its
/// last offset until the restore at 535.
fn fall() -> Vec<IVec2> {
    let mut height = -20000_i32;
    let mut velocity = 0_i32;
    let mut x = 0;
    (FALL_AGE..RESTORE_AGE)
        .map(|_| {
            if height < 0 {
                height += velocity;
                velocity = Q12(0xfc0).mul(velocity) + 60;
                x = height * -5000 / -20000;
            } else {
                height = 0;
            }
            IVec2::new(x, height)
        })
        .collect()
}

/// Builds an enemy staging lease that slides along a frame-local axis by `slides` in Bevy units.
///
/// The lease hides the enemy ground shadows.
fn staging(axis: Vec3, slides: impl Iterator<Item = f32>) -> StageRecipe {
    let phases = slides
        .map(|slide| StagePhase {
            ticks: 1,
            angle: ScalarCurve::ZERO,
            slide: ScalarCurve {
                start: slide,
                linear: 0.0,
                quadratic: 0.0,
            },
            // The enemy ground shadows stay hidden while the arena floats away.
            shadow: StageShadow::Hidden,
            ..StagePhase::HOLD
        })
        .collect::<Vec<_>>();
    StageRecipe {
        selection: StageSelection::Group(ActorGroup::Enemies),
        coincident: StageCoincident::Exclude,
        follow: StageFollow::Off,
        anchor: FRAME,
        origin: StageOrigin::Birth,
        rotation: Quat::IDENTITY,
        hinge: StageHinge {
            axis: axis.any_orthonormal_vector(),
            slide_axis: axis,
            ..StageHinge::DEFAULT
        },
        phases: Cow::Owned(phases),
    }
}

/// Builds the enemy lift and hold over enemy ages 0..495.
///
/// Native -Y converts to the Bevy slide along +Y at 0.01.
fn enemies() -> StageRecipe {
    staging(
        Vec3::Y,
        (0..FALL_AGE).map(|age| -(rise(age) as f32) * BATTLE_SCALE),
    )
}

/// Builds the enemy fall leases from enemy age 495.
///
/// While the enemies fall, native `(x, y, 0)` with `x` near `y / 4` converts to
/// Bevy `(x, -y, 0) * 0.01` in frame axes. The first lease slides along that
/// direction, `(-1, 4, 0)` normalized; truncating `x` moves it by less than one
/// native unit from the axis. The second lease holds the last X offset from the
/// landing until the restore.
fn enemy_falls() -> Vec<(u32, StageRecipe)> {
    let path = fall();
    let landing = path
        .iter()
        .position(|point| point.y >= 0)
        .unwrap_or(path.len());
    let direction = Vec3::new(-1.0, 4.0, 0.0).normalize();
    let mut leases = vec![(
        FALL_AGE,
        staging(
            direction,
            path.iter().take(landing).map(move |point| {
                Vec3::new(point.x as f32, -point.y as f32, 0.0).dot(direction) * BATTLE_SCALE
            }),
        ),
    )];
    if let Some(last) = path.get(landing) {
        leases.push((
            FALL_AGE + landing as u32,
            staging(
                Vec3::X,
                iter::repeat_n(last.x as f32 * BATTLE_SCALE, path.len() - landing),
            ),
        ));
    }
    leases
}

/// Defines the receiver breakup's drawn ticks: receiver ages 465..=535.
///
/// The captured images are freed before receiver age 536, so its last four
/// draws show nothing.
const COLLAPSE_TICKS: u16 = 71;

/// Builds the receiver breakup at receiver age 465 from [`COLLAPSE`].
fn breakup() -> FragmentRecipe {
    let mut breakup = FragmentRecipe::new(RECEIVER.0, COLLAPSE_TICKS);
    breakup.texture = MeshTexture::Capture(CaptureSlot(0));
    breakup.snapshot = FragmentSnapshot::Geometry {
        anchor: FRAME,
        offset: Vec3::ZERO,
        shape: 0.0,
    };
    breakup.motion.path = Some(&COLLAPSE);
    breakup.release.mode = FragmentFade::Constant;
    breakup
}

/// Moves the receiver's polygons through the collapse in native rules.
///
/// Every triangle and quad of [`data::RECEIVER`] is a record at its integer
/// centroid `c`. A record waits `(c.z + 4500) * 45 / 9000` ticks, then on
/// each tick adds its velocity to its position, multiplies the velocity by
/// `0xf80 >> 12`, adds 50 to the Z velocity and turns by native Euler
/// `(0x12, 0x234, 0x456)`; once its Z reaches 25000 it disappears. The
/// initial velocity is `(c.x * f >> 12, (c.y - 1000) * f >> 12, random(100))`
/// with a random `f` in `0x200..=0x2ff`. Records update before each draw.
///
/// The records draw under a collapse transform: over ticks `u` in `0..30` it
/// turns by native Euler `(-0x40 * g >> 12, 0, 0x80 * g >> 12)` with
/// `g = u * 0x1000 / 30` and moves by `(±50, 30 * u, 30 * u)`, X alternating
/// from -50; from tick 30 it scales by `0x100 / 0x1000` at `(-5000, -20000, 0)`.
/// Native `(x, y, z)` converts to Bevy mesh-local `(x, -y, -z) * 0.01`.
#[derive(Debug)]
struct Collapse;

/// Supplies the receiver collapse rules.
static COLLAPSE: Collapse = Collapse;

/// Holds a receiver record's native motion state.
struct Record {
    /// Native integer centroid.
    centroid: IVec3,
    /// Bevy mesh-local centroids of the record's triangles, one for a triangle and two for a quad.
    halves: Vec<Vec3>,
    /// Native position.
    position: IVec3,
    /// Native velocity per tick.
    velocity: IVec3,
    /// Native Euler angles, `0x1000` per turn.
    angles: IVec3,
    /// Remaining wait in ticks.
    delay: i32,
    /// Whether the record has reached native Z 25000.
    hidden: bool,
}

impl FragmentPath for Collapse {
    fn poses(
        &self,
        faces: &[FragmentFace],
        random: &mut SmallRng,
    ) -> Result<Vec<Vec<FragmentPose>>> {
        let position = |index: u16| -> Result<IVec3> {
            let [x, y, z] = data::RECEIVER
                .positions
                .get(usize::from(index))
                .context("receiver vertex is absent")?;
            Ok(IVec3::new(i32::from(*x), i32::from(*y), i32::from(*z)))
        };
        let mut records = Vec::with_capacity(data::RECEIVER.textured.len());
        for face in data::RECEIVER.textured {
            let (centroid, halves) = match face {
                TexturedFace::Triangle { vertices, .. } => {
                    let [a, b, c] = vertices.map(position);
                    let (a, b, c) = (a?, b?, c?);
                    let half = world_vec((a + b + c).as_vec3() / 3.0);
                    ((a + b + c) / 3, vec![half])
                }
                TexturedFace::Quad { vertices, .. } => {
                    let [a, b, c, d] = vertices.map(position);
                    let (a, b, c, d) = (a?, b?, c?, d?);
                    let halves = vec![
                        world_vec((a + b + c).as_vec3() / 3.0),
                        world_vec((b + d + c).as_vec3() / 3.0),
                    ];
                    // The quad centroid divides with truncation toward zero.
                    ((a + b + c + d) / 4, halves)
                }
            };
            let factor = 0x200 + random.random_range(0..0x100);
            records.push(Record {
                centroid,
                halves,
                position: centroid,
                velocity: IVec3::new(
                    Q12(factor).mul(centroid.x),
                    Q12(factor).mul(centroid.y - 1000),
                    random.random_range(0..100),
                ),
                angles: IVec3::ZERO,
                delay: (centroid.z + 4500) * 45 / 9000,
                hidden: false,
            });
        }
        // Each record's composed transform for each tick, from record-centroid offsets.
        let mut transforms = vec![Vec::with_capacity(usize::from(COLLAPSE_TICKS)); records.len()];
        for tick in 0..i32::from(COLLAPSE_TICKS) {
            let parent = if tick < 30 {
                let g = Q12::ratio(tick, 30).0;
                Transform {
                    translation: world_vec(Vec3::new(
                        if tick % 2 == 1 { 50.0 } else { -50.0 },
                        (tick * 30) as f32,
                        (tick * 30) as f32,
                    )),
                    rotation: euler_yxz(IVec3::new(Q12(-0x40).mul(g), 0, Q12(0x80).mul(g))),
                    scale: Vec3::ONE,
                }
            } else {
                Transform {
                    translation: world_vec(Vec3::new(-5000.0, -20000.0, 0.0)),
                    rotation: Quat::IDENTITY,
                    scale: Vec3::splat(Q12(0x100).to_f32()),
                }
            };
            for (record, transforms) in records.iter_mut().zip(transforms.iter_mut()) {
                if record.delay > 0 {
                    record.delay -= 1;
                } else if record.position.z < 25000 {
                    record.position += record.velocity;
                    record.velocity = Q12(0xf80).mul_ivec3(record.velocity);
                    record.velocity.z += 0x32;
                    record.angles += IVec3::new(0x12, 0x234, 0x456);
                } else {
                    record.hidden = true;
                }
                let face = Transform {
                    translation: world_float(record.position),
                    rotation: euler_yxz(record.angles),
                    scale: if record.hidden { Vec3::ZERO } else { Vec3::ONE },
                };
                transforms.push(parent.mul_transform(face));
            }
        }
        faces
            .iter()
            .map(|face| {
                let (record, transforms) = records
                    .iter()
                    .zip(&transforms)
                    .find(|(record, _)| {
                        record
                            .halves
                            .iter()
                            .any(|half| half.distance_squared(face.centroid) < 1e-6)
                    })
                    .context("receiver face does not match a receiver polygon")?;
                // The polygon turns about its record's integer centroid.
                let offset = face.centroid - world_float(record.centroid);
                ensure!(offset.is_finite(), "receiver face offset is non-finite");
                Ok(transforms
                    .iter()
                    .map(|transform| FragmentPose {
                        texture_offset: Vec2::ZERO,
                        translation: transform.transform_point(offset) - face.centroid,
                        rotation: transform.rotation,
                        scale: transform.scale,
                        darkness: 0.0,
                    })
                    .collect())
            })
            .collect()
    }
}

/// Builds the first sky at native `(0, -20000, 0)` with Q12 scale `0x6800`.
///
/// It is invisible for 16 ticks and then shows at full brightness until it ends at tick 45.
fn sky_c() -> MeshRecipe {
    let samples = (0..45u32)
        .map(|age| MeshSample {
            transform: Transform {
                translation: Vec3::new(0.0, 200.0, 0.0),
                scale: Vec3::splat(6.5),
                ..Transform::IDENTITY
            },
            // The additive sky scales its color by `min(fade * 2, 0xff)`. The fade
            // is 0 up to tick 15 and `0x1000 / 30 = 136` from tick 16, so the
            // color is black first and then full.
            opacity: if age < 16 { 0.0 } else { 1.0 },
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: SKY_C,
        anchor: FRAME,
        sizing: MeshSizing::Widen,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds an opening sky copy of `mesh` on the side of `side` with Q12 scale `scale` and roll rate `roll`.
///
/// Native X moves from 9600 by `ease(age / 85, 0x1c0) * 20400` at Y -20000.
/// The copy brightens from black over 30 ticks: the Q12 darkening control
/// `0x1000 - age * 0x1000 / 30` mixes the vertex colors toward black. Native
/// roll about Z becomes a negative roll about Bevy Z because native Y and Z
/// flip.
fn sky_a(mesh: MeshAssetId, side: f32, scale: f32, roll: f32) -> MeshRecipe {
    let samples = (0..85u32)
        .map(|age| {
            let x = 9600.0 + ease(age as f32 / 85.0, 0x1c0) * 20400.0;
            MeshSample {
                transform: Transform {
                    translation: Vec3::new(side * x * BATTLE_SCALE, 200.0, 0.0),
                    rotation: Quat::from_rotation_z(
                        -side * (roll * age as f32) * Angle::RADIANS_PER_UNIT,
                    ),
                    scale: Vec3::splat(scale / 4096.0),
                },
                display_mix: Vec4::new(0.0, 0.0, 0.0, 1.0 - (age as f32 / 30.0).min(1.0)),
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh,
        anchor: FRAME,
        sizing: MeshSizing::Widen,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds the cloud floor below the lifted receiver over 260 ticks.
///
/// Native translation `(1000, 5000, 0)` converts to Bevy `(10, -50, 0)`; X
/// moves toward -1000. Native yaw `0x400` and Q12 scale `0x3800` give a
/// quarter turn and 3.5. It darkens over ages 218..259: the Q12 control
/// `(age - 218) * 0x1000 / 42 * 0xc00 / 0x1000` mixes the vertex colors toward
/// black, up to 0.75.
fn sky_b() -> MeshRecipe {
    let samples = (0..260u32)
        .map(|age| MeshSample {
            transform: Transform {
                translation: Vec3::new(10.0 - 20.0 * age as f32 / 259.0, -50.0, 0.0),
                rotation: Quat::from_rotation_y(-Angle(0x400).radians()),
                scale: Vec3::splat(3.5),
            },
            display_mix: Vec4::new(0.0, 0.0, 0.0, 0.75 * age.saturating_sub(218) as f32 / 42.0),
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: SKY_B,
        anchor: FRAME,
        sizing: MeshSizing::Widen,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Holds a light line's sampled placement in frame-local Bevy axes.
struct Line {
    /// Frame-local position in Bevy units.
    position: Vec3,
    /// Signed native pitch in Q12 turns.
    pitch: f32,
    /// Dimensionless X scale.
    scale: f32,
}

/// Builds a light line that fades in over ten ticks, holds five and fades out over ten.
///
/// Native yaw `0x400` and Q12 Y/Z scale `0x2000` apply to every line.
fn line(line: &Line) -> MeshRecipe {
    let rotation = Quat::from_rotation_y(-Angle(0x400).radians())
        * Quat::from_rotation_x(line.pitch * Angle::RADIANS_PER_UNIT);
    let samples = (0..25u32)
        .map(|age| MeshSample {
            transform: Transform {
                translation: line.position,
                rotation,
                scale: Vec3::new(line.scale, 2.0, 2.0),
            },
            opacity: match age {
                0..10 => (age + 1) as f32 / 10.0,
                10..15 => 1.0,
                _ => 1.0 - (age - 14) as f32 / 10.0,
            },
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: LINE,
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Returns the model's native local Z displacement at an effect age.
///
/// The model backs away by `ease((age - 429) / 15, 0x1c0) * -8000` over ages 429..443.
fn recoil(age: u32) -> f32 {
    match age {
        0..429 => 0.0,
        429..444 => ease((age - 429) as f32 / 15.0, 0x1c0) * -8000.0,
        _ => -8000.0,
    }
}

/// Returns the model position in frame-local Bevy axes at an effect age.
///
/// Native local Y eases from -10000 by `ease((age - 207) / 110, 0x3e0) * 11200`
/// over ages 207..316 at native Z `-10000 + recoil`. Native `(x, y, z)` converts
/// to Bevy `(x, -y, -z)` at 0.01.
fn model_point(age: u32) -> Vec3 {
    let progress = (age.saturating_sub(207) as f32 / 110.0).min(1.0);
    let y = -10000.0 + ease(progress, 0x3e0) * 11200.0;
    Vec3::new(0.0, -y, 10000.0 - recoil(age)) * BATTLE_SCALE
}

/// Builds the model's descent and recoil from age 207, removed after age 517.
///
/// Path velocities use world axes, so `heading` turns frame-local Z into world Z.
/// Native facing `+0x800` turns the model half a revolution.
fn model(heading: f32) -> ModelRecipe {
    let phases = (207..518u32)
        .map(|age| {
            let step = model_point(age + 1) - model_point(age);
            MotionPhase {
                ticks: 1,
                travel: 0.0,
                // A one-tick phase at 30 ticks per second moves by `velocity / 30`.
                velocity: Vec3::new(0.0, step.y, step.z * heading) * BATTLE_RATE,
                acceleration: Vec3::ZERO,
            }
        })
        .collect::<Vec<_>>();
    let start = EffectAnchor::frame(0, model_point(207));
    ModelRecipe {
        asset: ModelAssetId(0),
        slot: ModelSlot(0),
        ticks: 311,
        anchor: start.clone(),
        transform: Transform::from_rotation(Quat::from_xyzw(0.0, 1.0, 0.0, 0.0)),
        motion: Some(MotionPath {
            target: start,
            offset: Vec3::ZERO,
            facing: MotionFacing::Fixed,
            phases: Cow::Owned(phases),
        }),
        ..ModelRecipe::DEFAULT
    }
}

/// Builds the camera-facing mouth flash over 62 ticks.
///
/// Q12 scale rises toward `0x800` over 37 ticks, toward `0x2000` over ten and
/// falls toward `0x800` over fifteen. It follows the attack origin as the model backs away.
fn flash_1() -> MeshRecipe {
    let samples = (0..62u32)
        .map(|age| {
            let scale = match age {
                0..37 => 0.5 * (age + 1) as f32 / 37.0,
                37..47 => 0.5 + 1.5 * (age - 36) as f32 / 10.0,
                _ => 2.0 - 1.5 * (age - 46) as f32 / 15.0,
            };
            MeshSample {
                transform: Transform {
                    translation: Vec3::new(0.0, 0.0, -recoil(388 + age) * BATTLE_SCALE),
                    scale: Vec3::splat(scale),
                    ..Transform::IDENTITY
                },
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: FLASH_1,
        anchor: EffectAnchor::frame(0, ATTACK),
        animation: MeshAnimation::Samples(samples.into()),
        motion: Some(MeshMotion::Camera),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds the breath tube that reaches from the mouth toward the targets over 109 ticks.
///
/// The tube's origin is the breath frame's translation, the attack origin
/// before the recoil, plus the current attack origin offset by native
/// `(0, 1500, 7500)`: `attack + (attack + recoil + (0, 1500, 7500)) = attack +
/// recoil`. The tube follows the mouth as the model backs away, with native
/// pitch `-21`. Its native scale is
/// `(-w, w, -d)`: the Q12 width `w` is `0x500` and grows over ages 39..78 to
/// `0x3000` with `ease(0x180)`; the depth `d` is `(age / 4 * 0x7b0c) * 0x1000 /
/// 9000` on ages 0..3 and keeps its age-3 value `10752`. The two negated axes
/// form a half turn about local Y with positive scales.
fn breath() -> MeshRecipe {
    let samples = (0..109i32)
        .map(|age| {
            let width = match age {
                0..39 => 1280.0,
                39..79 => 1280.0 + ease((age - 38) as f32 / 40.0, 0x180) * (12288.0 - 1280.0),
                _ => 12288.0,
            } / 4096.0;
            // Native depth extension: ((age * 0x1000 / 4) * 0x7b0c >> 12) * 0x1000 / 9000.
            let extension = Q12::ratio(age.min(3), 4).mul(0x7b0c);
            // Age 0 flattens the tube; one Q12 unit stands in for the zero scale.
            let depth = Q12(Q12::ratio(extension, 9000).0.max(1)).to_f32();
            MeshSample {
                transform: Transform {
                    translation: Vec3::new(0.0, 0.0, -recoil(430 + age as u32) * BATTLE_SCALE),
                    rotation: Quat::from_rotation_x((-21.0) * Angle::RADIANS_PER_UNIT)
                        * Quat::from_rotation_y(PI),
                    scale: Vec3::new(width, width, depth),
                },
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: BRESS,
        anchor: EffectAnchor::frame(0, ATTACK),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds the camera-facing closing flash at native `(-5000, -20000, 0)`.
///
/// Q12 scale expands from `0x500` toward `0x5000` with `ease(-0x210)` over 30
/// ticks. It shows for 15 ticks and fades out over 15.
fn flash_2() -> MeshRecipe {
    let samples = (0..30u32)
        .map(|age| MeshSample {
            transform: Transform::from_scale(Vec3::splat(
                (1280.0 + ease((age + 1) as f32 / 30.0, -0x210) * (20480.0 - 1280.0)) / 4096.0,
            )),
            opacity: 1.0 - age.saturating_sub(14) as f32 / 15.0,
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: FLASH_2,
        anchor: EffectAnchor::frame(0, Vec3::new(-50.0, 200.0, 0.0)),
        animation: MeshAnimation::Samples(samples.into()),
        motion: Some(MeshMotion::Camera),
        ..MeshRecipe::DEFAULT
    }
}

/// Holds a falling rock's sampled birth values in native units.
struct Rock {
    /// Rock mesh variant in `0..3`.
    variant: usize,
    /// Native X and Z birth position.
    ground: Vec2,
    /// Native initial Y velocity per tick.
    velocity: f32,
    /// Q12 uniform scale.
    scale: f32,
    /// Native initial X, Y and Z rotation bytes.
    rotation: Vec3,
}

/// Builds a rock that falls from native Y -20000 until it reaches the ground.
///
/// The rock draws at native X plus `y / 4`. Velocity grows as
/// `v * 0xfc0 / 0x1000 + 60` per tick. Rotation bytes, shifted left four into
/// Q12 turns, grow by 1, 8 and 16 per tick.
fn rock(rock: &Rock) -> MeshRecipe {
    let mut y = -20000.0f32;
    let mut velocity = rock.velocity;
    let mut rotation = rock.rotation;
    let mut samples = Vec::new();
    while y < 0.0 && samples.len() < 4096 {
        let angles = rotation * 16.0;
        samples.push(MeshSample {
            // Native (x + y / 4, y, z) converts to Bevy (x, -y, -z) at 0.01.
            transform: Transform {
                translation: world_vec(Vec3::new(rock.ground.x + y / 4.0, y, rock.ground.y)),
                // The `Ry * Rx * Rz` builder turns about Z, then X, then Y.
                rotation: Quat::from_euler(
                    EulerRot::YXZ,
                    -angles.y * Angle::RADIANS_PER_UNIT,
                    angles.x * Angle::RADIANS_PER_UNIT,
                    -angles.z * Angle::RADIANS_PER_UNIT,
                ),
                scale: Vec3::splat(rock.scale / 4096.0),
            },
            ..MeshSample::IDENTITY
        });
        y += velocity;
        velocity = velocity * Q12(4032).to_f32() + 60.0;
        rotation += Vec3::new(1.0, 8.0, 16.0);
    }
    // The rock starts below the ground, so the path holds at least one sample.
    MeshRecipe {
        mesh: MeshAssetId(ROCK + rock.variant),
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Returns the overlay ramp duration for a nonzero tick count.
fn ramp(updates: u8) -> Result<NonZeroU8> {
    NonZeroU8::new(updates).context("overlay ramp duration is zero")
}

impl EffectBehavior for NeoBahamut {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        if age == 0 {
            self.heading = heading(context);
        }
        let h = self.heading;
        let spike = match age {
            389..=413 if age % 2 == 1 => {
                Some(charging_spike(&mut context.random, &mut self.spike_roll))
            }
            520..560 => Some(final_spike(&mut context.random, age as i32 - 520)),
            _ => None,
        };
        // Line lights use a Q8 birth rate of 96 over 30 ticks, which yields eleven lines.
        let lines = if let Some(local) = age.checked_sub(100).filter(|local| *local < 30) {
            if (local * 96) % 256 + 96 >= 256 {
                let sign = if context.random.random_bool(0.5) {
                    1.0
                } else {
                    -1.0
                };
                let x = sign * context.random.random_range(5000..6000) as f32;
                let z = context.random.random_range(-10000..10000) as f32;
                let pitch = sign * context.random.random_range(0x40..0x80) as f32;
                let scale = Q12(context.random.random_range(0x5000..0x8000)).to_f32();
                Some(Line {
                    // Native (x, -20000, z) converts to Bevy (x, 200, -z) at 0.01.
                    position: world_vec(Vec3::new(x, -20000.0, z)),
                    pitch,
                    scale,
                })
            } else {
                None
            }
        } else {
            None
        };
        // Six rocks fall per tick over ages 520..529.
        let rocks = if (520..530).contains(&age) {
            (0..6)
                .map(|_| Rock {
                    variant: context.random.random_range(0..3),
                    ground: Vec2::new(
                        context.random.random_range(-2000..2000) as f32,
                        context.random.random_range(-2000..2000) as f32,
                    ),
                    velocity: context.random.random_range(0..100) as f32,
                    scale: context.random.random_range(0x50..0x240) as f32,
                    rotation: Vec3::new(
                        context.random.random_range(0..256) as f32,
                        context.random.random_range(0..256) as f32,
                        context.random.random_range(0..128) as f32,
                    ),
                })
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        let mut sprites = particles::electrical(age, &mut context.random)?;
        sprites.extend(particles::smoke(age, &mut context.random)?);
        let mut meshes = particles::early_rocks(age, &mut context.random);
        meshes.extend(particles::rings(age, ATTACK_NATIVE, &mut context.random));
        let balls = particles::balls(age, ATTACK_NATIVE, h, &mut context.random);
        if age == particles::INWARD_AGE {
            self.inward = particles::inward_births(&mut context.random);
        }
        // The rocks share their turns, so each tick replays all of them and starts the newest.
        let inward = age.checked_sub(particles::INWARD_AGE).and_then(|birth| {
            // The model has backed away by native Z -8000 before the inward rocks start.
            particles::inward_rocks(ATTACK_NATIVE + IVec3::new(0, 0, -8000), &self.inward)
                .into_iter()
                .nth(birth as usize)
        });
        let mut effect = context.branch(None, 0);
        if let Some(spike) = spike {
            effect.start(spike)?;
        }
        for sprite in sprites {
            effect.start(EffectOperation::Sprite(sprite))?;
        }
        for mesh in meshes {
            effect.start(EffectOperation::Mesh(mesh))?;
        }
        for ball in balls {
            effect.start(EffectOperation::ParticleBurst(ball))?;
        }
        if let Some(rock) = inward {
            effect.start(EffectOperation::Mesh(rock))?;
        }
        if age < 160 {
            effect.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(vec![darkness(age)]),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Mix,
            })?;
        }
        if age >= 25 + FALL_AGE {
            for (start, lease) in enemy_falls() {
                if age == 25 + start {
                    effect.start(EffectOperation::StageActors(lease))?;
                }
            }
        }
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
            // Receiver U maps native X by 0.014273 per unit and V maps native Z by
            // -0.031111 per unit, so the image spans 89.68 x 82.29 world units
            // around frame (0.925, 1.24). A 100-unit-high eye uses fov 2 * atan(41.14 / 100).
            // The capture offsets are frame-local, so the frame rotation turns them with the heading.
            4 => {
                effect.start(EffectOperation::CaptureImage(CaptureRecipe {
                    slot: CaptureSlot(0),
                    view: CaptureView::LookAt {
                        anchor: FRAME,
                        eye: Vec3::new(0.925, 100.0, 1.24),
                        focus: Vec3::new(0.925, 0.0, 1.24),
                        up: Vec3::NEG_Z,
                        fov: 0.7816,
                    },
                    subject: CaptureSubject::Arena(0),
                    key: false,
                    size: UVec2::new(256, 235),
                    ticks: 580,
                }))?;
            }
            5 => {
                for sound in [648, 649, 650] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
                effect.start(EffectOperation::Camera(
                    ShakeRecipe::linear(20, Vec3::Z, 50.0 * BATTLE_SCALE, 0.0).sample()?,
                ))?;
            }
            25 => {
                effect.start(EffectOperation::Mesh(receiver()))?;
                effect.start(EffectOperation::StageActors(enemies()))?;
                effect.start(EffectOperation::Camera(
                    ShakeRecipe::linear(45, Vec3::Z, 100.0 * BATTLE_SCALE, 0.0).sample()?,
                ))?;
            }
            // Stage flags hide the stage over ages 68..558.
            68 => effect.start(EffectOperation::hidden_stage(491))?,
            70 => {
                effect.start(EffectOperation::Mesh(sky_c()))?;
                effect.start(EffectOperation::Mesh(screen::mask()))?;
            }
            85 => {
                effect.start(EffectOperation::ScreenLayer(screen::sky_rectangle()))?;
                for side in [1.0, -1.0] {
                    // Native Q12 scales 0x1f00 and 0x2000 roll 24 and 64 Q12 turns per tick.
                    effect.start(EffectOperation::Mesh(sky_a(SKY_A, side, 7936.0, 24.0)))?;
                    effect.start(EffectOperation::Mesh(sky_a(
                        SKY_A_ADDITIVE,
                        side,
                        8192.0,
                        64.0,
                    )))?;
                }
            }
            150 => effect.start(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                updates: ramp(10)?,
            }))?,
            170 => {
                effect.start(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                    updates: ramp(15)?,
                }))?;
                for sound in [651, 652, 653] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
                effect.start(EffectOperation::Mesh(sky_b()))?;
                // The rectangle sits at the far end of the view behind every
                // model. It covers the rows below the 166-row battle viewport
                // too, because the battle scene draws down to the window bottom.
                effect.start(EffectOperation::ArenaFade {
                    recipe: ArenaFadeRecipe {
                        samples: Cow::Owned(background()),
                        color: BACKGROUND,
                    },
                    target: ArenaTarget::Backdrop {
                        extent: HISTORY_SIZE,
                        depth: None,
                    },
                })?;
                effect.start(EffectOperation::ScreenLayer(screen::strips(&background())))?;
            }
            207 => effect.start(EffectOperation::Model(model(h)))?,
            388 => {
                for sound in [654, 655, 656] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
                effect.start(EffectOperation::Mesh(flash_1()))?;
            }
            430 => effect.start(EffectOperation::Mesh(breath()))?,
            490 => effect.start(EffectOperation::Fragments(breakup()))?,
            520 => {
                for sound in [657, 658, 659] {
                    effect.start(EffectOperation::Sound {
                        voice: SoundVoice::Group,
                        recipe: SoundRecipe::center(sound),
                    })?;
                }
                effect.start(EffectOperation::Mesh(flash_2()))?;
            }
            540 => effect.start(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                updates: ramp(10)?,
            }))?,
            560 => effect.start(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                updates: ramp(10)?,
            }))?,
            _ => {}
        }
        if let Some(sample) = lines {
            effect.start(EffectOperation::Mesh(line(&sample)))?;
        }
        for (index, sample) in rocks.iter().enumerate() {
            effect
                .birth(index as u32)
                .start(EffectOperation::Mesh(rock(sample)))?;
        }
        if age == 561 {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= 580))
    }
}
