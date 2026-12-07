//! Builds Neo Bahamut's screen mask, opening sky rectangle and background strips.
//!
//! | Main ages | Element | Placement |
//! | --- | --- | --- |
//! | 70..=169 | `MASK` ring | Camera-local mesh at native view `(0, -370, 768)`. |
//! | 85..=169 | Sky rectangle, raw RGB `(0x00, 0x40, 0x80)` | 160 pixels wide and centered for 15 ticks, then the 320 by 240 screen; raw depth `0x3f7fff58`. |
//! | 170..=519 | Two Gouraud strips | Full viewport width; rows from three points projected at frame 0; raw depth `0x3f7ff972`. |
//!
//! # Mask
//!
//! The mask matrix maps native mesh-local `(x, y, z)` to native view
//! `(s * x, -h * z, s * y)`. For ticks 0..=9, `s = 0xf00` and `h = 2000` in Q12;
//! from tick 10, `p = (tick - 10) * 0x1000 / 90`, `s = 0xf00 + (p * 0x780 >> 12)`
//! and `h = 2000 + (p * 1000 >> 12)`. In Bevy camera axes this is a turn of
//! `90` degrees about X after the scale `(s, s, h)`: the flat ring faces the
//! camera, `s` wide and `h` high.
//!
//! # Strips
//!
//! The rows come from native points `(0, 1428, 9000)`, `(0, -72, 9000)` and
//! `(0, 2628, 9000)` at Q12 scale `0x3800`. The upper strip runs from black at
//! the second row to white at the first; the lower strip runs from white at the
//! first row to black at the third. Both draw additively over the background
//! rectangle. The white ends darken with the background rectangle's weights.

use super::FRAME;
use lifestream_battle::authoring::color;
use lifestream_fixed::Q12;

use lifestream_battle::authoring::{
    recipe::{
        MeshAnimation, MeshAssetId, MeshMotion, MeshRecipe, MeshSample, MeshSizing, PolygonBlend,
        ScreenCorner, ScreenLayerRecipe, ScreenPlacement, ScreenQuad, HISTORY_SIZE,
    },
    BATTLE_SCALE,
};

use bevy::prelude::*;
use std::{f32::consts::FRAC_PI_2, sync::Arc};

/// Identifies the mask mesh.
pub(super) const MASK: MeshAssetId = MeshAssetId(11);

/// Defines the mask lifetime in ticks.
const MASK_TICKS: i32 = 100;

/// Defines the sky rectangle lifetime in ticks.
const SKY_TICKS: usize = 85;

/// Defines the sky rectangle's tick that widens it to the full viewport.
const SKY_WIDEN: usize = 15;

/// Defines the strip lifetime in ticks.
const STRIP_TICKS: usize = 350;

/// Defines the sky rectangle color, raw packet bytes `(0x00, 0x40, 0x80)`.
const SKY: Vec3 = color::flat_rgb(IVec3::new(0x00, 0x40, 0x80));

/// Defines the raw screen depth of the rectangles, float bits `0x3f7fff58`.
const RECTANGLE_DEPTH: f32 = 0.999_99;

/// Defines the raw screen depth of the strips, float bits `0x3f7ff972`.
const STRIP_DEPTH: f32 = 0.9999;

/// Defines the screen width and height in logical pixels.
///
/// The original fills the 166-row battle viewport. The rectangles cover the
/// rows below it as well, because the battle scene draws down to the window
/// bottom.
const SCREEN: Vec2 = Vec2::new(HISTORY_SIZE.x as f32, HISTORY_SIZE.y as f32);

/// Lists the strip row points in native units after the Q12 scale `0x3800 = 3.5`.
static ROWS: [Vec3; 3] = [
    Vec3::new(0.0, 1428.0 * 3.5, 9000.0 * 3.5),
    Vec3::new(0.0, -72.0 * 3.5, 9000.0 * 3.5),
    Vec3::new(0.0, 2628.0 * 3.5, 9000.0 * 3.5),
];

