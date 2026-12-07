//! Draws Super Nova's cosmos mesh, star field and nebula quads from main counter 21 through 1378.
//!
//! Main counter 21 starts four parts that draw on each battle frame until the
//! field gate closes on main counter 1378; each draws on that counter and then
//! retires. The original draws them while the gate is open, so they cover 1358
//! battle frames. All parts follow the camera position and keep world axes:
//! the original composes the view rotation with a zero or camera-space
//! translation.
//!
//! | Part | Original request | Lifestream |
//! | --- | --- | --- |
//! | Cosmos | `COSMO_1.RSD` (descriptor scale 1500), Q12 scale `0x6000`, zero angles, camera-space `(0, 0, 2000)` | [`MeshMotion::EyeFrame`] mesh at camera-local `(0, 0, -20)`, scale 6 |
//! | Star field | 200 points at native distance `10000..29999` under 4 Y quarter turns, 16 x 16 window-pixel quads centered on each point | 800 eye-anchored points, centered 8 logical-pixel squares |
//! | Nebula 0 | Native `(3000, 0, 3000)`, 64 x 64 quad from its top-left corner, UV `(0, 16)` | Eye-anchored 32 logical-pixel square |
//! | Nebula 1 | Native `(-2000, 0, -2000)`, 127 x 127 quad from its top-left corner, UV `(0, 128)` | Eye-anchored 63.5 logical-pixel square |
//!
//! # Textures
//!
//! The quads sample `STA_NEB.TIM` (`battle/sta_neb.tex`, 4-bit, 128 x 256, 31
//! palette rows) with command `0x2e` (semitransparent, gray `0x80`) and page
//! `0x3b` (additive). The packet palette word selects VRAM row `word >> 6`.
//! The image's palettes start at row 481, so the star palettes `0x7848`,
//! `0x7888`, `0x78c8` select rows `481..483 - 481 = 0..2`, and the nebula
//! palettes `0x7f88` and `0x7fc8` select rows `510 - 481 = 29` and
//! `511 - 481 = 30`. Rows 3..28 are black, and a row origin of 480 would
//! address a 32nd row that the image does not have. Gray `0x80` is neutral
//! modulation, so the points draw the texels unchanged.
//!
//! # Screen sizes
//!
//! Packet coordinates are 640 x 480 window pixels, so `n` window pixels are
//! `n / 2` logical viewport pixels.

use super::camera;
use crate::native::world;
use crate::random::{rand15, rand_mod};

use lifestream_battle::authoring::asset::MeshBlend;
use lifestream_battle::authoring::rotation::euler_xyz;
use lifestream_battle::authoring::{
    asset::{EffectAsset, MeshSource, TextureSource},
    recipe::{
        EffectOperation, MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample,
        PointImage, PointParticle, PointRecipe, PointShape, PointTexture, SoundRecipe, SoundVoice,
        TextureAssetId,
    },
    BATTLE_SCALE,
};

use bevy::prelude::*;
use lifestream_types::SoundChannel;
use rand::rngs::SmallRng;
use std::sync::Arc;

const COSMOS_SOUND: u16 = 0x2e4;
const COSMOS_SECOND_SOUND: u16 = 0x1f7;
const COSMOS_THIRD_SOUND: u16 = 0x2a4;

/// Defines the main counter that starts the parts.
pub(super) const FIRST_COUNTER: u32 = 21;

/// Defines the draw count: main counters `21..=1378`.
const DRAWS: u16 = 1358;

/// Identifies the `COSMO_1.RSD` mesh by its descriptor index `0x2d`.
const COSMO: usize = 0x2d;

/// Defines the first texture identity; a palette row adds to it.
const TEXTURE_BASE: usize = 0x3b00;

/// Defines the texture path of the star and nebula atlas.
const ATLAS: &str = "ff7/data/battle/sta_neb.tex";

/// Defines the atlas size in texels.
const ATLAS_SIZE: Vec2 = Vec2::new(128.0, 256.0);

/// Defines the star count.
const STARS: usize = 200;

/// Defines the star cell size in texels and window pixels.
const STAR_CELL: f32 = 16.0;

/// Defines the star cell columns: selector values `random % 5`.
const STAR_COLUMNS: usize = 5;

/// Defines the star palette rows: selector values `random % 3`.
const STAR_ROWS: usize = 3;

/// Lists the nebula quads: native position, top UV row, extent in texels and window pixels, palette row.
const NEBULAE: [([i32; 3], f32, f32, usize); 2] = [
    ([3000, 0, 3000], 16.0, 64.0, 29),
    ([-2000, 0, -2000], 128.0, 127.0, 30),
];

/// Declares the cosmos mesh: descriptor flags `0x00b6` keep each loaded material's blend.
pub(super) const MESH: EffectAsset = EffectAsset::Mesh(MeshSource {
    scale: 1500.0,
    texture_directory: Some("ff7/data/battle/weapon/s_nova"),
    ..MeshSource::new(COSMO, "ff7/data/battle/cosmo_1.rsd", MeshBlend::Source)
});

