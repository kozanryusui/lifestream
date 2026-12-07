//! Defines GEKI2, a ground eruption at the arena center that throws rocks and hits every recipient.
//!
//! Beast Sword, Demon Rush, Electromag and Sephiroth Shock play
//! [`GEKI2`](crate::enemy::geki2::GEKI2). [`Geki2`] is a mask-wide owner. The central meshes stand
//! at the native world origin; the late parts start at each recipient.
//!
//! # Timeline
//!
//! | Age | Operations |
//! | --- | --- |
//! | 0 | Plays sound group 0 (`0x173` and `0x7c`) and darkens the arena to black over 16 ticks. |
//! | 0, 2, 4 | Starts a `WA` ring at native `(0, -800, 0)` for ten ticks. |
//! | 5..=19 | Draws the `DOMU` pair, the `HIKARI1` glow and the `OKURI` mesh; starts a `GEKI2` mesh on ages 5, 10 and 15. |
//! | 5..=19 | Starts an `ISI` rock, a `HAHEN1` fragment and four `KEMU1` puffs on a ground ring of native radius `age * 360`. |
//! | 6..=20 | Moves the camera focus up and down by 32 native units. |
//! | 25 | Starts a `BAKU1` mesh below each recipient, eight bouncing `HAHEN1` fragments at each recipient and plays sound `0xfa`. |
//! | 26..=32 | Starts a `JO_C01` spark near each recipient. |
//! | 34..=42 | Starts a `KEMU1` puff near each recipient. |
//! | 35 | Reveals every result and lightens the arena over 16 ticks. |
//! | 55 | Returns. |
//!
//! # Central meshes
//!
//! The meshes face world axes. Controls below 128 keep `2 * control` of 255
//! of the colors; the `0xa8` fade control `f` keeps `255 - (f >> 4)`.
//!
//! | Mesh | Ages | Q12 scale X/Y/Z | Control |
//! | --- | --- | --- | --- |
//! | `DOMU1..4` pair | `a = 0..=14` from age 5 | uniform `a * 640` | first `DOMU1 + a % 4`: `128 - 8a`; second `DOMU1 + (a + 1) % 4`: `64 - 4a` |
//! | `OKURI6, 2, 3, 5` | `a = 0..=14` from age 5, mesh `a % 4` | `(a * 512, 0x2000, a * 512)` | `128 - 6a` |
//! | `GEKI2` | `a = 0..=14` | `(a * 1536, 0x2000, a * 1536)` | `128 - 8a` |
//! | `WA` | `a = 0..=9` | `(a * 3200, 0x2000, a * 3200)` | fade `a * 409` |
//!
//! The glow draws `HIKARI1` group 0 at the origin at Q12 scale `0x2000` and
//! gray `64 - 4a`.
//!
//! # Ground ring
//!
//! Each part of age `t` sits at a random angle on the native ground circle of
//! radius `t * 360` around the origin. The rock is a random `ISI1..4` mesh at
//! Q12 scale `0x1000`; it starts at a random native Z turn, and after each draw
//! it rises by 100 native units and turns by `0x100`. Its control is
//! `128 - 8a` for 15 draws. The fragment holds a random `HAHEN1` group of 6 at
//! Q12 `0x2000` and gray `128 - 8a`, rising by 300 native units after each of
//! its 15 draws; as an actor-pool child it draws from the next tick. The puffs
//! play their `KEMU1` groups at Q12 `0x2000`.
//!
//! # Recipient parts
//!
//! The mesh stands on the ground below the recipient's first attachment for
//! 15 ticks: it turns by native Y `64` per tick, its Q12 axes are
//! `(0x3000, 0x2000, 0x3000) + 0x100 * a` and its control is `128 - 4a`. A
//! bouncing fragment starts at the recipient's first attachment with native
//! velocity `trunc(Rx(x) * Rz(z) * (0, m, 0))`, `m = -200 + 2 * (random % 100)
//! - 100` and angles `random % 800 - 400`. After each draw it moves, reflects
//! a positive native Y to zero with a negated Y velocity, gains 20 native
//! units of Y velocity and rolls by `0x200`. It holds a random group of 6:
//! Q12 scale `0x1400` for groups 0..=3 and `0x2000` for 4..=5, gray 128
//! through draw 7 and `(15 - a) * 16` after, for 15 draws, from the tick after
//! its birth. The sparks sit at native X/Z offsets in `[-600, 599]` and Y
//! offsets in `[-499, 0]`; the late puffs at XYZ offsets in `[-600, 599]`.
//!
//! # Camera
//!
//! On ages 5..=19 the camera focus moves by native Y `-32` on odd ages and
//! `+32` on even ages; the change reaches the view on the next frame.
//!
//! # Differences
//!
//! - The game leaves a bouncing fragment's roll word uninitialized; the
//!   definition starts it at a random angle. Category: uninitialized values.

