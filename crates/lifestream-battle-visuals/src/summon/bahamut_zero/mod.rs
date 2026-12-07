//! Defines Bahamut ZERO's Earth view, flight, charge, beam and impact.
//!
//! [`BahamutZero`] hides the stage and the enemies, shows the Earth at frame 0
//! and lets the summon model rise from it and turn toward the recipients. The
//! model charges a light, fires a beam down onto frame 0, two skies deform in
//! front of the camera and the impact flashes at frame 0, where a ground wave
//! rises, streaks fly out and bombs explode. Runtime controllers own the model,
//! meshes, sprites, camera, backdrop and arena fade.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Captures frame 0; starts the 774-tick camera program at focal length 256, which returns to 512 at 34. |
//! | 5 | Sounds; raises the white overlay over 25 ticks. |
//! | 34 | Hides the stage and the enemies through 654; the background shows black. |
//! | 35 | Shows the two Earth meshes, the star dome, the tiled cosmos and the nebulae through 584; reverses the overlay at 40 over 15. |
//! | 55..=234 | Pans the view a full turn about the eye in four eased phases. |
//! | 235 | Starts `SUN_1` through 344; `SUN_2` follows at 241 through 344. |
//! | 240 | Sounds. |
//! | 258 | Starts the five lens flares through 282. |
//! | 263 | Starts the summon model; it publishes its points from 264, where the camera focus attaches, and shows from 265. |
//! | 265 | The model grows from Q12 scale `0x10` to `0x200`, rises from the Earth and turns a half turn over 304..323. |
//! | 344 | The model moves above frame 0 at full size, shrinks to `0x200` and flickers white over 394..438, flickers at full size through 513, shrinks again, moves and tilts at 529 and is removed after 563. |
//! | 395 | Starts eight radial streaks per tick through 429 and the radial ring through 439 at the beam origin. |
//! | 440 | Sounds; starts the charge light at the mouth through 529 and 16 sparks at the mouth over 440..504. |
//! | 440..=502 | Starts a charge spike per tick at the mouth. |
//! | 515 | Starts the beam in model point 6's frame; from 530 it runs from the beam origin to frame 0 through 584, with its front cap over 530..544. |
//! | 545 | Starts the beam's front flash and the two beam rings. |
//! | 576 | Raises the white overlay over 6 ticks; reverses it at 585 over 6. |
//! | 585 | Starts the two deforming skies in front of the camera through 639. |
//! | 595 | Sounds; shows the rolling sky flash through 604. |
//! | 610 | Starts the sky `TERA_1` flash through 654. |
//! | 655 | Shows the stage and the enemies again and fades the stage to black over 10 ticks. |
//! | 664 | Hides the stage again through 754. |
//! | 665 | Sounds; starts the impact flash pair and the bomb sprites over 665..694. |
//! | 666 | Starts the impact flash, the paired impact shells, the ground wave, five shock rings and the impact streaks over 666..695. |
//! | 725 | Raises the white overlay over 15 ticks; reverses it at 755 over 15. |
//! | 755 | Clears the arena fade and reveals result recipients. |
//! | 775 | Returns after the camera program ends. |
//!
//! The black viewport rectangle over 585..654 draws behind every model, where
//! the hidden stage already leaves the background black.
//!
//! # Differences
//!
//! - Random values come from the invocation's generator, so the radial
//!   streaks, the charge spikes, the shock ring yaws, the impact streaks and
//!   the bombs take other values than the original's generator gives
//!   (randomness exemption).
//! - The impact streaks draw from their birth tick. The original draws them
//!   from the pool pass that follows the streak emitter, which runs on the
//!   birth tick or on the next tick depending on the free callback slots at
//!   age 666. The first draw has zero length in both cases.

mod burst;
mod data;
mod impact;
mod space;

use super::{
    bahamut::ease,
    spike::{self, SpikeFrame},
    Summon,
};
use crate::native::{world, world_vec};
use crate::random::rand15;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_yxz;
use lifestream_battle::authoring::{
    asset::{
        EffectAsset, FramesSource, LmdGeometry, LmdSource, MeshSource, ModelSource, ShapeSource,
        SpriteFrames, SpriteSource, SpriteTextures, TextureSource,
    },
    behavior::{EffectBehavior, EffectContext, Flow},
    recipe::{
        ActorGroup, ActorLease, ActorLeaseKind, ArenaFadeRecipe, ArenaTarget, CameraAttachment,
        CameraCommand, CameraMotion, CameraProgramSource, EffectAnchor, EffectOperation,
        FrameRecipe, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample, ModelAssetId,
        ModelGroups, ModelHide, ModelRecipe, ModelShade, ModelSlot, OverlayRamp, PanRecipe,
        PointSelection, PointTracking, SoundRecipe, SoundVoice, SpriteAssetId, StageCoincident,
        StageSelection,
    },
    schema::{EffectScript, EffectScriptEntry},
    PointPose, BATTLE_SCALE,
};
use lifestream_render::model::ModelDepth;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::battle::{CameraLane, CameraWordEasing};
use rand::{rngs::SmallRng, RngExt};
use std::{
    borrow::Cow,
    f32::consts::{FRAC_1_SQRT_2, TAU},
    num::NonZeroU8,
};

/// Declares Bahamut ZERO's action entry, framed between the invocation and the source actor.
pub(crate) static BAHAMUT_ZERO: EffectScript = EffectScript {
    name: "bahamut_zero",
    assets: BahamutZero::ASSETS,
    entries: &EffectScriptEntry::start(&Summon::new(BahamutZero {
        spike_roll: 0,
        spark_accumulator: 0,
    })),
};

/// Plays Bahamut ZERO's Earth view, flight, charge, beam and impact.
///
/// Frame 0 projects the invocation onto the world Z axis and faces along the signed
/// world Z direction toward source actor 0. Every placement uses that frame.
#[derive(Clone, Copy)]
pub(crate) struct BahamutZero {
    /// Invocation-owned native roll of the latest charge spike, in `0x1000` units per turn.
    pub spike_roll: i32,
    /// Invocation-owned Q8 birth accumulator of the mouth sparks, zero at age 0.
    pub spark_accumulator: i32,
}

/// Defines the first age of the charge spikes.
const SPIKE_AGE: u32 = 440;

/// Defines the number of charge spikes, one per tick.
const SPIKES: u32 = 63;

