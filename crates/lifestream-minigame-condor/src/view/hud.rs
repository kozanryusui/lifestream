//! Builds the screen quads of the map backdrop and the HUD overlay.
//!
//! The backdrop shows the eight map tiles at the scroll position with the
//! brightness of the fade, or the help image. The overlay draws the HUD
//! sprites, the explosions and the rectangles in two passes like the
//! module: opaque sheets first, blended sheets after them. Within a pass,
//! larger depths draw first.
//!
//! Sheets with double-resolution quarters draw from them, as the original's
//! 640 by 480 renderer does. A sprite that crosses the 128-texel edge of a
//! quarter splits into a quad per quarter.
//!
//! # Coordinate space
//!
//! Quads use view pixels: map pixels minus the left edge of the
//! [`ViewFrame`] and the scroll Y. Sprite positions, which the module gives
//! relative to the scroll, shift by the game view offset or stay with the
//! view edge or center of their [`ScreenAnchor`]; frame rows of the
//! rectangles lose the 10 rows of the frame border.

use super::{
    screen::{Blend, Quad},
    ViewFrame,
};
use crate::{
    assets::{CondorAssets, Sheet},
    sim::{
        hud::{ExplosionSheet, RectDraw, ScreenAnchor},
        CondorSim, MapFade, Setup, UiMode,
    },
    tables::SpriteSheet,
};

use bevy::prelude::*;
use std::cmp::Ordering;

/// Frame row of the view top.
const VIEW_TOP: f32 = 10.0;
/// Width of the game view in pixels.
const GAME_WIDTH: f32 = 320.0;
/// Size of the help image in pixels.
const HELP_SIZE: [f32; 2] = [320.0, 220.0];
/// Map tile size in pixels.
const TILE: f32 = 256.0;
/// Size of a texture sheet in texels.
const SHEET: f32 = 256.0;
/// Sheet texels that a double-resolution quarter covers on each axis.
const QUARTER: f32 = 128.0;
/// White vertex color.
const WHITE: [u8; 4] = [0xff, 0xff, 0xff, 0xff];
/// Depth of explosions and the deploy line.
const EFFECT_DEPTH: f32 = 0.2;
/// Depth of the group frame.
const GROUP_FRAME_DEPTH: f32 = 0.95;

/// Returns the backdrop quads: the help image in [`UiMode::Help`], else the map
/// tiles.
///
/// The help image stays centered in the view.
pub(crate) fn backdrop(sim: &CondorSim, assets: &CondorAssets, frame: &ViewFrame) -> Vec<Quad> {
    if sim.mode == UiMode::Help {
        let left = (frame.width - HELP_SIZE[0]) / 2.0;
        return vec![Quad {
            texture: Some(assets.help.clone()),
            rect: [left, 0.0, left + HELP_SIZE[0], HELP_SIZE[1]],
            uv: [0.0, 0.0, 1.0, 1.0],
            color: WHITE,
            blend: Blend::Cutout,
        }];
    }
    let brightness = if sim.event_timer == 0 && sim.setup == Setup::Preparation {
        sim.fade.brightness
    } else {
        match sim.fade.mode {
            MapFade::Unset | MapFade::Normal => 0x80,
            MapFade::Dim => 0x50,
            MapFade::Dark => 0x30,
        }
    };
    let gray = (brightness * 2).clamp(0, 0xff) as u8;
    let [view_left, view_top] = [frame.left, f32::from(sim.scroll[1])];
    // Tiles clip to the map rectangle of the view.
    let view = [
        view_left,
        view_top,
        view_left + frame.width,
        view_top + ViewFrame::HEIGHT,
    ];
    assets
        .map
        .iter()
        .enumerate()
        .filter_map(|(index, texture)| {
            let left = (index & 1) as f32 * TILE;
            let top = (index >> 1) as f32 * TILE;
            let clip = [
                left.max(view[0]),
                top.max(view[1]),
                (left + TILE).min(view[2]),
                (top + TILE).min(view[3]),
            ];
            if clip[0] >= clip[2] || clip[1] >= clip[3] {
                return None;
            }
            Some(Quad {
                texture: Some(texture.clone()),
                rect: [
                    clip[0] - view_left,
                    clip[1] - view_top,
                    clip[2] - view_left,
                    clip[3] - view_top,
                ],
                uv: [
                    (clip[0] - left) / TILE,
                    (clip[1] - top) / TILE,
                    (clip[2] - left) / TILE,
                    (clip[3] - top) / TILE,
                ],
                color: [gray, gray, gray, 0xff],
                blend: Blend::Cutout,
            })
        })
        .collect()
}