use super::frames::continued;
use crate::native::{world_float, world_vec};
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::recipe::{RampTop, StageRamp};
use lifestream_battle::authoring::rotation::angular_rate;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    behavior::{EffectBehavior, EffectContext, Flow},
    color,
    recipe::{
        ArenaFadeRecipe, ArenaTarget, CameraOffset, CameraRecipe, EffectAnchor, EffectOperation,
        FrameHeading, FrameRecipe, FrameSlot, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample,
        ParticleDistribution, ParticleIntegrator, ParticleRecipe, PointSelection, SoundRecipe,
        SoundVoice, SpriteAngle, SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback,
        SpriteRecipe, SpriteRotation, SpriteScale, VectorSpread,
    },
    schema::{EffectScript, EffectScriptEntry},
};

use anyhow::Result;
use bevy::prelude::*;
use rand::RngExt;
use std::{borrow::Cow, sync::Arc};

const IMPACT_SOUND: u16 = 0xfa;

/// Declares GEKI2's meshes and sprite banks and its dispatch entry.
///
/// Mesh files and textures that the effect directory lacks load from the
/// battle directory. Palette rows are each table's packed palette `>> 6`
/// minus the texture's palette origin 480.
pub(crate) static GEKI2: EffectScript = EffectScript {
    name: "geki2",
    assets: &[
        // Native descriptor multiplier 50 precedes world-unit conversion.
        EffectAsset::Mesh(MeshSource {
            scale: 50.0,
            texture_directory: Some("ff7/data/battle"),
            cull: false,
            ..MeshSource::new(
                ERUPTION.0,
                "ff7/data/battle/special/geki2/geki2.rsd",
                MeshBlend::Fixed(EffectBlend::Additive),
            )
        }),
        mesh(
            DOMU[0].0,
            "ff7/data/battle/special/geki2/domu1.rsd",
            Some(ROOT),
            true,
        ),
        mesh(DOMU[1].0, "ff7/data/battle/domu2.rsd", None, true),
        mesh(
            DOMU[2].0,
            "ff7/data/battle/special/geki2/domu3.rsd",
            Some(ROOT),
            true,
        ),
        mesh(DOMU[3].0, "ff7/data/battle/domu4.rsd", None, true),
        mesh(OKURI[0].0, "ff7/data/battle/okuri6.rsd", None, true),
        mesh(
            OKURI[1].0,
            "ff7/data/battle/special/geki2/okuri2.rsd",
            None,
            true,
        ),
        mesh(OKURI[2].0, "ff7/data/battle/okuri3.rsd", Some(FOLDER), true),
        mesh(OKURI[3].0, "ff7/data/battle/okuri5.rsd", None, true),
        mesh(
            ROCKS[0].0,
            "ff7/data/battle/special/geki2/isi1.rsd",
            None,
            true,
        ),
        mesh(
            ROCKS[1].0,
            "ff7/data/battle/special/geki2/isi2.rsd",
            None,
            true,
        ),
        mesh(
            ROCKS[2].0,
            "ff7/data/battle/special/geki2/isi3.rsd",
            None,
            true,
        ),
        mesh(
            ROCKS[3].0,
            "ff7/data/battle/special/geki2/isi4.rsd",
            None,
            true,
        ),
        mesh(
            BURST.0,
            "ff7/data/battle/special/geki2/baku1.rsd",
            None,
            true,
        ),
        mesh(RING.0, "ff7/data/battle/special/geki2/wa.rsd", None, false),
        // Packed palette 0x7a07 gives row 8 of the stage page `seffect1`.
        sprite(
            PUFF,
            "ff7/data/battle/special/geki2/kemu1.s",
            "ff7/data/battle/seffect1.tex",
            8,
            8,
        ),
        // Packed palette 0x7888 gives row 2.
        sprite(
            FRAGMENT,
            "ff7/data/battle/special/geki2/hahen1.s",
            PAGE,
            6,
            2,
        ),
        // Packed palette 0x79c8 gives row 7.
        sprite(GLOW, "ff7/data/battle/special/geki2/hikari1.s", PAGE, 1, 7),
        // Packed palette 0x7e07 gives row 24 of the stage page `seffect3`.
        sprite(
            SPARK,
            "ff7/data/battle/special/geki2/jo_c01.s",
            "ff7/data/battle/seffect3.tex",
            8,
            24,
        ),
    ],
    entries: &EffectScriptEntry::start(&Geki2),
};