/// Selects the mouth point: native `(0, 150, -750)` in model point 6's frame.
///
/// Joint frames use Bevy axes, so the native offset converts to `(0, -1.5, 7.5)` at 0.01.
/// The charge light and the charge spikes sit at this point.
const MOUTH: EffectAnchor = EffectAnchor::model_local(
    SUMMON.0,
    PointSelection::Index(6),
    Vec3::new(0.0, -1.5, 7.5),
);

/// Defines the view distance of the spikes: the projection distance `0x200` native units.
const SPIKE_DISTANCE: f32 = 512.0 * BATTLE_SCALE;

/// Builds a charge spike with the next roll after `roll`.
///
/// The roll turns by `0x400 + (rand & 0x7ff)` per birth and by a speed of
/// `32..=63`, with a random sign, per tick. The base half width is
/// `50 * w / 0x1000` pixels at 400 pixels from the apex, where `w` grows from
/// 0 by thirds of `0x600..=0xfff` to full width on ages 3..=9 and shrinks over
/// ages 10 and 11. The apex is raw gray 128 and the base raw `(32, 32, 128)`.
fn charge_spike(random: &mut SmallRng, roll: &mut i32) -> EffectOperation {
    *roll = (*roll + 0x400 + random.random_range(0..0x800)) & 0xfff;
    let mut speed = random.random_range(0..32) + 32;
    if rand15(random) & 0x800 != 0 {
        speed = -speed;
    }
    let size = random.random_range(0..0xa00) + 0x600;
    let frames = (0..12)
        .map(|age: i32| {
            let width = match age {
                0 => 0,
                1 => Q12(1365).mul(size),
                2 => Q12(2730).mul(size),
                10 => Q12(2731).mul(size),
                11 => Q12(1366).mul(size),
                _ => size,
            };
            SpikeFrame {
                roll: *roll + age * speed,
                half_width: 50.0 * Q12(width).to_f32(),
                length: 400.0,
            }
        })
        .collect::<Vec<_>>();
    spike::pool(
        MOUTH,
        true,
        SPIKE_DISTANCE,
        vec![spike::spike(&frames, [128, 128, 128], [32, 32, 128])],
    )
}

/// Identifies the Earth body.
const EARTH_1: MeshAssetId = MeshAssetId(0);
/// Identifies the turning Earth shell.
const EARTH_2: MeshAssetId = MeshAssetId(1);
/// Identifies the charge light.
const BRESS_4: MeshAssetId = MeshAssetId(2);
/// Identifies the beam tube.
const BRESS_5: MeshAssetId = MeshAssetId(3);
/// Identifies the short beam ring.
const BRESS_7: MeshAssetId = MeshAssetId(4);
/// Identifies the long beam ring.
const BRESS_8: MeshAssetId = MeshAssetId(5);
/// Identifies the beam front and impact flash.
const TERA_1: MeshAssetId = MeshAssetId(6);
/// Identifies the shrinking impact flash.
const TERA_2: MeshAssetId = MeshAssetId(7);
/// Identifies the impact shell.
const K01: MeshAssetId = MeshAssetId(8);
/// Identifies the shock ring.
const SONIC_2: MeshAssetId = MeshAssetId(9);
/// Identifies the first deforming sky, `SKY_A` with `SKY_B` displacements.
const SKY_A: MeshAssetId = MeshAssetId(10);
/// Identifies the second deforming sky, `SKY_C` with `SKY_D` displacements.
const SKY_C: MeshAssetId = MeshAssetId(11);
/// Identifies the beam's front cap.
const BRESS_6: MeshAssetId = MeshAssetId(18);

/// Identifies the summon model over its flight, charge and beam.
const SUMMON: ModelSlot = ModelSlot(0);

/// Declares a mesh at a descriptor multiplier, with textures in the battle directory.
const fn mesh(asset: MeshAssetId, descriptor: &'static str, scale: f32, cull: bool) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale,
        texture_directory: Some("ff7/data/battle"),
        cull,
        ..MeshSource::new(asset.0, descriptor, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares a lens flare bank with its single group, texture page and palette row.
const fn lens(
    asset: SpriteAssetId,
    table: &'static str,
    texture: &'static str,
    palette: u8,
) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette,
        ..SpriteSource::new(
            asset.0,
            table,
            SpriteTextures::Single(texture),
            SpriteFrames::Range { start: 0, end: 1 },
            EffectBlend::Additive,
        )
    })
}

/// Declares a loose sky mesh with paired displacement vectors and an additive texture.
///
/// Texture selector `0xac` or `0xae` selects additive semitransparency, and the
/// single palette row of each image draws every quad.
const fn sky_mesh(
    asset: MeshAssetId,
    geometry: &'static str,
    displacement: &'static str,
    texture: &'static str,
    held_quads: u16,
) -> EffectAsset {
    EffectAsset::Lmd(LmdSource {
        asset,
        mesh: LmdGeometry::File(geometry),
        uv_size: None,
        held_quads,
        texture: Some(texture),
        shape: Some(ShapeSource::Displacement(displacement)),
        scale: 1.0,
        blend: EffectBlend::Additive,
        depth: ModelDepth::Automatic,
        palette: 0,
    })
}

