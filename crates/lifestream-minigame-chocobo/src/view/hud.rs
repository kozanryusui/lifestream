//! Builds the quads of the race HUD, the light overlay and the fade.
//!
//! | Element | Shown | Content |
//! | --- | --- | --- |
//! | Portraits | From the start signal | Six slots sorted by position every 16 frames: runner number bubble and face portrait |
//! | Crowns | After the second runner finished | Crowns of the first two places; the palette blinks every 8 frames |
//! | Control indicator | Player rides | Automatic or manual control |
//! | Minimap | Always | Course map and a dot per running runner |
//! | Stamina gauge | Player rides | Frame and red fill of the player stamina; the frame lights while dashing |
//! | Light | Waypoints with a light color | 50% blend of the light color over the race frame |
//!
//! A slot keeps the runner number and the face that the last sort chose.
//! Positions are HUD pixels; see [`super::screen`].
//!
//! # Wide windows
//!
//! Windows wider than 4:3 show `margin` extra HUD pixels at each side of the
//! 320-pixel frame. The stamina gauge moves left by the margin and keeps its
//! distance to the left window edge. The minimap and the control indicator
//! move right by the margin. The portraits and crowns stay centered. The light
//! and the fade cover the margins.

use super::screen::{stream, ScreenDraws, ScreenQuad};
use crate::{
    data::{
        BUBBLE_U, BUBBLE_UV_SIZE, CONTROL_MODES, DOT_COLORS, FACES, GAUGE_POSITION,
        MINIMAP_POSITION, PHOTO_FINISH, PLAYER_DOT_COLORS, PORTRAIT_ROWS, PORTRAIT_U,
        PORTRAIT_UV_SIZE,
    },
    sim::{runner::RUNNER_COUNT, ChocoboSim, FADE_BLACK},
};

use bevy::prelude::*;

/// Frames between portrait sorts.
const SORT_PERIOD: i32 = 16;
/// Watched races move the portrait rows down by `0x8c` pixels.
const WATCH_ROW_OFFSET: f32 = 140.0;
/// Bubble size in HUD pixels.
const BUBBLE_SIZE: Vec2 = Vec2::new(24.0, 24.0);
/// Portrait size in HUD pixels.
const PORTRAIT_SIZE: Vec2 = Vec2::new(31.0, 32.0);
/// Portrait offset below its bubble in HUD pixels.
const PORTRAIT_OFFSET: f32 = 22.0;
/// Portrait palette per runner number: the chocobo color of each runner.
const PORTRAIT_PALETTES: [usize; RUNNER_COUNT] = [0, 3, 8, 5, 6, 7];
/// Half a texel of the 256 by 128 bubble and portrait textures, as fractions of the texture size.
///
/// The cells of these textures touch. Sampling stays this far inside a cell, so
/// linear filtering does not mix a neighbouring cell into the quad edges.
const HALF_TEXEL: Vec2 = Vec2::new(0.5 / 256.0, 0.5 / 128.0);
/// Portrait palette of the ridden chocobo per chocobo color.
const PLAYER_PORTRAIT_PALETTES: [usize; 5] = [1, 2, 3, 4, 1];
/// Portrait palette of the rival chocobo.
const RIVAL_PORTRAIT_PALETTE: usize = 4;
/// Crown positions of watched races.
const WATCH_CROWNS: [Vec2; 2] = [Vec2::new(23.0, 166.0), Vec2::new(71.0, 174.0)];
/// Minimap size in HUD pixels.
const MINIMAP_SIZE: Vec2 = Vec2::new(64.0, 32.0);
/// Minimap texture extent: `0x3f7ae148` and `0x3f7851ec`.
const MINIMAP_UV_SIZE: Vec2 = Vec2::new(0.98, 0.97);
/// Minimap depth: `0x3ee353f8`.
const MINIMAP_DEPTH: f32 = 0.444;
/// Minimap dot origin: the course origin maps to the minimap center.
const DOT_ORIGIN: Vec2 = Vec2::new(282.0, 40.0);
/// Course units per minimap pixel along X (`0x28a`) and Z (`0x262`).
const DOT_SCALE: [i32; 2] = [650, 610];
/// Minimap dot size in HUD pixels.
const DOT_SIZE: Vec2 = Vec2::new(3.0, 3.0);
/// Dot depth of the followed runner: `0x3e6147ae`.
const FOLLOWED_DOT_DEPTH: f32 = 0.22;
/// Dot depth of the other runners: `0x3e6b851f`.
const DOT_DEPTH: f32 = 0.23;
/// Dot color of the rival chocobo.
const RIVAL_DOT_COLOR: [u8; 3] = [0x80, 0x80, 0x80];
/// Stamina gauge frame size in HUD pixels.
const GAUGE_SIZE: Vec2 = Vec2::new(16.0, 96.0);
/// Stamina gauge texture extent: `0x3f70a3d7` and `0x3f400000`.
const GAUGE_UV_SIZE: Vec2 = Vec2::new(0.94, 0.75);
/// Stamina fill column in HUD pixels.
const FILL_X: f32 = 25.0;
/// Stamina fill width in HUD pixels.
const FILL_WIDTH: f32 = 5.0;
/// Bottom row of the stamina fill.
const FILL_BOTTOM: i32 = 0xd1;
/// Top row of an empty stamina fill.
const FILL_EMPTY_TOP: i32 = 0xd0;
/// Height of a full stamina fill in HUD pixels.
const FILL_HEIGHT: i32 = 0x44;
/// Stamina fill color.
const FILL_COLOR: [u8; 3] = [0xff, 0x14, 0x14];
/// Race frame size in HUD pixels.
const FRAME_SIZE: Vec2 = Vec2::new(320.0, 232.0);
/// Fade quad size: it also covers the rows below the race frame.
const FADE_SIZE: Vec2 = Vec2::new(320.0, 240.0);
/// Light overlay depth: `0x3a83126f`.
const LIGHT_DEPTH: f32 = 0.001;
const FADE_DEPTH: f32 = 0.011;