/// Defines the battle directory that holds textures the effect directory lacks.
const ROOT: &str = "ff7/data/battle";
/// Defines the effect directory, which holds the `OKURI3` texture.
const FOLDER: &str = "ff7/data/battle/special/geki2";
/// Defines the texture page of the fragments and the glow.
const PAGE: &str = "ff7/data/battle/special/geki2/geki00.tex";

/// Declares mesh `asset` at descriptor multiplier 25 with an optional texture directory.
const fn mesh(
    asset: usize,
    path: &'static str,
    textures: Option<&'static str>,
    cull: bool,
) -> EffectAsset {
    EffectAsset::Mesh(MeshSource {
        scale: 25.0,
        texture_directory: textures,
        cull,
        ..MeshSource::new(asset, path, MeshBlend::Fixed(EffectBlend::Additive))
    })
}

/// Declares sprite bank `asset` from table `table`, playing its first `groups` groups under palette row `palette`.
const fn sprite(
    asset: SpriteAssetId,
    table: &'static str,
    texture: &'static str,
    groups: usize,
    palette: u8,
) -> EffectAsset {
    EffectAsset::Sprite(SpriteSource {
        palette,
        ..SpriteSource::new(
            asset.0,
            table,
            SpriteTextures::Single(texture),
            SpriteFrames::Range {
                start: 0,
                end: groups,
            },
            EffectBlend::Additive,
        )
    })
}

/// Identifies the `GEKI2` eruption mesh.
const ERUPTION: MeshAssetId = MeshAssetId(0);
/// Identifies the `DOMU1..4` meshes.
const DOMU: [MeshAssetId; 4] = [
    MeshAssetId(1),
    MeshAssetId(2),
    MeshAssetId(3),
    MeshAssetId(4),
];
/// Identifies the `OKURI6`, `OKURI2`, `OKURI3` and `OKURI5` meshes.
const OKURI: [MeshAssetId; 4] = [
    MeshAssetId(5),
    MeshAssetId(6),
    MeshAssetId(7),
    MeshAssetId(8),
];
/// Identifies the `ISI1..4` rock meshes.
const ROCKS: [MeshAssetId; 4] = [
    MeshAssetId(9),
    MeshAssetId(10),
    MeshAssetId(11),
    MeshAssetId(12),
];
/// Identifies the recipient `BAKU1` mesh.
const BURST: MeshAssetId = MeshAssetId(13);
/// Identifies the `WA` ring mesh.
const RING: MeshAssetId = MeshAssetId(14);

/// Identifies the `KEMU1` puff bank.
const PUFF: SpriteAssetId = SpriteAssetId(0);
/// Identifies the `HAHEN1` fragment bank.
const FRAGMENT: SpriteAssetId = SpriteAssetId(1);
/// Identifies the `HIKARI1` glow bank.
const GLOW: SpriteAssetId = SpriteAssetId(2);
/// Identifies the `JO_C01` spark bank.
const SPARK: SpriteAssetId = SpriteAssetId(3);