impl BahamutZero {
    /// Declares the summon model and the effect meshes.
    ///
    /// Descriptor parameters `0xc8`, `0x0bb8` and `0xc350` select the multipliers
    /// 200, 3000 and 50000.
    pub(crate) const ASSETS: &'static [EffectAsset] = &[
        EffectAsset::Model(ModelSource {
            asset: ModelAssetId(0),
            prefix: "ff7/data/battle/bahamzda",
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                EARTH_1.0,
                "ff7/data/battle/summon/vahamut3/earth_1.rsd",
                MeshBlend::Fixed(EffectBlend::Opaque),
            )
        }),
        EffectAsset::Mesh(MeshSource {
            scale: 200.0,
            ..MeshSource::new(
                EARTH_2.0,
                "ff7/data/battle/summon/vahamut3/earth_2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        mesh(BRESS_4, "ff7/data/battle/bress_4.rsd", 200.0, false),
        mesh(BRESS_5, "ff7/data/battle/bress_5.rsd", 200.0, false),
        mesh(BRESS_7, "ff7/data/battle/bress_7.rsd", 200.0, false),
        mesh(BRESS_8, "ff7/data/battle/bress_8.rsd", 200.0, false),
        mesh(TERA_1, "ff7/data/battle/tera_1.rsd", 3000.0, false),
        mesh(TERA_2, "ff7/data/battle/tera_2.rsd", 200.0, false),
        mesh(K01, "ff7/data/battle/k01.rsd", 50000.0, true),
        mesh(SONIC_2, "ff7/data/battle/sonic_2.rsd", 200.0, false),
        // The first sky's last 22 quads draw the UVs of quad 169.
        sky_mesh(
            SKY_A,
            "ff7/data/battle/sky_a.lmd",
            "ff7/data/battle/sky_b.ply",
            "ff7/data/battle/summon/vahamut3/sky_a.tex",
            22,
        ),
        sky_mesh(
            SKY_C,
            "ff7/data/battle/sky_c.lmd",
            "ff7/data/battle/sky_d.ply",
            "ff7/data/battle/sky_b.tex",
            0,
        ),
        // Descriptor parameter 0x0fa0 selects the multiplier 4000.
        EffectAsset::Mesh(MeshSource {
            scale: 4000.0,
            ..MeshSource::new(
                space::STAR.0,
                "ff7/data/battle/summon/vahamut3/ster.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        mesh(
            space::SUN_1,
            "ff7/data/battle/summon/vahamut3/sun_1.rsd",
            200.0,
            false,
        ),
        mesh(space::SUN_2, "ff7/data/battle/sun_2.rsd", 200.0, false),
        // Each image has a single palette row.
        EffectAsset::Texture(TextureSource {
            asset: space::COSMOS,
            texture: "ff7/data/battle/cosmo_2.tex",
            palette: 0,
        }),
        EffectAsset::Texture(TextureSource {
            asset: space::NEBULA_1,
            texture: "ff7/data/battle/nebula_1.tex",
            palette: 0,
        }),
        EffectAsset::Texture(TextureSource {
            asset: space::NEBULA_2,
            texture: "ff7/data/battle/nebula_2.tex",
            palette: 0,
        }),
        EffectAsset::Texture(TextureSource {
            asset: space::NEBULA_3,
            texture: "ff7/data/battle/nebula_3.tex",
            palette: 0,
        }),
        // The lens pages start at palette row 482; the packed palette words
        // 0x78c8, 0x7908, 0x7948 and 0x7988 select rows 483..486.
        lens(
            space::LENS_1,
            "ff7/data/battle/summon/vahamut3/lens_1.s",
            "ff7/data/battle/lens02.tex",
            space::LENS_PALETTES[0],
        ),
        lens(
            space::LENS_2,
            "ff7/data/battle/lens_2.s",
            "ff7/data/battle/lens01.tex",
            space::LENS_PALETTES[1],
        ),
        lens(
            space::LENS_3,
            "ff7/data/battle/lens_3.s",
            "ff7/data/battle/lens02.tex",
            space::LENS_PALETTES[2],
        ),
        lens(
            space::LENS_4,
            "ff7/data/battle/lens_4.s",
            "ff7/data/battle/lens02.tex",
            space::LENS_PALETTES[3],
        ),
        mesh(
            burst::BRESS_1,
            "ff7/data/battle/summon/vahamut3/bress_1.rsd",
            200.0,
            false,
        ),
        mesh(
            burst::BRESS_2,
            "ff7/data/battle/summon/vahamut3/bress_2.rsd",
            200.0,
            false,
        ),
        mesh(burst::BRESS_3, "ff7/data/battle/bress_3.rsd", 200.0, false),
        mesh(BRESS_6, "ff7/data/battle/bress_6.rsd", 200.0, false),
        // Descriptor parameter 0xcd selects the multiplier 205.
        mesh(
            impact::KIRA_1,
            "ff7/data/battle/summon/vahamut3/kira_1.rsd",
            205.0,
            true,
        ),
        mesh(
            impact::LINE_1,
            "ff7/data/battle/summon/vahamut3/line_1.rsd",
            200.0,
            false,
        ),
        // Texture selector 0xae selects additive semitransparency.
        EffectAsset::Frames(FramesSource {
            asset: impact::EXP2,
            build: impact::wave_frames,
            blend: EffectBlend::Additive,
            depth: ModelDepth::Automatic,
        }),
        // The image has a single palette.
        EffectAsset::Texture(TextureSource {
            asset: impact::EXP2_IMAGE,
            texture: "ff7/data/battle/exp2.tex",
            palette: 0,
        }),
        // Page 0xac selects additive semitransparency; the image has a single palette.
        EffectAsset::Sprite(SpriteSource::table(
            impact::BOMB.0,
            &data::BOMB,
            SpriteTextures::Single("ff7/data/battle/summon/vahamut3/bomb_1.tex"),
            SpriteFrames::Range { start: 0, end: 16 },
            EffectBlend::Additive,
        )),
    ];
}

/// Defines frame 0's origin.
const FRAME: EffectAnchor = EffectAnchor::frame(0, Vec3::ZERO);

/// Defines the beam origin.
///
/// Native `(0, -10000, -10000)` converts to Bevy local `(0, 100, 100)`.
const BEAM_ORIGIN: Vec3 = Vec3::new(0.0, 100.0, 100.0);

/// Defines the beam ring center.
///
/// Native `(0, -3536, -3536)` converts to Bevy local `(0, 35.36, 35.36)`.
/// It lies 5000 native units from frame 0 on the beam line.
const RING_CENTER: Vec3 = Vec3::new(0.0, 35.36, 35.36);

/// Defines the camera program in frame-local Bevy axes, lasting 774 ticks.
///
/// Native `(x, y, z)` becomes Bevy `(x, -y, -z)` at scale 0.01. The focal
/// length is 256 over ticks 0..33. The focus follows the summon model's
/// placement over ticks 264..343.
const CAMERA: CameraProgramSource = CameraProgramSource {
    anchor: FRAME,
    follow: false,
    ticks: 775,
    commands: &[
        CameraCommand::Focal(256),
        CameraCommand::focus(CameraMotion::Set(Vec3::ZERO)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-2.0, 20.0, 2.0))),
        CameraCommand::focus(CameraMotion::Hold(34)),
        CameraCommand::eye(CameraMotion::Interpolate {
            ticks: 34,
            target: Vec3::new(-30.0, 300.0, 30.0),
            easing: CameraWordEasing::Shape(-736),
        }),
        CameraCommand::Focal(512),
        CameraCommand::focus(CameraMotion::Set(Vec3::ZERO)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-1.0, 20.0, 0.5))),
        CameraCommand::focus(CameraMotion::Hold(20)),
        CameraCommand::eye(CameraMotion::Interpolate {
            ticks: 20,
            target: Vec3::new(-10.0, 300.0, 5.0),
            easing: CameraWordEasing::Shape(640),
        }),
        CameraCommand::eye(CameraMotion::Interpolate {
            ticks: 90,
            target: Vec3::new(-12.5, 145.0, 47.5),
            easing: CameraWordEasing::Shape(-511),
        }),
        CameraCommand::focus(CameraMotion::Interpolate {
            ticks: 90,
            target: Vec3::new(-7.5, 22.5, 0.0),
            easing: CameraWordEasing::Shape(-511),
        }),
        CameraCommand::eye(CameraMotion::Interpolate {
            ticks: 90,
            target: Vec3::new(-15.0, 90.0, 90.0),
            easing: CameraWordEasing::Shape(511),
        }),
        CameraCommand::focus(CameraMotion::Interpolate {
            ticks: 90,
            target: Vec3::new(-15.0, 45.0, 0.0),
            easing: CameraWordEasing::Shape(511),
        }),
        CameraCommand::focus(CameraMotion::Hold(30)),
        CameraCommand::eye(CameraMotion::Hold(30)),
        CameraCommand::eye(CameraMotion::Interpolate {
            ticks: 80,
            target: Vec3::new(0.0, 148.0, 150.0),
            easing: CameraWordEasing::Shape(511),
        }),
        // The focus follows the summon model and closes on it over 40 ticks.
        CameraCommand::Attach {
            lane: CameraLane::Focus,
            target: CameraAttachment {
                model: SUMMON,
                point: PointPose::Placement,
            },
        },
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 40,
            target: Vec3::ZERO,
        }),
        CameraCommand::focus(CameraMotion::Hold(40)),
        CameraCommand::Detach(CameraLane::Focus),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(-16.0, 117.5, 105.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-48.0, -2.5, 89.0))),
        CameraCommand::focus(CameraMotion::Hold(20)),
        CameraCommand::eye(CameraMotion::Hold(20)),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(16.0, 117.5, 105.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(48.0, -2.5, 89.0))),
        CameraCommand::focus(CameraMotion::Hold(30)),
        CameraCommand::eye(CameraMotion::Hold(30)),
        CameraCommand::focus(CameraMotion::Set(BEAM_ORIGIN)),
        CameraCommand::eye(CameraMotion::Set(BEAM_ORIGIN)),
        CameraCommand::focus(CameraMotion::Hold(45)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 45,
            target: Vec3::new(0.0, 100.0, 50.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 137.5, 95.4))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-9.6, 137.5, 71.4))),
        CameraCommand::focus(CameraMotion::Hold(68)),
        CameraCommand::eye(CameraMotion::Hold(63)),
        CameraCommand::eye(CameraMotion::Interpolate {
            ticks: 10,
            target: Vec3::new(-80.0, 141.5, 87.4),
            easing: CameraWordEasing::Shape(-511),
        }),
        CameraCommand::focus(CameraMotion::Linear {
            ticks: 5,
            target: Vec3::new(-32.0, 129.5, 87.4),
        }),
        CameraCommand::focus(CameraMotion::Hold(17)),
        CameraCommand::eye(CameraMotion::Hold(17)),
        CameraCommand::focus(CameraMotion::Set(Vec3::ZERO)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-20.0, 160.0, 180.0))),
        CameraCommand::focus(CameraMotion::Hold(55)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 55,
            target: Vec3::new(-10.0, 100.0, 130.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::new(0.0, 200.0, 4.0))),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(0.0, 160.0, 3.0))),
        CameraCommand::focus(CameraMotion::Hold(70)),
        CameraCommand::eye(CameraMotion::Hold(70)),
        CameraCommand::focus(CameraMotion::Set(Vec3::ZERO)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-50.0, 60.0, 50.0))),
        CameraCommand::focus(CameraMotion::Hold(10)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 10,
            target: Vec3::new(-200.0, 200.0, 150.0),
        }),
        CameraCommand::focus(CameraMotion::Hold(90)),
        CameraCommand::eye(CameraMotion::Linear {
            ticks: 90,
            target: Vec3::new(-200.0, 200.0, 150.0),
        }),
        CameraCommand::focus(CameraMotion::Set(Vec3::ZERO)),
        CameraCommand::eye(CameraMotion::Set(Vec3::new(-150.0, 100.0, 50.0))),
        CameraCommand::focus(CameraMotion::Hold(20)),
        CameraCommand::eye(CameraMotion::Hold(20)),
        CameraCommand::End,
    ],
};

