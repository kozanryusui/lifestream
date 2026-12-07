//! Builds Bahamut ZERO's tiled cosmos, nebulae, star dome, suns and lens flares.
//!
//! | Main ages | Element | Placement |
//! | --- | --- | --- |
//! | 35..=584 | `COSMO_2` tiles | Six 256-pixel screen tiles at raw depth `0x3f7ff972`, scrolled by the view angles. |
//! | 35..=584 | Three `NEBULA` images | Screen rectangles at raw depth `0x3f7fbe77`, placed by the wrapped view angles. |
//! | 35..=584 | `STER` dome | Native view `(0, 0, 15000)` in frame 0's axes at Q12 scale `0x800 * 0xe00 >> 12`. |
//! | 235..=344 | `SUN_1` | Camera-facing at frame 0 plus a native view offset, Q12 scale `0x2800`. |
//! | 241..=344 | `SUN_2` | Camera-facing at frame 0 plus a native view offset, Q12 scale `0x3000`. |
//! | 258..=282 | Five lens flares | `LENS` sprites at frame 0 plus native view offsets, Q12 scale `0x2000`. |
//!
//! The render yaw pans the view over ages 55..=234; the cosmos and the
//! nebulae scroll with the view angles and the star dome keeps frame 0's axes.
//!
//! # View angles
//!
//! The screen layer measures the camera's yaw and pitch in frame 0's turned
//! axes in half Q12 turns, `0x800` per turn. The cosmos tiles sit at
//! `x = -(yaw & 0xff) + 256 * i` and `y = -(pitch & 0xff) + 256 * j` for
//! `i` in 0..3 and `j` in 0..2. Nebula `k` sits at
//! `2 * (((a_k - yaw) mod 0x300) - 0x80)` and
//! `2 * (((b_k - pitch) mod 0x300) - 0x80)` with the angle origins
//! `(a, b) = (200, 900), (800, 500), (500, 100)`.
//!
//! # Suns and lens flares
//!
//! `SUN_1` moves from native view offset `(-400, -500)` by
//! `ease(t / 30, 0x180) * (-500, -700)` over 30 ticks and holds `(-900, -1200)`
//! for 80. `SUN_2` moves from `(-1200, -3000)` by `ease(t / 60, 0x180) * (-1250, -1500)`
//! and holds `(-2450, -4500)` for 44. Each lens flare sits at
//! `(-1700, -4500) + (d * sin(0x280), d * cos(0x280)) * e` native view units,
//! where `e` grows to one over three ticks, and moves toward the camera by
//! `5000` native units times the forward share of its view ray. The flares then
//! darken by `(t - 3) / 22` toward black.

use super::{ease_q12, FRAME};
use lifestream_battle::authoring::color;
use lifestream_fixed::{Angle, Q12};

use lifestream_battle::authoring::{
    recipe::{
        MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample, PolygonBlend, RadialSample,
        ScreenCorner, ScreenLayerRecipe, ScreenPlacement, ScreenQuad, ScreenScroll, SpriteAngle,
        SpriteAssetId, SpriteChoice, SpriteColor, SpritePlayback, SpriteRecipe, SpriteSample,
        SpriteScale, SpriteTrack, TextureAssetId, TrackPlane,
    },
    BATTLE_SCALE,
};

use bevy::prelude::*;
use std::sync::Arc;

/// Identifies the `COSMO_2` image.
pub(super) const COSMOS: TextureAssetId = TextureAssetId(0);

/// Identifies the `NEBULA_1` image.
pub(super) const NEBULA_1: TextureAssetId = TextureAssetId(1);

/// Identifies the `NEBULA_2` image.
pub(super) const NEBULA_2: TextureAssetId = TextureAssetId(2);

/// Identifies the `NEBULA_3` image.
pub(super) const NEBULA_3: TextureAssetId = TextureAssetId(3);

/// Identifies the star dome mesh.
pub(super) const STAR: MeshAssetId = MeshAssetId(12);

/// Identifies the first sun mesh.
pub(super) const SUN_1: MeshAssetId = MeshAssetId(13);

/// Identifies the second sun mesh.
pub(super) const SUN_2: MeshAssetId = MeshAssetId(14);

/// Identifies the `LENS_1` flare bank.
pub(super) const LENS_1: SpriteAssetId = SpriteAssetId(0);

/// Identifies the `LENS_2` flare bank.
pub(super) const LENS_2: SpriteAssetId = SpriteAssetId(1);

/// Identifies the `LENS_3` flare bank.
pub(super) const LENS_3: SpriteAssetId = SpriteAssetId(2);

/// Identifies the `LENS_4` flare bank.
pub(super) const LENS_4: SpriteAssetId = SpriteAssetId(3);

/// Lists the palette rows of the lens flare banks: packed rows 483..486 minus the page origin 482.
pub(super) const LENS_PALETTES: [u8; 4] = [1, 2, 3, 4];