/// Selects the puff palette row.
const PUFF_PALETTE: u8 = 8;
/// Selects the fragment palette row.
const FRAGMENT_PALETTE: u8 = 2;
/// Selects the glow palette row.
const GLOW_PALETTE: u8 = 7;
/// Selects the spark palette row.
const SPARK_PALETTE: u8 = 24;

/// Identifies the world-origin frame with world axes.
const WORLD: usize = 0;

/// Defines the number of draws of the central meshes and the ground ring parts.
const DRAWS: i32 = 15;

/// Defines the stage fade ramp duration in battle frames.
const FADE_TICKS: u32 = 16;

/// Defines the age that reveals the results and starts the arena's return.
const REVEAL_AGE: u32 = 35;

/// Defines the age on which the root returns.
const RETURN_AGE: u32 = 55;

/// Plays the eruption, the ground ring, the recipient parts and the result reveal.
#[derive(Clone, Copy)]
struct Geki2;

/// Returns a native point at a random angle on the ground circle of `radius` around the origin.
///
/// The offset is `(cos a * r >> 12, 0, sin a * r >> 12)`.
fn ring_point(context: &mut EffectContext, radius: i32) -> IVec3 {
    let angle = context.random.random_range(0..4096) as f32 * Angle::RADIANS_PER_UNIT;
    let (cos, sin) = (
        Q12::from_f32_trunc(angle.cos()).0,
        Q12::from_f32_trunc(angle.sin()).0,
    );
    IVec3::new(Q12(cos).mul(radius), 0, Q12(sin).mul(radius))
}

/// Builds a mesh clip of `mesh` at native `point` from the world origin with per-draw samples.
fn clip(mesh: MeshAssetId, point: IVec3, samples: Arc<[MeshSample]>) -> EffectOperation {
    EffectOperation::Mesh(MeshRecipe {
        anchor: EffectAnchor::frame(WORLD, world_float(point)).unshifted(),
        mesh,
        animation: MeshAnimation::Samples(samples),
        ..MeshRecipe::DEFAULT
    })
}

/// Returns a sample at Q12 axes `scale` that keeps `mix` of the colors.
fn sample(scale: Vec3, mix: Vec4) -> MeshSample {
    MeshSample {
        transform: Transform {
            scale: scale / 4096.0,
            ..Transform::IDENTITY
        },
        display_mix: mix,
        ..MeshSample::IDENTITY
    }
}

/// Builds the `WA` ring started on age 0, 2 or 4.
fn ring() -> EffectOperation {
    let samples = (0..10)
        .map(|age| {
            let scale = (age * 3200) as f32;
            // Fade control age * 409 keeps 255 - (control >> 4) of 255.
            sample(
                Vec3::new(scale, 8192.0, scale),
                color::keep(color::inverse_level(age * 409)),
            )
        })
        .collect();
    clip(RING, IVec3::new(0, -800, 0), samples)
}

/// Builds the `GEKI2` eruption mesh started on age 5, 10 or 15.
fn eruption() -> EffectOperation {
    let samples = (0..DRAWS)
        .map(|age| {
            let scale = (age * 1536) as f32;
            sample(
                Vec3::new(scale, 8192.0, scale),
                color::keep(color::modulation(128 - 8 * age)),
            )
        })
        .collect();
    clip(ERUPTION, IVec3::ZERO, samples)
}

