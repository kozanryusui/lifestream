//! Rainbow and flash text effect systems.
//!
//! Glyphs marked with [`RainbowGlyph`] cycle through all 8 font colors
//! by swapping their material handle each frame, at a rate set per glyph. Glyphs marked with
//! [`FlashGlyph`] toggle visibility on a 4-frame cycle.

use super::visual::UiSheetGlyph;
use crate::{
    atlas::UiGlyphMaterial,
    color::UiColorMaterial,
    resources::{FontColor, GuiResources},
};

use bevy::prelude::*;

// ---------------------------------------------------------------------------
// Components
// ---------------------------------------------------------------------------

/// Rainbow color steps per second for dialog text: one step every 4 frames at 30 FPS.
pub const DIALOG_RAINBOW_RATE: f32 = 7.5;

/// Sets the rainbow color step rate for the glyphs of a mutable text root.
///
/// Owners insert it on the [`UiTextRun`](super::mutable::UiTextRun) root before the
/// text is laid out; the rate applies to glyphs spawned afterwards. Roots without
/// it use [`DIALOG_RAINBOW_RATE`].
#[derive(Component, Debug, Clone, Copy)]
pub struct UiRainbowRate {
    /// Color steps per second.
    pub steps_per_second: f32,
}

/// Marks a glyph for rainbow color cycling.
///
/// The `char_index` field offsets the color cycle so adjacent glyphs
/// display different colors at the same time.
#[derive(Component, Debug)]
pub struct RainbowGlyph {
    /// Phase offset into the color cycle.
    pub(crate) char_index: usize,
    /// Color steps per second.
    pub(crate) steps_per_second: f32,
}

/// Marks a glyph for flash (blinking) visibility.
#[derive(Component, Debug)]
pub(crate) struct FlashGlyph;

// ---------------------------------------------------------------------------
// Color order
// ---------------------------------------------------------------------------

/// Color order for the rainbow cycle, matching the game's palette indices.
pub const RAINBOW_COLORS: [FontColor; 8] = [
    FontColor::Normal,
    FontColor::Blue,
    FontColor::Red,
    FontColor::Purple,
    FontColor::Green,
    FontColor::Cyan,
    FontColor::Yellow,
    FontColor::White,
];

// ---------------------------------------------------------------------------
// Systems
// ---------------------------------------------------------------------------

/// Cycles rainbow glyph materials through all 8 font colors during [`Update`].
///
/// Glyph `i` shows color `(step - i) & 7`, where `step` counts elapsed seconds
/// times the glyph's step rate.
pub fn ui_update_rainbow_glyphs(
    time: Res<Time>,
    gui: Res<GuiResources>,
    mut query: Query<(&RainbowGlyph, &mut MeshMaterial2d<UiGlyphMaterial>)>,
    mut sheet_glyphs: Query<(
        &RainbowGlyph,
        &UiSheetGlyph,
        &mut MeshMaterial2d<UiColorMaterial>,
    )>,
) {
    let atlas = &gui.atlas;

    for (rainbow, mut material) in &mut query {
        let step = (time.elapsed_secs() * rainbow.steps_per_second) as u32;
        let color_idx = (step.wrapping_sub(rainbow.char_index as u32) & 7) as usize;
        let color = &RAINBOW_COLORS[color_idx];

        // Reassigning the same handle would still flag the glyph as changed.
        if let Some(new_handle) = atlas.material_for_font_color(color) {
            if material.0 != *new_handle {
                material.0 = new_handle.clone();
            }
        }
    }

    let Some(font) = &gui.japanese else {
        return;
    };
    for (rainbow, glyph, mut material) in &mut sheet_glyphs {
        let step = (time.elapsed_secs() * rainbow.steps_per_second) as u32;
        let color_idx = (step.wrapping_sub(rainbow.char_index as u32) & 7) as usize;
        if let Some(new_handle) = font.material(glyph.0, &RAINBOW_COLORS[color_idx]) {
            if material.0 != *new_handle {
                material.0 = new_handle.clone();
            }
        }
    }
}

/// Toggles flash glyph visibility on a 4-frame cycle.
///
/// Glyphs are visible for 4 frames, hidden for 4 frames at 30 FPS (~7.5Hz blink).
pub(crate) fn ui_update_flash_glyphs(
    time: Res<Time>,
    mut query: Query<&mut Visibility, With<FlashGlyph>>,
) {
    let visible = ((time.elapsed_secs() * 30.0) as u32 % 8) < 4;
    let vis = if visible {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };

    for mut visibility in &mut query {
        visibility.set_if_neq(vis);
    }
}
