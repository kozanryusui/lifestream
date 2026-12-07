//! Plays Super Nova's `SATURN` pair and the five planet requests of main counter 871.
//!
//! Every object draws at a fixed pose for its whole lifetime. Meshes use the
//! descriptor flags `0x00b6` (each loaded material keeps its blend) and the
//! request control 128, which gives RGB control 255: the source colors draw
//! unchanged, whatever the packed tint is.
//!
//! | Main counter | Object | Native point | Native Euler (builder) | Q12 scale | Draws |
//! | ---: | --- | --- | --- | --- | ---: |
//! | 566 | `SATURN_2`, then `SATURN_1` | `(0, 0, 0)` | `(0, 0x800, 0x100)` (`Rz * Ry * Rx`) | `0x2000` | 48 |
//! | 871 | `SUN_1` sprite, group 0 | camera-space X/Y of `(0, 0, 0)`, camera-space Z 20000 | camera-aligned | `0x3000` | 118 |
//! | 871 | `MERCURY1` sprite, group 0 | `(1500, 600, 2000)` | camera-aligned | `0x2000` | 118 |
//! | 871 | `EARTH_1` | `(-1800, 0, 8000)` | `(0, 0x800, 0)` | `0x4000` | 118 |
//! | 871 | `MARS_1` | `(1800, -600, 12000)` | `(0, 0x800, 0)` | `0x4000` | 118 |
//! | 871 | `INSEKI_1` | `(-200, 400, 15000)`, from age 91 `(-200, 900, 16000)` | `(0, 0x800, -128)` (`Rz * Ry * Rx`) | `0x1000` | 118 |
//!
//! The `SUN_1` sprite transforms the world origin into camera space and then
//! replaces the camera-space Z with 20000; the camera-space X and Y stay. The
//! `INSEKI_1` mesh moves after the draw of age 90, so age 90 draws the first
//! point and age 91 the second; the move is a jump.
//!
//! # Coordinate space
//!
//! Native world `(x, y, z)` converts to Bevy `(x, -y, -z) * BATTLE_SCALE` in
//! the world-origin frame. Native rotations `R` convert to `C * R * C` with
//! `C = diag(1, -1, -1)`.

use super::stage;
use crate::native::world;
use lifestream_fixed::Q12;

use lifestream_battle::authoring::asset::{EffectBlend, MeshBlend};
use lifestream_battle::authoring::rotation::euler_zyx;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, SpriteFrames, SpriteSource, SpriteTextures},
    recipe::{
        EffectAnchor, EffectOperation, MeshAnimation, MeshAssetId, MeshRecipe, MeshSample,
        RadialSample, SpriteAngle, SpriteAssetId, SpriteChoice, SpritePlayback, SpriteRecipe,
        SpriteSample, SpriteScale, SpriteTrack, TrackPlane,
    },
    BATTLE_SCALE,
};

use bevy::prelude::*;
use std::sync::Arc;

/// Identifies the `SATURN_1` mesh by its resource number 2.
const SATURN_1: usize = 2;

/// Identifies the `SATURN_2` mesh by its resource number 3.
const SATURN_2: usize = 3;

/// Identifies the `INSEKI_1` mesh by its resource number `0x0c`.
const INSEKI: usize = 0x0c;

/// Identifies the `EARTH_1` mesh by its resource number `0x0d`.
const EARTH: usize = 0x0d;

/// Identifies the `MARS_1` mesh by its resource number `0x0e`.
const MARS: usize = 0x0e;

/// Identifies the `SUN_1` sprite bank by its resource number `0x0f`.
const SUN: usize = 0x0f;

/// Identifies the `MERCURY1` sprite bank by its resource number `0x10`.
const MERCURY: usize = 0x10;

/// Defines the main counter of the `SATURN` pair.
const SATURN_COUNTER: u32 = 566;

/// Defines the `SATURN` pair's draws.
const SATURN_DRAWS: usize = 48;

/// Defines the main counter of the five planet requests.
const PLANET_COUNTER: u32 = 871;

/// Defines the draws of each planet request.
const PLANET_DRAWS: usize = 118;

/// Defines the `INSEKI_1` draws at its first point: ages 0..=90.
const INSEKI_FIRST_DRAWS: usize = 91;

/// Defines the camera-space Z of the `SUN_1` sprite in native units.
const SUN_VIEW_DEPTH: f32 = 20000.0;

/// Declares a descriptor-flags `0x00b6` mesh with descriptor multiplier 25.
const fn planet(asset: usize, descriptor: &'static str) -> MeshSource {
    MeshSource {
        scale: 25.0,
        ..MeshSource::new(asset, descriptor, MeshBlend::Source)
    }
}

/// Declares `SATURN_1`.
pub(super) const SATURN_1_ASSET: EffectAsset =
    EffectAsset::Mesh(planet(SATURN_1, "ff7/data/battle/saturn_1.rsd"));

/// Declares `SATURN_2`.
pub(super) const SATURN_2_ASSET: EffectAsset =
    EffectAsset::Mesh(planet(SATURN_2, "ff7/data/battle/saturn_2.rsd"));

/// Declares `INSEKI_1`, whose texture lies in the battle folder.
pub(super) const INSEKI_ASSET: EffectAsset = EffectAsset::Mesh(MeshSource {
    texture_directory: Some("ff7/data/battle"),
    ..planet(INSEKI, "ff7/data/battle/weapon/s_nova/inseki_1.rsd")
});

/// Declares `EARTH_1`.
pub(super) const EARTH_ASSET: EffectAsset =
    EffectAsset::Mesh(planet(EARTH, "ff7/data/battle/weapon/s_nova/earth_1.rsd"));