/// Builds the camera-local mask over its 100 ticks.
pub(super) fn mask() -> MeshRecipe {
    let samples = (0..MASK_TICKS)
        .map(|tick| {
            let (s, h) = if tick < 10 {
                (0xf00, 2000)
            } else {
                let progress = Q12::ratio(tick - 10, 90).0;
                (
                    0xf00 + Q12(progress).mul(0x780),
                    2000 + Q12(progress).mul(1000),
                )
            };
            MeshSample {
                // Native view (0, -370, 768) converts to Bevy camera-local (0, 3.7, -7.68).
                transform: Transform {
                    translation: Vec3::new(0.0, 370.0, -768.0) * BATTLE_SCALE,
                    rotation: Quat::from_rotation_x(FRAC_PI_2),
                    scale: Vec3::new(s as f32, s as f32, h as f32) / 4096.0,
                },
                ..MeshSample::IDENTITY
            }
        })
        .collect::<Vec<_>>();
    MeshRecipe {
        mesh: MASK,
        motion: Some(MeshMotion::Eye),
        sizing: MeshSizing::Widen,
        animation: MeshAnimation::Samples(samples.into()),
        ..MeshRecipe::DEFAULT
    }
}

/// Returns a flat quad corner at a logical viewport position.
fn corner(position: Vec2, color: Vec3, row: Option<usize>) -> ScreenCorner {
    ScreenCorner {
        position,
        texel: Vec2::ZERO,
        color,
        row,
    }
}

/// Returns a flat rectangle quad between two logical viewport corners.
fn rectangle(min: Vec2, max: Vec2, color: Vec3) -> ScreenQuad {
    ScreenQuad {
        corners: [
            corner(min, color, None),
            corner(Vec2::new(max.x, min.y), color, None),
            corner(Vec2::new(min.x, max.y), color, None),
            corner(max, color, None),
        ],
        scroll: None,
    }
}

/// Builds the opening sky rectangle behind every model.
///
/// It is `160` pixels wide at X `(320 - 160) / 2 = 80` for 15 ticks, then
/// covers the screen.
pub(super) fn sky_rectangle() -> ScreenLayerRecipe {
    let frames = (0..SKY_TICKS)
        .map(|tick| {
            let quad = if tick < SKY_WIDEN {
                rectangle(Vec2::new(80.0, 0.0), Vec2::new(240.0, SCREEN.y), SKY)
            } else {
                rectangle(Vec2::ZERO, SCREEN, SKY)
            };
            vec![quad]
        })
        .collect::<Vec<_>>();
    ScreenLayerRecipe {
        texture: None,
        blend: PolygonBlend::Opaque,
        depth: RECTANGLE_DEPTH,
        frames: frames.into(),
        placement: ScreenPlacement::Fixed,
    }
}

/// Builds the two background strips over their 350 ticks.
///
/// `weights` are the background rectangle weights from main age 170; the
/// white strip ends show `weight` gray.
pub(super) fn strips(weights: &[f32]) -> ScreenLayerRecipe {
    let frames = (0..STRIP_TICKS)
        .map(|tick| {
            let white = Vec3::splat(weights.get(tick).cloned().unwrap_or(1.0));
            let black = Vec3::ZERO;
            let edge = |row: usize, color: Vec3| {
                [
                    corner(Vec2::ZERO, color, Some(row)),
                    corner(Vec2::new(SCREEN.x, 0.0), color, Some(row)),
                ]
            };
            let [top_left, top_right] = edge(1, black);
            let [middle_left, middle_right] = edge(0, white);
            let [bottom_left, bottom_right] = edge(2, black);
            vec![
                ScreenQuad {
                    corners: [
                        top_left,
                        top_right,
                        middle_left.clone(),
                        middle_right.clone(),
                    ],
                    scroll: None,
                },
                ScreenQuad {
                    corners: [middle_left, middle_right, bottom_left, bottom_right],
                    scroll: None,
                },
            ]
        })
        .collect::<Vec<_>>();
    ScreenLayerRecipe {
        texture: None,
        blend: PolygonBlend::Additive,
        depth: STRIP_DEPTH,
        frames: frames.into(),
        placement: ScreenPlacement::UprightRows {
            anchor: FRAME,
            points: Arc::new(ROWS),
        },
    }
}