/// Holds the portrait slots chosen by the last sort.
#[derive(Resource, Default)]
pub(crate) struct HudState {
    /// Runner number and face per slot; `None` before the first sort.
    slots: [Option<(usize, u8)>; RUNNER_COUNT],
}

/// Adds the race HUD quads of the frame.
///
/// `margin` is the number of HUD pixels that the window shows at each side
/// of the frame; zero or positive.
pub(crate) fn race(draws: &mut ScreenDraws, state: &mut HudState, sim: &ChocoboSim, margin: f32) {
    let rides = sim.setup.player_rides;
    let frame = sim.frame;
    let left = Vec2::new(-margin, 0.0);
    let right = Vec2::new(margin, 0.0);
    if let Some(light) = sim.light {
        draws.rectangle(
            stream::TRANSLUCENT,
            left,
            FRAME_SIZE + Vec2::new(2.0 * margin, 0.0),
            light,
            LIGHT_DEPTH,
        );
    }
    if frame % SORT_PERIOD == 0 {
        sort(state, sim);
    }
    if rides {
        let mode = if sim.runners[0].automatic { 0 } else { 1 };
        let sprite = &CONTROL_MODES[mode];
        let position = Vec2::new(f32::from(sprite.position[0]), f32::from(sprite.position[1]));
        draws.sprite_at(sprite, position + right, 0);
    }
    if sim.second_finished {
        // The crown palette swaps every 8 frames.
        let palette = if frame & 8 == 0 { 1 } else { 0 };
        for (index, crown) in PHOTO_FINISH.iter().enumerate() {
            let position = if rides {
                Vec2::new(f32::from(crown.position[0]), f32::from(crown.position[1]))
            } else {
                WATCH_CROWNS[index]
            };
            draws.sprite_at(crown, position, palette);
        }
    }
    if sim.started {
        for (slot, entry) in state.slots.iter().enumerate() {
            if let Some((number, face)) = entry {
                portrait(draws, sim, slot, *number, *face);
            }
        }
    }
    let followed = sim.camera.followed;
    for (index, runner) in sim.runners.iter().enumerate() {
        if runner.finished {
            continue;
        }
        let mut color = DOT_COLORS[index];
        if rides && index == 0 {
            color = PLAYER_DOT_COLORS
                .get(usize::from(sim.setup.player.color))
                .copied()
                .unwrap_or(color);
        }
        if sim.setup.rival && index == 1 {
            color = RIVAL_DOT_COLOR;
        }
        // The followed runner's dot blinks between full and half color.
        let bright = index == followed && frame & 8 != 0;
        if !bright {
            color = color.map(|channel| channel >> 1);
        }
        let position = DOT_ORIGIN
            + right
            + Vec2::new(
                (runner.position.x / DOT_SCALE[0]) as f32,
                (runner.position.z / DOT_SCALE[1]) as f32,
            );
        let depth = if index == followed {
            FOLLOWED_DOT_DEPTH
        } else {
            DOT_DEPTH
        };
        draws.rectangle(stream::TRANSLUCENT, position, DOT_SIZE, color, depth);
    }
    draws.textured(
        stream::MINIMAP,
        Vec2::new(
            f32::from(MINIMAP_POSITION[0]),
            f32::from(MINIMAP_POSITION[1]),
        ) + right,
        MINIMAP_SIZE,
        Vec2::ZERO,
        MINIMAP_UV_SIZE,
        MINIMAP_DEPTH,
        0,
    );
    if rides {
        let player = &sim.runners[0];
        let lit = player.dash_timer != 0 && frame & 4 != 0;
        draws.textured(
            if lit {
                stream::GAUGE_LIT
            } else {
                stream::GAUGE
            },
            Vec2::new(f32::from(GAUGE_POSITION[0]), f32::from(GAUGE_POSITION[1])) + left,
            GAUGE_SIZE,
            Vec2::ZERO,
            GAUGE_UV_SIZE,
            0.0,
            0,
        );
        let top = if player.stamina_max == 0 {
            FILL_BOTTOM
        } else {
            (FILL_EMPTY_TOP - player.stamina * FILL_HEIGHT / player.stamina_max).min(FILL_BOTTOM)
        };
        draws.rectangle(
            stream::OPAQUE,
            Vec2::new(FILL_X, top as f32) + left,
            Vec2::new(FILL_WIDTH, (FILL_BOTTOM - top) as f32),
            FILL_COLOR,
            0.0,
        );
    }
}