/// Builds the one-frame `DOMU` pair, `OKURI` mesh and glow of compositor age `age` in `0..15`.
fn compositor(age: i32) -> [EffectOperation; 4] {
    let index = age as usize % 4;
    let uniform = Vec3::splat((age * 640) as f32);
    let okuri = (age * 512) as f32;
    // The meshes continue their draws of the previous compositor age.
    [
        continued(
            clip(
                DOMU[index],
                IVec3::ZERO,
                Arc::new([sample(
                    uniform,
                    color::keep(color::modulation(128 - 8 * age)),
                )]),
            ),
            0,
        ),
        continued(
            clip(
                DOMU[(index + 1) % 4],
                IVec3::ZERO,
                Arc::new([sample(
                    uniform,
                    color::keep(color::modulation(64 - 4 * age)),
                )]),
            ),
            1,
        ),
        continued(
            clip(
                OKURI[index],
                IVec3::ZERO,
                Arc::new([sample(
                    Vec3::new(okuri, 8192.0, okuri),
                    color::keep(color::modulation(128 - 6 * age)),
                )]),
            ),
            2,
        ),
        // The glow draws group 0 for one frame at gray 64 - 4 * age.
        sprite_at(
            GLOW,
            GLOW_PALETTE,
            EffectAnchor::frame(WORLD, Vec3::ZERO).unshifted(),
            Vec3::ZERO,
            SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(0),
                ticks: 1,
            },
            2.0,
            color::modulation(64 - 4 * age),
        ),
    ]
}

/// Builds an `ISI` rock of variant `variant` at native ground point `point`, starting at native Z turn `turn`.
fn rock(variant: usize, point: IVec3, turn: i32) -> EffectOperation {
    let samples = (0..DRAWS)
        .map(|age| MeshSample {
            transform: Transform {
                // The rock rises by 100 native units per draw; Bevy Y is up.
                translation: Vec3::new(0.0, age as f32, 0.0),
                // Native Z turns reverse in Bevy axes.
                rotation: Quat::from_rotation_z(-Angle(turn + 256 * age).radians()),
                ..Transform::IDENTITY
            },
            display_mix: color::keep(color::modulation(128 - 8 * age)),
            ..MeshSample::IDENTITY
        })
        .collect();
    clip(ROCKS[variant % 4], point, samples)
}

/// Builds a sprite of bank `asset` at `anchor` plus the Bevy offset `offset`.
///
/// `scale` is the sprite scale over Q12 `0x1000` and `gray` the display factor of the request gray.
fn sprite_at(
    asset: SpriteAssetId,
    palette: u8,
    anchor: EffectAnchor,
    offset: Vec3,
    playback: SpritePlayback,
    scale: f32,
    gray: f32,
) -> EffectOperation {
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor,
            assets: SpriteChoice::Fixed(asset),
            palettes: SpriteChoice::Fixed(palette),
            playback,
            scale: SpriteScale::uniform(scale),
            color: SpriteColor::gray(gray),
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: offset },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds a ground ring fragment at native ground point `point` holding group `group`.
fn ring_fragment(point: IVec3, group: usize) -> EffectOperation {
    // The fragment rises by 300 native units after each draw; Bevy Y is up.
    let path: Arc<[Vec3]> = (0..DRAWS)
        .map(|age| Vec3::new(0.0, 3.0 * age as f32, 0.0))
        .collect();
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::frame(WORLD, world_float(point)).unshifted(),
            assets: SpriteChoice::Fixed(FRAGMENT),
            palettes: SpriteChoice::Fixed(FRAGMENT_PALETTE),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(group),
                ticks: DRAWS as u16,
            },
            // Native Q12 scale 0x2000 is 2.0.
            scale: SpriteScale::uniform(2.0),
            // Native RGB 128 - 8 * age ends at 16 on age 14.
            color: SpriteColor::Fade {
                from: Vec4::ONE,
                to: Vec3::splat(color::modulation(16)).extend(1.0),
                start: 0,
                end: 14,
            },
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::Path(path),
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds a bouncing fragment at the branch recipient's first attachment.
fn bouncing_fragment(context: &mut EffectContext) -> EffectOperation {
    let magnitude = -200 + 2 * context.random.random_range(0..100) - 100;
    let x = Angle(context.random.random_range(0..800) - 400).radians();
    let z = Angle(context.random.random_range(0..800) - 400).radians();
    let mut velocity = (Mat3::from_rotation_x(x)
        * Mat3::from_rotation_z(z)
        * Vec3::new(0.0, magnitude as f32, 0.0))
    .trunc();
    let group = context.random.random_range(0..6_usize);
    let mut position = Vec3::ZERO;
    let mut path = Vec::with_capacity(DRAWS as usize);
    for _ in 0..DRAWS {
        path.push(world_vec(position));
        position += velocity;
        if position.y > 0.0 {
            position.y = 0.0;
            velocity.y = -velocity.y;
        }
        velocity.y += 20.0;
    }
    // Native Q12 scale 0x1400 for groups 0..=3 and 0x2000 for 4..=5.
    let scale = if group < 4 { 1.25 } else { 2.0 };
    EffectOperation::ParticleBurst(ParticleRecipe {
        sprite: SpriteRecipe {
            anchor: EffectAnchor::recipient(PointSelection::Attachment(0)).unshifted(),
            assets: SpriteChoice::Fixed(FRAGMENT),
            palettes: SpriteChoice::Fixed(FRAGMENT_PALETTE),
            playback: SpritePlayback::Hold {
                frame: SpriteChoice::Fixed(group),
                ticks: DRAWS as u16,
            },
            scale: SpriteScale::uniform(scale),
            rotation: SpriteRotation {
                phase: SpriteAngle::Random,
                // Native view Y reverses, so roll +0x200 per tick turns negative.
                speed: -angular_rate(0x200 as f32),
            },
            // Native RGB 128 through draw 7, then (15 - age) * 16 to 16 at draw 14.
            color: SpriteColor::Fade {
                from: Vec4::ONE,
                to: Vec3::splat(color::modulation(16)).extend(1.0),
                start: 7,
                end: 14,
            },
            ..SpriteRecipe::DEFAULT
        },
        count: 1,
        distribution: ParticleDistribution::Independent {
            position: VectorSpread::Fixed { value: Vec3::ZERO },
            velocity: VectorSpread::Fixed { value: Vec3::ZERO },
        },
        integrator: ParticleIntegrator::Path(path.into()),
        ..ParticleRecipe::DEFAULT
    })
}