/// Returns the arena darkening weight over ages 655..=754.
///
/// Native stage fade `0x1000` over ten ticks from 655 darkens the visible stage
/// to black; age 755 clears it.
fn darkness(age: u32) -> f32 {
    (age.saturating_sub(654) as f32 / 10.0).min(1.0)
}

/// Returns the overlay ramp duration for a nonzero tick count.
fn ramp(updates: u8) -> Result<NonZeroU8> {
    NonZeroU8::new(updates).context("overlay ramp duration is zero")
}

/// Returns the Earth fade toward black at an Earth age, in Q12.
///
/// Native fade is zero over ages 0..109, `0x1000` over 110..199, returns to
/// zero as `0x1000 - (age - 200) * 0x1000 / 55` over 200..254 and stays zero
/// through 549. The fade scales the color toward black and keeps the Earth
/// opaque, so at `0x1000` it is a black disc in front of the cosmos.
fn earth_fade(age: u32) -> i32 {
    match age {
        110..200 => 0x1000,
        200..255 => 0x1000 - Q12::ratio(age as i32 - 200, 55).0,
        _ => 0,
    }
}

/// Defines the first age of the render yaw.
const YAW_AGE: u32 = 55;

/// Defines the render yaw duration in ticks.
const YAW_TICKS: u32 = 180;