/// Declares the atlas decoded with a palette row.
pub(super) const fn texture(row: usize) -> EffectAsset {
    EffectAsset::Texture(TextureSource {
        asset: TextureAssetId(TEXTURE_BASE + row),
        texture: ATLAS,
        palette: row,
    })
}

/// Returns the counter-21 sounds and parts.
///
/// The original draws random star positions and atlas selectors in this
/// order for each star: distance, X angle, Y angle, column, row.
pub(super) fn start(random: &mut SmallRng) -> Vec<EffectOperation> {
    let mut operations = vec![
        // Mode 0x20 plays on channel 1; the two channel requests follow it.
        EffectOperation::sound(SoundRecipe::center(COSMOS_SOUND)),
        EffectOperation::Sound {
            voice: SoundVoice::Channel(SoundChannel::Channel1),
            recipe: SoundRecipe::center(COSMOS_SECOND_SOUND),
        },
        EffectOperation::Sound {
            voice: SoundVoice::Channel(SoundChannel::Channel2),
            recipe: SoundRecipe::center(COSMOS_THIRD_SOUND),
        },
        cosmos(),
    ];
    let colors: Arc<[Vec3]> = Arc::from(vec![Vec3::ONE; usize::from(DRAWS)]);
    let mut cells = vec![Vec::new(); STAR_COLUMNS * STAR_ROWS];
    for _ in 0..STARS {
        let distance = rand_mod(random, 20000) + 10000;
        let x = rand15(random) & 0xfff;
        let y = rand15(random) & 0xfff;
        let column = rand15(random) as usize % STAR_COLUMNS;
        let row = rand15(random) as usize % STAR_ROWS;
        // Native Z converts to Bevy -Z at 0.01 units.
        let point =
            euler_xyz(IVec3::new(x, y, 0)) * Vec3::new(0.0, 0.0, -(distance as f32) * BATTLE_SCALE);
        for turn in 0..4 {
            let position = euler_xyz(IVec3::new(0, turn * 0x400, 0)) * point;
            if let Some(cell) = cells.get_mut(row * STAR_COLUMNS + column) {
                cell.push(PointParticle {
                    position,
                    velocity: Vec3::ZERO,
                    colors: colors.clone(),
                });
            }
        }
    }
    for (index, points) in cells.into_iter().enumerate() {
        if points.is_empty() {
            continue;
        }
        let (row, column) = (index / STAR_COLUMNS, index % STAR_COLUMNS);
        let min = Vec2::new(column as f32 * STAR_CELL, 0.0);
        operations.push(atlas_points(
            points,
            PointShape::Centered(STAR_CELL / 2.0),
            row,
            Rect::from_corners(min, min + Vec2::splat(STAR_CELL)),
        ));
    }
    for (native, top, extent, row) in NEBULAE {
        let position = world(IVec3::from_array(native));
        let min = Vec2::new(0.0, top);
        operations.push(atlas_points(
            vec![PointParticle {
                position,
                velocity: Vec3::ZERO,
                colors: colors.clone(),
            }],
            PointShape::Square(extent / 2.0),
            row,
            Rect::from_corners(min, min + Vec2::splat(extent)),
        ));
    }
    operations
}

/// Builds an eye-anchored additive point pool that draws an atlas region with a palette row.
///
/// `texels` is the region in atlas texels.
fn atlas_points(
    points: Vec<PointParticle>,
    shape: PointShape,
    row: usize,
    texels: Rect,
) -> EffectOperation {
    EffectOperation::Points(PointRecipe {
        shape,
        texture: Some(PointTexture {
            image: PointImage::Texture(TextureAssetId(TEXTURE_BASE + row)),
            uv: Rect::from_corners(texels.min / ATLAS_SIZE, texels.max / ATLAS_SIZE),
        }),
        eye: true,
        ..PointRecipe::new(camera::world(), Arc::from(points))
    })
}

/// Builds the cosmos mesh 20 units ahead of the camera in world axes.
fn cosmos() -> EffectOperation {
    let sample = MeshSample {
        transform: Transform {
            // Camera-space native Z 2000 converts to Bevy camera-local Z -20.
            translation: Vec3::new(0.0, 0.0, -2000.0 * BATTLE_SCALE),
            // Q12 scale 0x6000 is 6.
            scale: Vec3::splat(6.0),
            ..Transform::IDENTITY
        },
        ..MeshSample::IDENTITY
    };
    EffectOperation::Mesh(MeshRecipe {
        mesh: MeshAssetId(COSMO),
        anchor: camera::world(),
        motion: Some(MeshMotion::EyeFrame),
        animation: MeshAnimation::Tween {
            ticks: DRAWS,
            from: sample.clone(),
            to: sample,
            color_delay: 0,
        },
        ..MeshRecipe::DEFAULT
    })
}
