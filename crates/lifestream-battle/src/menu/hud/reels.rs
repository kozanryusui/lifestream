//! Draws Tifa's Limit reels and Cait Sith's Slots inside the reel window.
//!
//! Menu focus owns the reel counters; rendering redraws the symbols and the edge
//! shading when the drawn counters change. The drawn counters move between fixed
//! ticks by the fixed-time overstep, so the reels move on every render. The reel window owns a [`ReelArea`]
//! whose children are the drawn sprites.
//!
//! # Native layout
//!
//! The reel window spans the screen width at native `(0, 348, 640, 112)`. The reel
//! area starts at native Y 354 and is 100 native pixels tall. Cait Sith's three
//! reels span native X 216 through 407. For Tifa's `n` reels the area starts at
//! native X `320 - 32 * n` and is `64 * n` native pixels wide. Reel `i` draws at
//! area X `64 * i`; row `r` of five draws at area Y `-30 + 32 * r` plus the reel's
//! scroll. Lifestream scrolls a reel `8 * counter` native pixels down; see
//! [`crate::menu::reels`]. Black shading darkens the
//! top and bottom 32 native pixels of the area in 16 strips of two pixels each,
//! strongest at the edge.

use crate::art::{BattlePanelSprites, SlotSymbolSprites};
use crate::{
    menu::{
        reels, slots,
        state::{MenuChoices, MenuState},
    },
    turn::command::ReelSymbol,
};
use lifestream_ui::{
    canvas::UiCanvas,
    gradient::{UiGradientBlendMode, UiGradientCorners, UiGradientRect},
    LifestreamUi, UiPointHighRes, UiPointLowRes, UiRectHighRes,
};

use bevy::{camera::visibility::RenderLayers, prelude::*};

/// Marks the window-local origin of the reel window and records its drawn state.
#[derive(Component, Default)]
pub(crate) struct ReelArea {
    /// Drawn state of the children, or `None` before the first draw.
    shown: Option<ReelDraw>,
}

/// Lists the menu state values that the reel window draws.
#[derive(Clone, PartialEq)]
enum ReelDraw {
    /// Draws nothing outside the reel and Slots windows.
    Empty,
    /// Draws Tifa's reels.
    Reels {
        /// Drawn fractional counters in reel order.
        shown: Vec<f32>,
        /// Sequence cell of each reel.
        candidates: Vec<usize>,
        /// Number of reels, which sets the area width.
        count: usize,
    },
    /// Draws Cait Sith's reels with their drawn fractional counters.
    Slots([f32; 3]),
}

/// Defines the reel area top below the window top: native Y 354 - 348.
const AREA_TOP: i16 = 6;

/// Defines the reel area height in native pixels.
const AREA_HEIGHT: u16 = 100;

/// Defines the native window X of Cait Sith's first reel.
const SLOTS_LEFT: i16 = 216;

/// Redraws the reels in [`Update`] from menu focus when the drawn state changes.
pub(crate) fn present(
    mut commands: Commands,
    mut ui: LifestreamUi,
    sprites: Res<BattlePanelSprites>,
    symbols: Res<SlotSymbolSprites>,
    fixed: Res<Time<Fixed>>,
    roots: Query<(&MenuState, &MenuChoices)>,
    mut areas: Query<(Entity, &mut ReelArea, &RenderLayers, Option<&Children>)>,
) {
    let Ok((state, choices)) = roots.single() else {
        return;
    };
    let fraction = fixed.overstep_fraction();
    let draw = match state {
        MenuState::Reels { spin, .. } => ReelDraw::Reels {
            shown: (0..spin.counters.len())
                .map(|reel| spin.drawn(reel, fraction))
                .collect(),
            candidates: choices.reels.iter().map(|reel| reel.candidate).collect(),
            count: spin.counters.len(),
        },
        MenuState::Slots { spin, .. } => {
            ReelDraw::Slots([0, 1, 2].map(|reel| spin.drawn(reel, fraction)))
        }
        _ => ReelDraw::Empty,
    };
    for (entity, mut area, layers, children) in &mut areas {
        if area.shown.as_ref() == Some(&draw) {
            continue;
        }
        if let Some(children) = children {
            for child in children.iter() {
                commands.entity(child).despawn();
            }
        }
        let canvas = UiCanvas::new_child(layers.clone(), 0.0, entity);
        match &draw {
            ReelDraw::Reels { shown, .. } => {
                draw_reels(&mut commands, &mut ui, &canvas, &sprites, shown, choices)
            }
            ReelDraw::Slots(shown) => draw_slots(&mut commands, &mut ui, &canvas, &symbols, shown),
            ReelDraw::Empty => {}
        }
        area.shown = Some(draw.clone());
    }
}