/// Returns the native render yaw in Q12 turns at an effect age.
///
/// Over ages 55..=234 the scene turns about the eye in four 45-tick phases. With
/// `k` the phase, `q = (t - 45 * k) * 0x1000 / 45` for `t = age - 55` and the
/// phase easing `[-0x1ff, 0x2ff, -0x3ff, 0x2ff][k]`, the yaw is
/// `(ease(q) << 10 >> 12) + k * 0x400`; it reaches a full turn at the end.
/// The yaw rotates the view-space scene about the native view Y axis, which
/// pans the view; no actor is visible over these ages.
fn render_yaw(age: u32) -> i32 {
    if !(55..235).contains(&age) {
        return 0;
    }
    let t = (age - 55) as i32;
    let phase = t / 45;
    let parameter = match phase {
        0 => -0x1ff,
        1 => 0x2ff,
        2 => -0x3ff,
        _ => 0x2ff,
    };
    let progress = Q12::ratio(t - 45 * phase, 45).0;
    Q12(0x400).mul(ease_q12(progress, parameter)) + phase * 0x400
}

/// Builds an Earth mesh at frame 0 with Q12 scale `0x3000` over 550 ticks.
///
/// The shell turns by native yaw -4 Q12 turns per tick when `turning` is set.
fn earth(asset: MeshAssetId, turning: bool) -> MeshRecipe {
    let samples = (0..550u32)
        .map(|age| MeshSample {
            transform: Transform {
                rotation: euler_yxz(IVec3::new(0, if turning { -4 * age as i32 } else { 0 }, 0)),
                scale: Vec3::splat(3.0),
                ..Transform::IDENTITY
            },
            display_mix: Vec4::new(0.0, 0.0, 0.0, Q12(earth_fade(age)).to_f32()),
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: asset,
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Converts a native frame-local pose to a Bevy frame-local transform.
///
/// Native `(x, y, z)` converts to Bevy `(x, -y, -z)` at 0.01. Native Euler
/// angles and the Q12 scale `0x1000` = 1 apply in the frame's axes.
fn pose(position: IVec3, angles: IVec3, scale: i32) -> Transform {
    Transform {
        translation: world(position),
        rotation: euler_yxz(angles),
        scale: Vec3::splat(Q12(scale).to_f32()),
    }
}

/// Returns the Q12 result of [`ease`] for a Q12 progress.
fn ease_q12(progress: i32, parameter: i16) -> i32 {
    Q12::from_f32_trunc(ease(Q12(progress).to_f32(), parameter)).0
}

/// Defines the model's birth age, a tick before it appears.
const MODEL_AGE: u32 = 263;

/// Builds the summon model in frame 0's axes over ages 263..=563.
///
/// The model publishes its points from age 264, where the camera focus
/// attaches, and appears at 265 with the age-264 pose; its motion stream also
/// starts at 265. Each pose is the state after the age's update:
///
/// | Ages | Native position | Q12 scale | Native yaw from the frame |
/// | --- | --- | --- | --- |
/// | 263..=288 | Starts at `(-2240, -5000, 360)`; adds `(40, -200, -360)` from 266. | `((n * 0x1000 / 25) * 0x1f0 >> 12) + 0x10`, `n = max(age - 264, 0)` | 0 |
/// | 289..=343 | Adds the vector turned by the yaw, weighted by `0x1000 - ease((age - 289) * 0x1000 / 55, 0x02c0)`. | `0x200` | `-0x800 * ((age - 304) * 0x1000 / 20) >> 12` over 304..=323, then `-0x800` |
/// | 344..=393 | `(0, -9750, -10500)` | `0x1000` | `-0x800` |
/// | 394..=438 | Same | `0x200` | `-0x800` |
/// | 439..=528 | Same | `0x1000` | `-0x800` |
/// | 529..=563 | `(0, -10050, -10650)`, native pitch `0x180` | `0x200` | `-0x800` |
///
/// Over 394..=513 the model mixes toward white by the Q12 weight
/// `((sin(n * 0x200) + 0x1000) / 2) >> 2`, `n = age - 394`.
fn summon_model() -> ModelRecipe {
    let step = IVec3::new(40, -200, -360);
    let mut position = IVec3::new(-2240, -5000, 360);
    let mut poses = Vec::with_capacity(301);
    let mut shades = Vec::with_capacity(301);
    for age in MODEL_AGE as i32..564 {
        let (scale, angles) = match age {
            ..289 => {
                let n = (age - 264).max(0);
                if n > 1 {
                    position += step;
                }
                (Q12::ratio(n, 25).mul(0x1f0) + 0x10, IVec3::ZERO)
            }
            289..344 => {
                let yaw = match age {
                    ..304 => 0,
                    304..324 => Q12::ratio(age - 304, 20).mul(-0x800),
                    _ => -0x800,
                };
                let angle = Angle(yaw).radians();
                // Native yaw turns X toward Z: x' = x cos + z sin, z' = -x sin + z cos.
                let turned = IVec3::new(
                    (step.x as f32 * angle.cos() + step.z as f32 * angle.sin()) as i32,
                    step.y,
                    (-step.x as f32 * angle.sin() + step.z as f32 * angle.cos()) as i32,
                );
                let weight = 0x1000 - ease_q12(Q12::ratio(age - 289, 55).0, 0x02c0);
                position += Q12(weight).mul_ivec3(turned);
                (0x200, IVec3::new(0, yaw, 0))
            }
            344..529 => {
                position = IVec3::new(0, -9750, -10500);
                let scale = if (394..439).contains(&age) {
                    0x200
                } else {
                    0x1000
                };
                (scale, IVec3::new(0, -0x800, 0))
            }
            _ => {
                position = IVec3::new(0, -10050, -10650);
                (0x200, IVec3::new(0x180, -0x800, 0))
            }
        };
        poses.push(pose(position, angles, scale));
        let weight = match age {
            394..514 => {
                // A Q12 sine of the angle `n * 0x1000 / 8` in Q12 turns.
                let sine = ((age - 394) as f32 * TAU / 8.0).sin() * 4096.0;
                ((sine as i32 + 0x1000) / 2) >> 2
            }
            _ => 0,
        };
        shades.push(ModelShade {
            tint: Vec4::new(1.0, 1.0, 1.0, Q12(weight).to_f32()),
            additive: false,
        });
    }
    ModelRecipe {
        asset: ModelAssetId(0),
        slot: SUMMON,
        ticks: 301,
        anchor: FRAME,
        poses: Cow::Owned(poses),
        shades: Cow::Owned(shades),
        // The model shows from 265, when the original consumes its appearance event.
        hidden: Cow::Borrowed(&[ModelHide {
            ages: 0..2,
            groups: ModelGroups::All,
        }]),
        frozen: Cow::Borrowed(&[0..2]),
        ..ModelRecipe::DEFAULT
    }
}

/// Builds a deforming sky in camera axes over 55 ticks from age 585.
///
/// The sky sits at native camera-local `(x, y, 4096)`, which converts to Bevy
/// camera-local `(x, -y, -40.96)` at 0.01, with native Euler angles
/// `(pitch, 0x400, 0x400)`:
///
/// | Ages | Native X, Y | Q12 scale | Pitch | Displacement weight |
/// | --- | --- | --- | --- | --- |
/// | 0..=39 | `(i * 40 >> 12) - 40`, `(i * -40 >> 12) - 552`, `i = (age << 12) / 40` | `0x1000` | `0x400` | 0 |
/// | 40..=54 | `0`, `-592` | `0x1000 + (t * 0x600 >> 12)` | `0x400 + (ease(t, -0x2f0) * turn >> 12)` | `ease(t, 0x3ff)` |
///
/// Here `t = (age - 40) * 0x1000 / 15`; `turn` is `0x800` for the first sky
/// and `0x600` for the second.
fn sky(mesh: MeshAssetId, turn: i32) -> MeshRecipe {
    let samples = (0..55_i32)
        .map(|age| {
            let (x, y, scale, pitch, shape) = if age < 40 {
                let i = Q12::ratio(age, 40).0;
                (
                    Q12(i).mul(40) - 40,
                    Q12(i).mul(-40) - 552,
                    0x1000,
                    0x400,
                    0.0,
                )
            } else {
                let t = Q12::ratio(age - 40, 15).0;
                (
                    0,
                    -592,
                    0x1000 + Q12(t).mul(0x600),
                    0x400 + Q12(ease_q12(t, -0x2f0)).mul(turn),
                    Q12(ease_q12(t, 0x3ff)).to_f32(),
                )
            };
            MeshSample {
                transform: pose(
                    IVec3::new(x, y, 4096),
                    IVec3::new(pitch, 0x400, 0x400),
                    scale,
                ),
                shape,
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh,
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        motion: Some(MeshMotion::Eye),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds the camera-facing charge light at the mouth over 90 ticks.
///
/// Q12 scale grows by `age * 0x400 / 75` over 75 ticks, then by
/// `0x400 + (ease(n / 8, 0x04ff) * 0x1c00 >> 12)` over eight, falls by
/// `0x2000 - (ease(n / 2, 0x01ff) * 0x1a00 >> 12)` over two and holds `0x600`
/// for five; `n` counts from each phase's first age.
fn charge() -> MeshRecipe {
    let samples = (0..90_i32)
        .map(|age| {
            let scale = match age {
                0..75 => Q12(ease_q12(Q12::ratio(age, 75).0, 0)).mul(0x400),
                75..83 => 0x400 + Q12(ease_q12(Q12::ratio(age - 75, 8).0, 0x04ff)).mul(0x1c00),
                83..85 => 0x2000 - Q12(ease_q12(Q12::ratio(age - 83, 2).0, 0x01ff)).mul(0x1a00),
                _ => 0x600,
            };
            MeshSample::scaled(Q12(scale).to_f32())
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: BRESS_4,
        anchor: MOUTH,
        animation: MeshAnimation::Samples(samples.into()),
        motion: Some(MeshMotion::Camera),
        ..MeshRecipe::DEFAULT
    }
}

/// Defines the beam ticks attached to model point 6.
const ATTACHED_TICKS: i32 = 15;

/// Defines the beam duration in ticks.
const BEAM_TICKS: i32 = 70;

/// Returns the native beam length at a beam age.
///
/// The length grows by `(age * 0x1000 / 30) * 0x23b5 >> 12` over 30 ticks
/// and holds `0x23b5` (9141) for 40.
fn beam_length(age: i32) -> i32 {
    if age < 30 {
        Q12::ratio(age, 30).mul(0x23b5)
    } else {
        0x23b5
    }
}

/// Returns the beam opacity at a beam age.
///
/// The native fade alternates between `0x80` on even ages and zero on odd ages.
fn beam_opacity(age: i32) -> f32 {
    if age % 2 == 0 {
        1.0 - 128.0 / 4096.0
    } else {
        1.0
    }
}

/// Builds the beam tube in model point 6's frame over its first 15 ticks.
///
/// The tube sits at the point-local native offset `(0, -50, -950)`, which
/// converts to the joint frame's Bevy `(0, 0.5, 9.5)` at 0.01, with native X/Y
/// Q12 scale `0x900` and Z scale `((length * 0x1000 / 5103) << 3) * 0xc00 >> 12`.
fn attached_beam() -> MeshRecipe {
    let samples = (0..ATTACHED_TICKS)
        .map(|age| {
            let stretch = Q12(Q12::ratio(beam_length(age), 5103).0 << 3).mul(0xc00);
            MeshSample {
                transform: Transform {
                    translation: Vec3::new(0.0, 0.5, 9.5),
                    rotation: Quat::IDENTITY,
                    scale: Vec3::new(2.25, 2.25, Q12(stretch).to_f32()),
                },
                opacity: beam_opacity(age),
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: BRESS_5,
        anchor: EffectAnchor::model(SUMMON.0, PointSelection::Index(6)),
        animation: MeshAnimation::Samples(samples.into()),
        motion: Some(MeshMotion::Point(PointTracking::Live)),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds the beam tube from [`BEAM_ORIGIN`] toward frame 0 over beam ages 15..70.
///
/// Native X/Y Q12 scale `0x180` gives 0.375. Native Z scale
/// `length * 0x1000 / 5103` stretches the tube to the beam length.
fn beam() -> MeshRecipe {
    let samples = (ATTACHED_TICKS..BEAM_TICKS)
        .map(|age| MeshSample {
            transform: Transform {
                translation: BEAM_ORIGIN,
                rotation: euler_yxz(IVec3::new(0x200, 0x800, 0x200)),
                scale: Vec3::new(0.375, 0.375, Q12::ratio(beam_length(age), 5103).to_f32()),
            },
            opacity: beam_opacity(age),
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: BRESS_5,
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Returns the frame-local Bevy point at native beam-local Z `z`.
///
/// The beam frame sits at native `(0, -10000, -10000)` with native Euler
/// angles `(0x200, 0x800, 0x200)`, so native local `(0, 0, z)` lies at native
/// `(0, -10000 - z * sin(0x200), -10000 - z * cos(0x200))`. Native `(x, y, z)`
/// converts to Bevy `(x, -y, -z)` at 0.01.
fn beam_point(z: i32) -> Vec3 {
    let native = Vec3::new(0.0, -10000.0, -10000.0)
        + Vec3::new(0.0, -FRAC_1_SQRT_2, -FRAC_1_SQRT_2) * z as f32;
    world_vec(native)
}

/// Builds the beam's front cap over beam ages 15..=29.
///
/// It sits at native beam-local Z `637 - length` with the beam's native Euler
/// angles `(0x200, 0x800, 0x200)` and Q12 scale `0x200`.
fn cap() -> MeshRecipe {
    let samples = (ATTACHED_TICKS..30)
        .map(|age| MeshSample {
            transform: Transform {
                translation: beam_point(637 - beam_length(age)),
                rotation: euler_yxz(IVec3::new(0x200, 0x800, 0x200)),
                scale: Vec3::splat(0.125),
            },
            opacity: beam_opacity(age),
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: BRESS_6,
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds the camera-facing beam front flash over beam ages 30..69.
///
/// It sits at native beam-local Z `300 - 0x23b5`. Q12 scale
/// `ease(n * 0x1000 / 40, 0x02ff) << 5 >> 12` grows over 40 ticks, `n = age - 30`.
fn front() -> MeshRecipe {
    let samples = (0..40)
        .map(|age: i32| {
            MeshSample::scaled(Q12(Q12(0x20).mul(ease_q12(Q12::ratio(age, 40).0, 0x02ff))).to_f32())
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: TERA_1,
        anchor: EffectAnchor::frame(0, beam_point(300 - 0x23b5)),
        animation: MeshAnimation::Samples(samples.into()),
        motion: Some(MeshMotion::Camera),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds a beam ring that grows toward Q12 scale `scale` over `ticks`.
///
/// The ring sits at [`RING_CENTER`] with native Euler angles
/// `(-0x200, 0x800, 0)`, so its flat face circles the beam. Its Q12 scale is
/// `age * 0x1000 / ticks * scale >> 12`. When `fades` is set, native fade stays
/// zero for five ticks and rises by `(age - 5) / (ticks - 5)`, so the ring
/// fades out. Otherwise the ring keeps full brightness.
fn ring(asset: MeshAssetId, ticks: i32, scale: i32, fades: bool) -> MeshRecipe {
    let samples = (0..ticks)
        .map(|age| MeshSample {
            transform: Transform {
                translation: RING_CENTER,
                rotation: euler_yxz(IVec3::new(-0x200, 0x800, 0)),
                scale: Vec3::splat(Q12(Q12::ratio(age, ticks).mul(scale)).to_f32()),
            },
            opacity: match fades {
                true => 1.0 - Q12::ratio((age - 5).max(0), ticks - 5).to_f32(),
                false => 1.0,
            },
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: asset,
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds the camera-facing impact flash pair at frame 0 over 15 ticks.
///
/// `TERA_2` shrinks from Q12 scale `0x7000` by `age * 0x1000 / 15`; `TERA_1`
/// keeps Q12 scale `0x200`.
fn impact() -> [MeshRecipe; 2] {
    let shrinking = (0..15)
        .map(|age: i32| MeshSample::scaled(Q12(0x7000 - Q12::ratio(age, 15).mul(0x7000)).to_f32()))
        .collect::<Vec<_>>();
    [
        MeshRecipe {
            mesh: TERA_2,
            anchor: FRAME,
            animation: MeshAnimation::Samples(shrinking.into()),
            motion: Some(MeshMotion::Camera),
            ..MeshRecipe::DEFAULT
        },
        MeshRecipe {
            mesh: TERA_1,
            anchor: FRAME,
            animation: MeshAnimation::Samples(vec![MeshSample::scaled(0.125); 15].into()),
            motion: Some(MeshMotion::Camera),
            ..MeshRecipe::DEFAULT
        },
    ]
}

/// Builds an impact shell at frame 0 over 89 ticks.
///
/// The outer shell's Q12 scale is `ease(age * 0x1000 / 89, -0x280) << 1`; the
/// inner shell takes `0xf00 / 0x1000` of that scale.
fn shell(factor: f32) -> MeshRecipe {
    let samples = (0..89)
        .map(|age: i32| {
            MeshSample::scaled(factor * Q12(ease_q12(Q12::ratio(age, 89).0, -0x280) << 1).to_f32())
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: K01,
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds a shock ring at native height `y` with Q12 X/Z scale `scale` over 15 ticks.
///
/// The ring takes a random native yaw. Its X/Z scale expands by
/// `scale * ease(age * 0x1000 / 15, -0x280) >> 12`; Y scale stays `0x1000`.
/// The native fade is zero for ten ticks and rises by `(age - 10) / 5`, so the
/// ring fades out. Native -Y is Bevy +Y at 0.01.
fn sonic(y: i32, scale: i32, yaw: i32) -> MeshRecipe {
    let samples = (0..15)
        .map(|age: i32| {
            let width = Q12(Q12(scale).mul(ease_q12(Q12::ratio(age, 15).0, -0x280))).to_f32();
            MeshSample {
                transform: Transform {
                    translation: Vec3::new(0.0, -y as f32 * BATTLE_SCALE, 0.0),
                    rotation: euler_yxz(IVec3::new(0, yaw, 0)),
                    scale: Vec3::new(width, 1.0, width),
                },
                opacity: 1.0 - Q12::ratio((age - 10).max(0), 5).to_f32(),
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: SONIC_2,
        anchor: FRAME,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

impl EffectBehavior for BahamutZero {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let spike = (SPIKE_AGE..SPIKE_AGE + SPIKES)
            .contains(&age)
            .then(|| charge_spike(&mut context.random, &mut self.spike_roll));
        let mut meshes = burst::streaks(age, &mut context.random);
        meshes.extend(burst::sparks(age, &mut self.spark_accumulator));
        meshes.extend(impact::streaks(age, &mut context.random));
        let bombs = impact::bombs(age, &mut context.random);
        // Shock rings take a random native yaw each.
        let yaws: Vec<i32> = if age == impact::WAVE_AGE {
            (0..5)
                .map(|_| context.random.random_range(0..0x1000))
                .collect()
        } else {
            Vec::new()
        };
        let mut effect = context.branch(None, 0);
        if let Some(spike) = spike {
            effect.start(spike)?;
        }
        for mesh in meshes {
            effect.start(EffectOperation::Mesh(mesh))?;
        }
        for bomb in bombs {
            effect.start(EffectOperation::Sprite(bomb))?;
        }
        if (655..755).contains(&age) {
            effect.start(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(vec![darkness(age)]),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Mix,
            })?;
        }
        let sounds: &[u16] = match age {
            5 => &[674, 675, 676],
            240 => &[677, 678, 679],
            440 => &[680, 681, 682],
            595 => &[683, 684, 685],
            665 => &[686, 687, 688],
            _ => &[],
        };
        for sound in sounds {
            effect.start(EffectOperation::Sound {
                voice: SoundVoice::Group,
                recipe: SoundRecipe::center(*sound),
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
                effect.start(EffectOperation::WordCamera(CAMERA.load()?))?;
            }
            5 => effect.start(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                updates: ramp(25)?,
            }))?,
            // Stage flags hide the stage and presentation bits hide the enemies over 34..654.
            34 => {
                effect.start(EffectOperation::hidden_stage(621))?;
                effect.start(EffectOperation::LeaseActors {
                    kind: ActorLeaseKind::Hide,
                    lease: ActorLease {
                        selection: StageSelection::Group(ActorGroup::Enemies),
                        coincident: StageCoincident::Exclude,
                        ticks: 621,
                    },
                })?;
            }
            // The stage stays hidden from 664 until the return at 755.
            664 => effect.start(EffectOperation::hidden_stage(91))?,
            space::SPACE_AGE => {
                effect.start(EffectOperation::Mesh(earth(EARTH_1, false)))?;
                effect.start(EffectOperation::Mesh(earth(EARTH_2, true)))?;
                effect.start(EffectOperation::Mesh(space::star()))?;
                effect.start(EffectOperation::ScreenLayer(space::cosmos()))?;
                for nebula in space::nebulae() {
                    effect.start(EffectOperation::ScreenLayer(nebula))?;
                }
            }
            space::SUN_1_AGE => effect.start(EffectOperation::Mesh(space::sun_1()))?,
            space::SUN_2_AGE => effect.start(EffectOperation::Mesh(space::sun_2()))?,
            space::LENS_AGE => {
                for lens in space::lenses() {
                    effect.start(EffectOperation::Sprite(lens))?;
                }
            }
            40 => effect.start(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                updates: ramp(15)?,
            }))?,
            // The native render yaw turns the view-space scene about the eye; a
            // native yaw converts to a Bevy rotation in camera axes like any native Euler yaw.
            YAW_AGE => effect.start(EffectOperation::Pan(PanRecipe {
                samples: Cow::Owned(
                    (YAW_AGE..YAW_AGE + YAW_TICKS)
                        .map(|age| euler_yxz(IVec3::new(0, render_yaw(age), 0)))
                        .collect(),
                ),
            }))?,
            // The camera focus attaches to the published placement at 264.
            MODEL_AGE => effect.start(EffectOperation::Model(summon_model()))?,
            burst::BURST_AGE => effect.start(EffectOperation::Mesh(burst::ring()))?,
            440 => effect.start(EffectOperation::Mesh(charge()))?,
            515 => {
                effect.start(EffectOperation::Mesh(attached_beam()))?;
            }
            // The beam leaves model point 6 after 15 ticks.
            530 => {
                effect.start(EffectOperation::Mesh(beam()))?;
                effect.start(EffectOperation::Mesh(cap()))?;
            }
            545 => {
                effect.start(EffectOperation::Mesh(front()))?;
                effect.start(EffectOperation::Mesh(ring(BRESS_7, 30, 0x1800, true)))?;
                effect.start(EffectOperation::Mesh(ring(BRESS_8, 40, 0x2000, false)))?;
            }
            576 => effect.start(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                updates: ramp(6)?,
            }))?,
            // The black viewport rectangle over 585..654 matches the hidden stage's black background.
            585 => {
                effect.start(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                    updates: ramp(6)?,
                }))?;
                effect.start(EffectOperation::Mesh(sky(SKY_A, 0x800)))?;
                effect.start(EffectOperation::Mesh(sky(SKY_C, 0x600)))?;
            }
            impact::KIRA_AGE => effect.start(EffectOperation::Mesh(impact::kira()))?,
            impact::SKY_FLASH_AGE => {
                effect.start(EffectOperation::Mesh(impact::sky_flash(TERA_1)))?
            }
            665 => {
                for recipe in impact() {
                    effect.start(EffectOperation::Mesh(recipe))?;
                }
            }
            impact::WAVE_AGE => {
                effect.start(EffectOperation::Mesh(impact::flash(TERA_1)))?;
                effect.start(EffectOperation::Mesh(shell(1.0)))?;
                effect.start(EffectOperation::Mesh(shell(Q12(3840).to_f32())))?;
                effect.start(EffectOperation::Mesh(impact::wave()))?;
                // Native heights -5000..-13000 pair with Q12 X/Z scales 0x7000..0x1600.
                for ((y, scale), yaw) in [
                    (-5000, 0x7000),
                    (-7000, 0x4000),
                    (-9000, 0x2800),
                    (-11000, 0x1c00),
                    (-13000, 0x1600),
                ]
                .into_iter()
                .zip(yaws)
                {
                    effect.start(EffectOperation::Mesh(sonic(y, scale, yaw)))?;
                }
            }
            725 => effect.start(EffectOperation::ScreenOverlay(OverlayRamp::Rise {
                updates: ramp(15)?,
            }))?,
            755 => effect.start(EffectOperation::ScreenOverlay(OverlayRamp::Reverse {
                updates: ramp(15)?,
            }))?,
            _ => {}
        }
        if age == 755 {
            context.reveal_recipients()?;
        }
        Ok(Flow::until(age >= 775))
    }
}