/// Returns the sheet of a sprite.
fn sheet(assets: &CondorAssets, sheet: &SpriteSheet) -> Sheet {
    match sheet {
        SpriteSheet::Panels => assets.panels.clone(),
        SpriteSheet::Icons => assets.icons.clone(),
        SpriteSheet::Messages => assets.messages.clone(),
        SpriteSheet::Names => assets.names.clone(),
        SpriteSheet::MessagesJapanese => assets.messages_japanese.clone(),
        SpriteSheet::Descriptions => assets.descriptions.clone(),
    }
}

/// A part of a sprite drawn from a single texture.
struct Piece {
    /// Sheet rectangle in texels: left, top, right and bottom.
    rect: [f32; 4],
    /// Texture of the sheet or quarter in the sprite's palette row.
    texture: Option<Handle<Image>>,
    /// Normalized UV rectangle in the texture.
    uv: [f32; 4],
}

/// Returns the pieces of a sprite with sheet rectangle `rect` in texels.
///
/// A sprite on a sheet with quarters splits at the 128-texel quarter edges.
/// A quarter that the archive lacks takes its piece from the 256 by 256 sheet.
/// The UV rectangle moves in by half a texture texel on the sprite's outer
/// edges, so linear filtering does not blend in the neighboring sprite; split
/// edges keep their position, so the pieces meet without a gap.
fn pieces(sheet: &Sheet, palette: u8, rect: [f32; 4]) -> Vec<Piece> {
    let mut pieces = split(sheet, palette, rect);
    for piece in &mut pieces {
        // Both texture kinds are 256 texels wide.
        let half = 0.5 / SHEET;
        let [left, top, right, bottom] = piece.rect;
        let [u0, v0, u1, v1] = &mut piece.uv;
        if left == rect[0] {
            *u0 += half;
        }
        if top == rect[1] {
            *v0 += half;
        }
        if right == rect[2] {
            *u1 -= half;
        }
        if bottom == rect[3] {
            *v1 -= half;
        }
    }
    pieces
}

/// Splits a sprite with sheet rectangle `rect` in texels into its pieces.
fn split(sheet: &Sheet, palette: u8, rect: [f32; 4]) -> Vec<Piece> {
    let row = |palettes: &[Handle<Image>]| {
        palettes
            .get(usize::from(palette))
            .or_else(|| palettes.first())
            .cloned()
    };
    let whole = |rect: [f32; 4]| Piece {
        rect,
        texture: row(&sheet.palettes),
        uv: rect.map(|texel| texel / SHEET),
    };
    if sheet.quarters.is_empty() {
        return vec![whole(rect)];
    }
    let [left, top, right, bottom] = rect;
    let split = |start: f32, end: f32| {
        if start < QUARTER && end > QUARTER {
            vec![(start, QUARTER), (QUARTER, end)]
        } else {
            vec![(start, end)]
        }
    };
    let mut pieces = Vec::new();
    for (top, bottom) in split(top, bottom) {
        for (left, right) in split(left, right) {
            let rect = [left, top, right, bottom];
            let column = usize::from(left >= QUARTER);
            let line = usize::from(top >= QUARTER);
            let quarter = sheet
                .quarters
                .get(line * 2 + column)
                .filter(|quarter| !quarter.is_empty());
            let Some(quarter) = quarter else {
                pieces.push(whole(rect));
                continue;
            };
            // A quarter holds 128 sheet texels at twice the resolution, so a
            // texel maps to `(texel - quarter origin) / 128` in its texture.
            let origin = [column as f32 * QUARTER, line as f32 * QUARTER];
            pieces.push(Piece {
                rect,
                texture: row(quarter),
                uv: [
                    (left - origin[0]) / QUARTER,
                    (top - origin[1]) / QUARTER,
                    (right - origin[0]) / QUARTER,
                    (bottom - origin[1]) / QUARTER,
                ],
            });
        }
    }
    pieces
}