/// Declares `MARS_1`.
pub(super) const MARS_ASSET: EffectAsset =
    EffectAsset::Mesh(planet(MARS, "ff7/data/battle/mars_1.rsd"));

/// Declares the `SUN_1` sprite bank over `TIM.TIM`.
///
/// Descriptor flags 0x2a39 select additive blending. The packed palette
/// 0x3ef0 is row 251, the image's palette origin, so it selects row 0.
pub(super) const SUN_ASSET: EffectAsset = EffectAsset::Sprite(SpriteSource::new(
    SUN,
    "ff7/data/battle/sun_1.s",
    SpriteTextures::Single("ff7/data/battle/tim.tex"),
    SpriteFrames::Range { start: 0, end: 1 },
    EffectBlend::Additive,
));

/// Declares the `MERCURY1` sprite bank.
///
/// Descriptor flags 0x2a3c draw by source alpha.
/// The packed palette 0x7908 is row 484, the image's palette origin.
pub(super) const MERCURY_ASSET: EffectAsset = EffectAsset::Sprite(SpriteSource::new(
    MERCURY,
    "ff7/data/battle/mercury1.s",
    SpriteTextures::Single("ff7/data/battle/mercury1.tex"),
    SpriteFrames::Range { start: 0, end: 1 },
    EffectBlend::Opaque,
));

/// Returns the `SATURN` and planet operations that start on a main counter.
pub(super) fn operations(counter: u32) -> Vec<EffectOperation> {
    match counter {
        SATURN_COUNTER => {
            let rotation = euler_zyx(IVec3::new(0, 0x800, 0x100));
            // The original submits SATURN_2 before SATURN_1.
            [SATURN_2, SATURN_1]
                .into_iter()
                .map(|mesh| held(mesh, IVec3::ZERO, rotation, 0x2000, SATURN_DRAWS, 0))
                .collect()
        }
        PLANET_COUNTER => {
            let turn = euler_zyx(IVec3::new(0, 0x800, 0));
            let tilt = euler_zyx(IVec3::new(0, 0x800, -128));
            vec![
                planet_sprite(SUN, IVec3::ZERO, 0x3000, Some(SUN_VIEW_DEPTH)),
                planet_sprite(MERCURY, IVec3::new(1500, 600, 2000), 0x2000, None),
                held(
                    EARTH,
                    IVec3::new(-1800, 0, 8000),
                    turn,
                    0x4000,
                    PLANET_DRAWS,
                    0,
                ),
                held(
                    MARS,
                    IVec3::new(1800, -600, 12000),
                    turn,
                    0x4000,
                    PLANET_DRAWS,
                    0,
                ),
                held(
                    INSEKI,
                    IVec3::new(-200, 400, 15000),
                    tilt,
                    0x1000,
                    INSEKI_FIRST_DRAWS,
                    0,
                ),
            ]
        }
        // The second INSEKI_1 clip starts with the draw of age 91, so the move is a jump.
        _ if counter == PLANET_COUNTER + INSEKI_FIRST_DRAWS as u32 => vec![held(
            INSEKI,
            IVec3::new(-200, 900, 16000),
            euler_zyx(IVec3::new(0, 0x800, -128)),
            0x1000,
            PLANET_DRAWS - INSEKI_FIRST_DRAWS,
            0,
        )],
        _ => Vec::new(),
    }
}

/// Builds a mesh that holds a world pose for `draws` battle frames.
///
/// `point` is the native world point, `scale` the uniform Q12 scale and
/// `darkening` the weight toward the black tint in `0..=255`.
pub(super) fn held(
    mesh: usize,
    point: IVec3,
    rotation: Quat,
    scale: i32,
    draws: usize,
    darkening: i32,
) -> EffectOperation {
    let sample = MeshSample {
        transform: Transform {
            translation: world(point),
            rotation,
            scale: Vec3::splat(Q12(scale).to_f32()),
        },
        display_mix: Vec4::new(0.0, 0.0, 0.0, darkening as f32 / 255.0),
        ..MeshSample::IDENTITY
    };
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(mesh),
        anchor: EffectAnchor::frame(stage::FRAME, Vec3::ZERO),
        animation: MeshAnimation::Samples(vec![sample; draws].into()),
        ..MeshRecipe::DEFAULT
    })
}

/// Builds a camera-aligned sprite that holds group 0 of bank `bank` at a native world point.
///
/// `view_depth` replaces the camera-space Z of the transformed point, in
/// native units; `None` keeps the transformed point.
fn planet_sprite(
    bank: usize,
    point: IVec3,
    scale: i32,
    view_depth: Option<f32>,
) -> EffectOperation {
    let radial = match view_depth {
        Some(depth) => RadialSample::ViewDepth {
            depth: depth * BATTLE_SCALE,
        },
        None => RadialSample::Offset { distance: 0.0 },
    };
    let sample = SpriteSample {
        offset: Vec2::ZERO,
        scale: Vec2::ONE,
        roll: 0.0,
        radial,
    };
    EffectOperation::Sprite(SpriteRecipe {
        assets: SpriteChoice::Fixed(SpriteAssetId(bank)),
        playback: SpritePlayback::Hold {
            frame: SpriteChoice::Fixed(0),
            ticks: PLANET_DRAWS as u16,
        },
        anchor: EffectAnchor::frame(stage::FRAME, world(point)),
        scale: SpriteScale::uniform(Q12(scale).to_f32()),
        track: Some(Arc::new(SpriteTrack {
            samples: vec![sample; PLANET_DRAWS].into(),
            orientation: SpriteAngle::Fixed { angle: 0.0 },
            plane: TrackPlane::Camera,
        })),
        ..SpriteRecipe::DEFAULT
    })
}