/// Builds the recipient `BAKU1` mesh on the ground below the branch recipient.
fn burst() -> EffectOperation {
    let samples: Arc<[MeshSample]> = (0..DRAWS)
        .map(|age| {
            let grow = (age * 256) as f32;
            MeshSample {
                transform: Transform {
                    // Native Y turns of 64 per tick reverse in Bevy axes.
                    rotation: Quat::from_rotation_y(-Angle(age * 64).radians()),
                    scale: Vec3::new(12288.0 + grow, 8192.0 + grow, 12288.0 + grow) / 4096.0,
                    ..Transform::IDENTITY
                },
                display_mix: color::keep(color::modulation(128 - 4 * age)),
                ..MeshSample::IDENTITY
            }
        })
        .collect();
    EffectOperation::Mesh(MeshRecipe {
        anchor: EffectAnchor::recipient(PointSelection::Attachment(0))
            .unshifted()
            .ground(),
        mesh: BURST,
        animation: MeshAnimation::Samples(samples),
        ..MeshRecipe::DEFAULT
    })
}

/// Defines the camera focus moves of ages 5..=19 in Bevy world units, one per view frame.
///
/// Native focus Y `-32` on odd ages and `+32` on even ages becomes Bevy Y
/// `-y * 0.01`.
const SHAKE: CameraRecipe = CameraRecipe {
    ticks: 15,
    samples: Cow::Borrowed(&[
        focus(0.32),
        focus(-0.32),
        focus(0.32),
        focus(-0.32),
        focus(0.32),
        focus(-0.32),
        focus(0.32),
        focus(-0.32),
        focus(0.32),
        focus(-0.32),
        focus(0.32),
        focus(-0.32),
        focus(0.32),
        focus(-0.32),
        focus(0.32),
    ]),
};

/// Returns a camera offset that moves the focus by `y` Bevy world units.
const fn focus(y: f32) -> CameraOffset {
    CameraOffset {
        focus: Vec3::new(0.0, y, 0.0),
        ..CameraOffset::ZERO
    }
}