/// Adds the fade quad of the frame.
///
/// The quad covers `margin` HUD pixels at each side of the frame.
pub(crate) fn fade(draws: &mut ScreenDraws, sim: &ChocoboSim, margin: f32) {
    if sim.fade.level == 0 {
        return;
    }
    let [left, right] = [-margin, FADE_SIZE.x + margin];
    draws.quads.push(ScreenQuad {
        stream: stream::TRANSLUCENT,
        corners: [
            Vec2::new(left, 0.0),
            Vec2::new(right, 0.0),
            Vec2::new(left, FADE_SIZE.y),
            Vec2::new(right, FADE_SIZE.y),
        ],
        uv: Vec2::ZERO,
        uv_size: Vec2::ZERO,
        color: [0, 0, 0, sim.fade.level.clamp(0, FADE_BLACK - 1) as u8],
        depth: FADE_DEPTH,
        palette: 0,
    });
}

/// Sorts the runners into the portrait slots: finished runners by rank,
/// then running runners by position.
fn sort(state: &mut HudState, sim: &ChocoboSim) {
    let mut keys: Vec<(usize, i32)> = sim
        .runners
        .iter()
        .enumerate()
        .map(|(index, runner)| {
            let key = if runner.finished {
                runner.rank
            } else {
                runner.order + 10
            };
            (index, key)
        })
        .collect();
    // The race runs six passes of adjacent swaps; a stable sort orders alike.
    keys.sort_by_key(|(_, key)| *key);
    for (slot, (number, _)) in keys.into_iter().enumerate() {
        let runner = &sim.runners[number];
        let face_index = if runner.finished {
            5 + runner.rank.max(0) as usize
        } else {
            runner.anim.max(0) as usize
        };
        let face = FACES.get(face_index).copied().unwrap_or(0);
        if let Some(entry) = state.slots.get_mut(slot) {
            *entry = Some((number, face));
        }
    }
}

/// Adds the bubble and the portrait of a slot.
fn portrait(draws: &mut ScreenDraws, sim: &ChocoboSim, slot: usize, number: usize, face: u8) {
    let rides = sim.setup.player_rides;
    let row = f32::from(PORTRAIT_ROWS[slot]);
    let (x, bubble_y) = if rides {
        (slot as f32 * 40.0 + 8.0, row)
    } else {
        (slot as f32 * 50.0 + 16.0, row + WATCH_ROW_OFFSET)
    };
    let bubble_v = if number < 3 { 0.0 } else { 0.375 };
    draws.textured(
        stream::BUBBLES,
        Vec2::new(x + 8.0, bubble_y),
        BUBBLE_SIZE,
        Vec2::new(BUBBLE_U.get(number).copied().unwrap_or(0.0), bubble_v) + HALF_TEXEL,
        Vec2::from(BUBBLE_UV_SIZE) - 2.0 * HALF_TEXEL,
        0.0,
        0,
    );
    let face = usize::from(face);
    let face_v = if face < 4 { 0.0 } else { 0.5 };
    let mut palette = PORTRAIT_PALETTES.get(number).copied().unwrap_or(0);
    if rides && number == 0 {
        palette = PLAYER_PORTRAIT_PALETTES
            .get(usize::from(sim.setup.player.color))
            .copied()
            .unwrap_or(palette);
    }
    if sim.setup.rival && number == 1 {
        palette = RIVAL_PORTRAIT_PALETTE;
    }
    draws.textured(
        stream::PORTRAITS,
        Vec2::new(x, bubble_y + PORTRAIT_OFFSET),
        PORTRAIT_SIZE,
        Vec2::new(PORTRAIT_U.get(face).copied().unwrap_or(0.0), face_v) + HALF_TEXEL,
        Vec2::from(PORTRAIT_UV_SIZE) - 2.0 * HALF_TEXEL,
        0.0,
        palette,
    );
}