/// Returns the overlay quads in draw order.
pub(crate) fn overlay(sim: &CondorSim, assets: &CondorAssets, frame: &ViewFrame) -> Vec<Quad> {
    let offset = frame.game_offset(sim.scroll[0]);
    // Quads with their pass and depth, in submission order.
    let mut layered: Vec<(bool, f32, Quad)> = Vec::new();
    for draw in &sim.hud.draws {
        let Some(record) = sim
            .hud
            .sprites
            .get(draw.id)
            .and_then(|sprite| sprite.record.as_ref())
        else {
            continue;
        };
        let [width, height] = draw.size.map(f32::from);
        if width <= 0.0 || height <= 0.0 {
            continue;
        }
        let sheet = sheet(assets, &record.sheet);
        let [x, y] = draw.screen.map(f32::from);
        let x = x + match draw.anchor {
            ScreenAnchor::Game => offset,
            ScreenAnchor::Left => 0.0,
            ScreenAnchor::Right => frame.width - GAME_WIDTH,
            ScreenAnchor::Center => (frame.width - GAME_WIDTH) / 2.0,
        };
        let [u, v] = draw.uv.map(f32::from);
        let mut color = if draw.green {
            [0, 0xff, 0, 0xff]
        } else {
            WHITE
        };
        let blend = if record.blended {
            // Blended sheets average the source with the destination.
            color[3] = 0x80;
            Blend::Alpha
        } else {
            Blend::Cutout
        };
        for piece in pieces(&sheet, draw.palette, [u, v, u + width, v + height]) {
            let [left, top, right, bottom] = piece.rect;
            layered.push((
                record.blended,
                record.depth,
                Quad {
                    texture: piece.texture,
                    rect: [x + left - u, y + top - v, x + right - u, y + bottom - v],
                    uv: piece.uv,
                    color,
                    blend,
                },
            ));
        }
    }
    for explosion in &sim.explosions {
        let Some(draw) = &explosion.draw else {
            continue;
        };
        let x = f32::from(explosion.position[0]) - f32::from(sim.scroll[0]) + 0xe0 as f32 + offset;
        let y =
            f32::from(explosion.position[1]) - f32::from(sim.scroll[1]) + f32::from(draw.offset);
        let shade = if draw.grey { 0x20 } else { 0xff };
        let (second, color, blend) = match draw.sheet {
            ExplosionSheet::Opaque => (false, [shade, shade, shade, 0xff], Blend::Cutout),
            ExplosionSheet::Average => (true, [shade, shade, shade, 0x80], Blend::Alpha),
            ExplosionSheet::Quarter => {
                let quarter = shade / 4;
                (true, [quarter, quarter, quarter, 0xff], Blend::Add)
            }
        };
        let [u, v] = draw.uv.map(f32::from);
        layered.push((
            second,
            EFFECT_DEPTH,
            Quad {
                texture: assets.effects.palettes.first().cloned(),
                rect: [x, y, x + 64.0, y + 32.0],
                uv: [u / SHEET, v / SHEET, (u + 64.0) / SHEET, (v + 32.0) / SHEET],
                color,
                blend,
            },
        ));
    }
    for rect in &sim.hud.rects {
        let (depth, quad) = match rect {
            RectDraw::DeployLine { y, red } => (
                EFFECT_DEPTH,
                Quad {
                    texture: None,
                    rect: [
                        0.0,
                        f32::from(*y) - VIEW_TOP,
                        frame.width,
                        f32::from(*y) - VIEW_TOP + 1.0,
                    ],
                    uv: [0.0; 4],
                    color: [*red, 0, 0, 0xff],
                    blend: Blend::Add,
                },
            ),
            RectDraw::GroupFrame { position, size } => {
                let [x, y] = position.map(f32::from);
                let [x, y] = [x + offset, y - VIEW_TOP];
                let [width, height] = size.map(f32::from);
                (
                    GROUP_FRAME_DEPTH,
                    Quad {
                        texture: None,
                        rect: [x, y, x + width, y + height],
                        uv: [0.0; 4],
                        color: [0, 0, 0, 0x80],
                        blend: Blend::Alpha,
                    },
                )
            }
        };
        layered.push((true, depth, quad));
    }
    // A stable sort keeps the submission order among equal depths.
    layered.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then(b.1.partial_cmp(&a.1).unwrap_or(Ordering::Equal))
    });
    layered.into_iter().map(|(_, _, quad)| quad).collect()
}