/// Defines the main age that starts the cosmos and the star dome.
pub(super) const SPACE_AGE: u32 = 35;

/// Defines the lifetime of the cosmos, the nebulae and the star dome in ticks.
const SPACE_TICKS: u32 = 550;

/// Defines the main age that starts `SUN_1`.
pub(super) const SUN_1_AGE: u32 = 235;

/// Defines the main age that starts `SUN_2`.
pub(super) const SUN_2_AGE: u32 = 241;

/// Defines the main age that starts the lens flares.
pub(super) const LENS_AGE: u32 = 258;

/// Defines the lens flare lifetime in ticks.
const LENS_TICKS: u16 = 25;

/// Defines the cosmos raw screen depth, float bits `0x3f7ff972`.
const COSMOS_DEPTH: f32 = 0.9999;

/// Defines the nebula raw screen depth, float bits `0x3f7fbe77`.
///
/// The nebulae draw in list order at this depth; later ones sit `1e-6` nearer
/// so each covers the previous one.
const NEBULA_DEPTH: f32 = 0.999;

/// Lists each nebula's angle origins in half Q12 turns and its size in pixels and texels.
const NEBULA_RECORDS: [(IVec2, f32); 3] = [
    (IVec2::new(200, 900), 96.0),
    (IVec2::new(800, 500), 128.0),
    (IVec2::new(500, 100), 64.0),
];

/// Returns a textured screen quad over the rectangle `min..max` with texels `0..size`.
fn tile(min: Vec2, max: Vec2, size: Vec2, scroll: ScreenScroll) -> ScreenQuad {
    let corner = |position: Vec2, texel: Vec2| ScreenCorner {
        position,
        texel,
        // Raw packet gray 0x80 shows the texture unmodulated.
        color: Vec3::ONE,
        row: None,
    };
    ScreenQuad {
        corners: [
            corner(min, Vec2::ZERO),
            corner(Vec2::new(max.x, min.y), Vec2::new(size.x, 0.0)),
            corner(Vec2::new(min.x, max.y), Vec2::new(0.0, size.y)),
            corner(max, size),
        ],
        scroll: Some(scroll),
    }
}

/// Builds a view-angle screen layer that repeats `quads` over the cosmos lifetime.
fn layer(texture: TextureAssetId, depth: f32, quads: Vec<ScreenQuad>) -> ScreenLayerRecipe {
    ScreenLayerRecipe {
        texture: Some(texture),
        blend: PolygonBlend::Additive,
        depth,
        frames: vec![quads; SPACE_TICKS as usize].into(),
        placement: ScreenPlacement::ViewAngles { anchor: FRAME },
    }
}

/// Builds the six cosmos tiles; they scroll by `-(angle & 0xff)` pixels.
pub(super) fn cosmos() -> ScreenLayerRecipe {
    let scroll = ScreenScroll {
        origin: IVec2::ZERO,
        rate: IVec2::ONE,
        period: IVec2::splat(0x100),
        bias: IVec2::ZERO,
        scale: IVec2::NEG_ONE,
    };
    let size = Vec2::splat(256.0);
    let quads = [(0, 0), (1, 0), (2, 0), (2, 1), (1, 1), (0, 1)]
        .into_iter()
        .map(|(column, row)| {
            let min = Vec2::new(column as f32, row as f32) * 256.0;
            tile(min, min + size, size, scroll.clone())
        })
        .collect();
    layer(COSMOS, COSMOS_DEPTH, quads)
}

/// Builds the three nebula layers in draw order.
pub(super) fn nebulae() -> Vec<ScreenLayerRecipe> {
    NEBULA_RECORDS
        .iter()
        .zip([NEBULA_1, NEBULA_2, NEBULA_3])
        .enumerate()
        .map(|(index, ((origin, size), texture))| {
            let scroll = ScreenScroll {
                origin: *origin,
                rate: IVec2::NEG_ONE,
                period: IVec2::splat(0x300),
                bias: IVec2::splat(-0x80),
                scale: IVec2::splat(2),
            };
            let size = Vec2::splat(*size);
            layer(
                texture,
                NEBULA_DEPTH - index as f32 * 1e-6,
                vec![tile(Vec2::ZERO, size, size, scroll)],
            )
        })
        .collect()
}

