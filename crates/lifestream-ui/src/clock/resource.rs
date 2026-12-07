//! Clock glyph resources.
//!
//! This module maps the `MM:SS` clock glyphs used by clock-style window
//! specials into the unified UI glyph atlas. Source rectangles are hi-res
//! `btl_win_b_h.tex` pixels in the battle-window band. Display sizes are
//! logical UI pixels in the 320x240 UI coordinate space.

use crate::atlas::{UiAtlasSprite, UiAtlasUv, UiGlyphMaterial, UiResourceAtlas};
use bevy::prelude::{Handle, Resource};
use lifestream_formats::ui::AtlasRect;
use log::info;

/// TEX palette used for clock glyph decoding.
///
/// The renderer selects CLUT page `0x0c` for clock quads.
pub(crate) const CLOCK_PALETTE_INDEX: usize = 0x0c;
/// Digit source width in hi-res texture pixels.
const CLOCK_DIGIT_SOURCE_WIDTH: usize = 32;
/// Digit source height in hi-res texture pixels.
const CLOCK_DIGIT_SOURCE_HEIGHT: usize = 42;
/// Colon source width in hi-res texture pixels.
const CLOCK_COLON_SOURCE_WIDTH: usize = 16;
/// Colon source height in hi-res texture pixels.
const CLOCK_COLON_SOURCE_HEIGHT: usize = 42;
/// Digit display width in logical UI pixels.
const CLOCK_DIGIT_WIDTH: f32 = 16.0;
/// Digit display height in logical UI pixels.
const CLOCK_DIGIT_HEIGHT: f32 = 21.0;
/// Colon display width in logical UI pixels.
const CLOCK_COLON_WIDTH: f32 = 8.0;
/// Colon display height in logical UI pixels.
const CLOCK_COLON_HEIGHT: f32 = 21.0;
/// Even-second colon source rectangle in `btl_win_b_h.tex`.
const CLOCK_COLON_EVEN_RECT: AtlasRect = AtlasRect {
    x: 64,
    y: 160,
    w: CLOCK_COLON_SOURCE_WIDTH,
    h: CLOCK_COLON_SOURCE_HEIGHT,
};
/// Odd-second colon source rectangle in `btl_win_b_h.tex`.
const CLOCK_COLON_ODD_RECT: AtlasRect = AtlasRect {
    x: 80,
    y: 160,
    w: CLOCK_COLON_SOURCE_WIDTH,
    h: CLOCK_COLON_SOURCE_HEIGHT,
};

/// Resource holding clock digit and colon atlas metadata.
///
/// The resource is stored in [`crate::resources::GuiResources`] after shared GUI loading
/// completes.
/// Window rendering later selects four digits and one colon variant for
/// `MM:SS`.
#[derive(Resource, Debug)]
pub struct ClockResource {
    /// Palette-row material used by all clock glyph quads.
    pub material: Handle<UiGlyphMaterial>,
    /// Digit glyphs indexed by numeric value `0..=9`.
    pub digits: [UiAtlasSprite; 10],
    /// Colon glyph shown on even remaining-second values.
    pub colon_even: UiAtlasSprite,
    /// Colon glyph shown on odd remaining-second values.
    pub colon_odd: UiAtlasSprite,
}

/// Builds clock glyph metadata for the unified UI glyph atlas.
pub(crate) fn load_clock_from_unified_atlas(
    atlas: &UiResourceAtlas,
) -> anyhow::Result<ClockResource> {
    let material = atlas
        .material_for_battle_window_palette(CLOCK_PALETTE_INDEX)
        .ok_or_else(|| {
            anyhow::anyhow!(
                "clock palette row {} is missing from the UI resource atlas",
                CLOCK_PALETTE_INDEX
            )
        })?
        .clone();
    let digits = std::array::from_fn(|digit| {
        let rect = digit_rect(digit);
        create_clock_glyph(
            offset_rect(&rect, atlas.battle_window_y_offset()),
            CLOCK_DIGIT_WIDTH,
            CLOCK_DIGIT_HEIGHT,
            atlas.width() as usize,
            atlas.height() as usize,
        )
    });

    info!("Loaded clock glyph metadata from unified UI glyph atlas");
    Ok(ClockResource {
        material,
        digits,
        colon_even: create_clock_glyph(
            offset_rect(&CLOCK_COLON_EVEN_RECT, atlas.battle_window_y_offset()),
            CLOCK_COLON_WIDTH,
            CLOCK_COLON_HEIGHT,
            atlas.width() as usize,
            atlas.height() as usize,
        ),
        colon_odd: create_clock_glyph(
            offset_rect(&CLOCK_COLON_ODD_RECT, atlas.battle_window_y_offset()),
            CLOCK_COLON_WIDTH,
            CLOCK_COLON_HEIGHT,
            atlas.width() as usize,
            atlas.height() as usize,
        ),
    })
}

/// Returns the hi-res source rectangle for `digit`.
///
/// `digit` must be less than `10`. Callers pass values from
/// [`std::array::from_fn`] with length `10`.
fn digit_rect(digit: usize) -> AtlasRect {
    if digit < 5 {
        AtlasRect {
            x: 96 + digit * CLOCK_DIGIT_SOURCE_WIDTH,
            y: 160,
            w: CLOCK_DIGIT_SOURCE_WIDTH,
            h: CLOCK_DIGIT_SOURCE_HEIGHT,
        }
    } else {
        AtlasRect {
            x: 96 + (digit - 5) * CLOCK_DIGIT_SOURCE_WIDTH,
            y: 208,
            w: CLOCK_DIGIT_SOURCE_WIDTH,
            h: CLOCK_DIGIT_SOURCE_HEIGHT,
        }
    }
}

/// Returns `rect` shifted into the unified atlas coordinate space.
fn offset_rect(rect: &AtlasRect, y_offset: usize) -> AtlasRect {
    AtlasRect {
        x: rect.x,
        y: rect.y.saturating_add(y_offset),
        w: rect.w,
        h: rect.h,
    }
}

/// Creates a clock glyph resource from atlas metadata.
///
/// The UV rectangle runs between the centers of the edge texels. The cells
/// touch their neighbors in the atlas, and a UV edge on the cell boundary lets
/// nearest sampling pick the texel row or column of the neighbor, which shows
/// as a line along the clock's edge.
fn create_clock_glyph(
    rect: AtlasRect,
    display_w: f32,
    display_h: f32,
    atlas_width: usize,
    atlas_height: usize,
) -> UiAtlasSprite {
    UiAtlasSprite {
        uv: UiAtlasUv::from_texel_center_rect(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            atlas_width,
            atlas_height,
        ),
        width: display_w,
        height: display_h,
    }
}