impl EffectBehavior for Geki2 {
    fn tick(&mut self, context: &mut EffectContext) -> Result<Flow> {
        let age = context.age;
        let mut operations = Vec::new();
        if age == 0 {
            // A zero axis mask places the frame at the world origin; heading +Z keeps world axes.
            operations.push(EffectOperation::CaptureFrame(FrameRecipe {
                slot: FrameSlot(WORLD),
                origin: EffectAnchor::INVOCATION,
                axes: Vec3::ZERO,
                heading: FrameHeading::Direction(Vec3::Z),
                offset: Vec3::ZERO,
                reach: None,
                floor: false,
            }));
            for sound in [0x173, 0x7c] {
                operations.push(EffectOperation::Sound {
                    voice: SoundVoice::Group,
                    recipe: SoundRecipe::center(sound),
                });
            }
            operations.push(EffectOperation::ArenaFade {
                recipe: ArenaFadeRecipe {
                    samples: Cow::Owned(
                        StageRamp::q16(0x1000, FADE_TICKS, REVEAL_AGE, FADE_TICKS, RampTop::Peak)
                            .weights(REVEAL_AGE + FADE_TICKS + 1),
                    ),
                    color: Vec3::ZERO,
                },
                target: ArenaTarget::Modulate,
            });
        }
        if age < 5 && age.is_multiple_of(2) {
            operations.push(ring());
        }
        if (5..20).contains(&age) {
            operations.extend(compositor(age as i32 - 5));
            if age.is_multiple_of(5) {
                operations.push(eruption());
            }
            let radius = age as i32 * 360;
            let rock_point = ring_point(context, radius);
            let variant = context.random.random_range(0..4_usize);
            let turn = context.random.random_range(0..4096);
            operations.push(rock(variant, rock_point, turn));
            for _ in 0..4 {
                let point = ring_point(context, radius);
                operations.push(sprite_at(
                    PUFF,
                    PUFF_PALETTE,
                    EffectAnchor::frame(WORLD, world_float(point)).unshifted(),
                    Vec3::ZERO,
                    SpritePlayback::Bank,
                    2.0,
                    1.0,
                ));
            }
        }
        // The actor-pool fragments of ages 5..=19 draw from the next tick.
        if (6..21).contains(&age) {
            let point = ring_point(context, (age as i32 - 1) * 360);
            let group = context.random.random_range(0..6_usize);
            operations.push(ring_fragment(point, group));
        }
        if age == 6 {
            operations.push(EffectOperation::Camera(SHAKE));
        }
        if age == 25 {
            operations.push(EffectOperation::sound(SoundRecipe::center(IMPACT_SOUND)));
        }
        if age == REVEAL_AGE {
            context.reveal_recipients()?;
        }
        let mut root = context.branch(None, 0);
        root.start_all(operations)?;
        for recipient in 0..context.recipients {
            let mut operations = Vec::new();
            if age == 25 {
                operations.push(burst());
            }
            // The actor-pool fragments of age 25 draw from the next tick.
            if age == 26 {
                for _ in 0..8 {
                    operations.push(bouncing_fragment(context));
                }
            }
            if (26..33).contains(&age) {
                let offset = IVec3::new(
                    context.random.random_range(-600..600),
                    -context.random.random_range(0..500),
                    context.random.random_range(-600..600),
                );
                operations.push(sprite_at(
                    SPARK,
                    SPARK_PALETTE,
                    EffectAnchor::recipient(PointSelection::Attachment(0)).unshifted(),
                    world_float(offset),
                    SpritePlayback::Bank,
                    2.0,
                    1.0,
                ));
            }
            if (34..43).contains(&age) {
                let offset = IVec3::new(
                    context.random.random_range(-600..600),
                    context.random.random_range(-600..600),
                    context.random.random_range(-600..600),
                );
                operations.push(sprite_at(
                    PUFF,
                    PUFF_PALETTE,
                    EffectAnchor::recipient(PointSelection::Attachment(0)).unshifted(),
                    world_float(offset),
                    SpritePlayback::Bank,
                    2.0,
                    1.0,
                ));
            }
            let mut branch = context.branch(Some(recipient), 0);
            branch.start_all(operations)?;
        }
        Ok(Flow::until(age >= RETURN_AGE))
    }
}