/// Builds the star dome at native view `(0, 0, 15000)` in frame 0's turned axes.
///
/// The Q12 scales `0x800` and `0xe00` combine to `0.5 * 0.875 = 0.4375`.
pub(super) fn star() -> MeshRecipe {
    let samples = (0..SPACE_TICKS)
        .map(|_| MeshSample {
            transform: Transform {
                // Native view Z 15000 converts to Bevy camera-local Z -150.
                translation: Vec3::new(0.0, 0.0, -15000.0 * BATTLE_SCALE),
                scale: Vec3::splat(0.4375),
                ..Transform::IDENTITY
            },
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: STAR,
        anchor: FRAME,
        motion: Some(MeshMotion::EyeFrame),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Converts a native view offset `(x, y)` to a Bevy camera-axes offset: `(x, -y) * 0.01`.
fn view_offset(x: i32, y: i32) -> Vec2 {
    Vec2::new(x as f32, -y as f32) * BATTLE_SCALE
}

/// Builds a camera-facing sun mesh at frame 0 with native view offsets per tick.
fn sun(mesh: MeshAssetId, scale: i32, offsets: impl Iterator<Item = (i32, i32)>) -> MeshRecipe {
    let samples = offsets
        .map(|(x, y)| MeshSample {
            transform: Transform {
                translation: view_offset(x, y).extend(0.0),
                scale: Vec3::splat(Q12(scale).to_f32()),
                ..Transform::IDENTITY
            },
            ..MeshSample::IDENTITY
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh,
        anchor: FRAME,
        motion: Some(MeshMotion::Camera),
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Builds `SUN_1` over its 110 ticks.
pub(super) fn sun_1() -> MeshRecipe {
    sun(
        SUN_1,
        0x2800,
        (0..110).map(|tick| {
            if tick < 30 {
                let e = ease_q12(Q12::ratio(tick, 30).0, 0x180);
                (-400 + Q12(e).mul(-500), -500 + Q12(e).mul(-700))
            } else {
                (-900, -1200)
            }
        }),
    )
}

/// Builds `SUN_2` over its 104 ticks.
pub(super) fn sun_2() -> MeshRecipe {
    sun(
        SUN_2,
        0x3000,
        (0..104).map(|tick| {
            if tick < 60 {
                let e = ease_q12(Q12::ratio(tick, 60).0, 0x180);
                (-1200 + Q12(e).mul(-1250), -3000 + Q12(e).mul(-1500))
            } else {
                (-2450, -4500)
            }
        }),
    )
}

/// Lists each lens flare's bank, from [`LENS_1`] through [`LENS_4`], and its distance along the flare line in native units.
const LENS_RECORDS: [(usize, i32); 5] = [(0, 2000), (1, 1500), (3, 1000), (2, 500), (3, 200)];

/// Lists the lens flare colors per tick: gray `0x80 - (0x80 * w >> 12)` with
/// `w = (t - 3) * 0x1000 / 22` from tick 3, converted by [`color::modulation`].
static LENS_COLORS: [Vec4; LENS_TICKS as usize] = {
    let mut colors = [Vec4::ONE; LENS_TICKS as usize];
    let mut tick = 3;
    while tick < LENS_TICKS as usize {
        let weight = Q12::ratio(tick as i32 - 3, 22).0;
        let gray = 0x80 - Q12(0x80).mul(weight);
        let value = color::modulation(gray);
        colors[tick] = Vec4::new(value, value, value, 1.0);
        tick += 1;
    }
    colors
};

/// Builds the five lens flares.
pub(super) fn lenses() -> Vec<SpriteRecipe> {
    // Q12 sine and cosine of the flare line angle 0x280.
    let angle = 0x280 as f32 * Angle::RADIANS_PER_UNIT;
    let (sin, cos) = (
        Q12::from_f32_round(angle.sin()).0,
        Q12::from_f32_round(angle.cos()).0,
    );
    LENS_RECORDS
        .iter()
        .map(|(bank, distance)| {
            let samples = (0..i32::from(LENS_TICKS))
                .map(|tick| {
                    let growth = if tick < 3 {
                        Q12::ratio(tick, 3).0
                    } else {
                        0x1000
                    };
                    let x = -1700 + Q12(Q12(sin).mul(*distance)).mul(growth);
                    let y = -4500 + Q12(Q12(cos).mul(*distance)).mul(growth);
                    SpriteSample {
                        offset: view_offset(x, y),
                        scale: Vec2::ONE,
                        roll: 0.0,
                        // Native view Z -5000 times the ray's forward share converts to -50 Bevy units.
                        radial: RadialSample::Forward {
                            distance: -5000.0 * BATTLE_SCALE,
                        },
                    }
                })
                .collect::<Vec<_>>();
            SpriteRecipe {
                assets: SpriteChoice::Fixed(SpriteAssetId(*bank)),
                palettes: SpriteChoice::Fixed(LENS_PALETTES[*bank]),
                playback: SpritePlayback::Hold {
                    frame: SpriteChoice::Fixed(0),
                    ticks: LENS_TICKS,
                },
                color: SpriteColor::Steps(&LENS_COLORS),
                anchor: FRAME,
                // Native Q12 scale 0x2000 is 2.
                scale: SpriteScale::uniform(2.0),
                track: Some(Arc::new(SpriteTrack {
                    samples: samples.into(),
                    orientation: SpriteAngle::Fixed { angle: 0.0 },
                    plane: TrackPlane::Camera,
                })),
                ..SpriteRecipe::DEFAULT
            }
        })
        .collect()
}