/// Draws Tifa's reels and their edge shading.
fn draw_reels(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    canvas: &UiCanvas,
    sprites: &BattlePanelSprites,
    shown: &[f32],
    choices: &MenuChoices,
) {
    let Ok(count) = u16::try_from(shown.len()) else {
        return;
    };
    let Ok(left) = i16::try_from(320 - 32 * u32::from(count)) else {
        return;
    };
    let clip = UiRectHighRes::new(left, AREA_TOP, 64 * count, AREA_HEIGHT);
    for (index, (drawn, reel)) in shown.iter().zip(&choices.reels).enumerate() {
        let (counter, part) = split(*drawn);
        // Eight native pixels per count: the symbol step of four counts plus the
        // part of the step already passed.
        let scroll = (f32::from(counter & 3) + part) * 8.0;
        for row in 0..5 {
            let sprite = match reels::symbol(reel.candidate, counter, row) {
                ReelSymbol::Miss => &sprites.reel_symbols[0],
                ReelSymbol::Hit => &sprites.reel_symbols[1],
                ReelSymbol::Yeah => &sprites.reel_symbols[2],
            };
            // Native row Y 324 + 32 * r is 30 pixels above the area top at window Y 6.
            ui.clipped_atlas_sprite(
                commands,
                canvas,
                sprite,
                UiPointHighRes::new(
                    f32::from(left) + 64.0 * index as f32,
                    f32::from(AREA_TOP) - 30.0 + 32.0 * row as f32 + scroll,
                ),
                clip,
                0.0,
            );
        }
    }
    shade(commands, ui, canvas, left, 64 * count);
}

/// Draws Cait Sith's three reels and their edge shading.
///
/// Native layout: reel `i` draws at window X `216 + 64 * i`; row `r` of three draws
/// at screen Y `260 + 96 * r + 12 * (counter & 7)`, which is window Y `-88 + ...`.
/// The fractional part of the drawn counter adds its share of the next 12 pixels.
fn draw_slots(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    canvas: &UiCanvas,
    symbols: &SlotSymbolSprites,
    shown: &[f32; 3],
) {
    let clip = UiRectHighRes::new(SLOTS_LEFT, AREA_TOP, 192, AREA_HEIGHT);
    for (reel, drawn) in shown.iter().enumerate() {
        let (counter, part) = split(*drawn);
        for row in 0..3 {
            let symbol = slots::symbol(reel, counter, row);
            let Some(parts) = symbols
                .symbols
                .get(reel)
                .and_then(|reel| reel.get(usize::from(symbol)))
            else {
                continue;
            };
            let x = f32::from(SLOTS_LEFT) + 64.0 * reel as f32;
            let y = -88.0 + 96.0 * row as f32 + 12.0 * (f32::from(counter & 7) + part);
            for part in parts {
                ui.clipped_textured_rect(
                    commands,
                    canvas,
                    &part.texture,
                    &part.uv,
                    32.0,
                    part.height,
                    UiPointHighRes::new(x, y + part.offset * 2.0),
                    clip,
                    0.0,
                );
            }
        }
    }
    shade(commands, ui, canvas, SLOTS_LEFT, 192);
}

/// Shades the top and bottom of a reel area starting at native window X `left`.
///
/// Each edge shades 16 strips of two native pixels; strip `i` from the edge has
/// alpha `0xe0 - 14 * i`, which falls from 224 to 14.
pub(super) fn shade(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    canvas: &UiCanvas,
    left: i16,
    width: u16,
) {
    let width = f32::from(width) / 2.0;
    let height = f32::from(AREA_HEIGHT) / 2.0;
    let mut strips = Vec::with_capacity(32);
    for strip in 0..16u8 {
        // Black strips fade from alpha 0xe0 by 14 per row toward the reel center.
        let color = u32::from(0xe0 - 14 * strip) << 24;
        let corners = UiGradientCorners::from_argb(color, color, color, color);
        let offset = f32::from(strip);
        for y in [offset, height - offset - 1.0] {
            strips.push(UiGradientRect::new(0.0, y, width, 1.0, corners.clone()));
        }
    }
    ui.gradient_rects(
        commands,
        canvas,
        &strips,
        UiGradientBlendMode::Alpha,
        UiPointLowRes::new(f32::from(left) / 2.0, f32::from(AREA_TOP) / 2.0),
        0.1,
    );
}

/// Splits a drawn counter into its whole counter and the part of the next count.
///
/// The whole counter wraps like the 16-bit menu counters.
pub(super) fn split(drawn: f32) -> (i16, f32) {
    let whole = drawn.floor();
    // Truncation to 16 bits wraps like the counters; the floor is a whole number.
    (whole as i32 as i16, drawn - whole)
}
