//! Cursor sprite metadata.
//!
//! This module maps the menu hand cursor, the refused hand and the shadow into
//! the unified UI atlas.
//! Source texture coordinates are hi-res menu texture pixels. Display sizes are
//! logical UI pixels in the 320x240 UI coordinate space.

use super::{UiArtVariants, LOW_HAND_STRETCH};
use crate::atlas::{UiAtlasSprite, UiAtlasUv, UiGlyphMaterial, UiPaletteSprite, UiResourceAtlas};

use std::ops::RangeInclusive;

use bevy::prelude::{Handle, Resource};
use lifestream_formats::ui::AtlasRect;
use log::info;

/// TEX palette used for the hand cursor sprite.
///
/// The renderer selects CLUT page `0x01` for the hand pointer.
pub(crate) const CURSOR_HAND_PALETTE_INDEX: usize = 0x01;

/// TEX palette used for the refused hand sprite.
///
/// The renderer selects CLUT page `0x07` for the hand with the red cross.
pub(crate) const CURSOR_REFUSED_PALETTE_INDEX: usize = 0x07;

/// Palette colors of the refused hand that only its red cross uses.
pub(crate) const REFUSAL_CROSS_COLORS: RangeInclusive<usize> = 11..=14;

/// TEX palette used for the cursor shadow sprite.
///
/// The renderer selects CLUT page `0x00` for the shadow source colors.
pub(crate) const CURSOR_SHADOW_PALETTE_INDEX: usize = 0x00;

/// Alpha applied to non-transparent cursor shadow palette colors.
///
/// The cursor shadow uses per-quad alpha `0x80` while the source palette
/// carries opaque color values.
pub(crate) const CURSOR_SHADOW_ALPHA: u8 = 0x80;

/// Display width of the hand cursor in logical UI pixels.
///
/// Source: the high-resolution cursor rectangle is `48x26` texture pixels and
/// displays at half scale in the `320x240` screen space.
pub(crate) const CURSOR_HAND_WIDTH: f32 = 24.0;

/// Display height of the hand cursor in logical UI pixels.
///
/// Source: the high-resolution cursor rectangle is `48x26` texture pixels and
/// displays at half scale in the `320x240` screen space.
pub const CURSOR_HAND_HEIGHT: f32 = 13.0;

/// Display height of the refused hand in logical UI pixels.
///
/// Source: the high-resolution refused hand rectangle is `48x32` texture pixels
/// and displays at half scale in the `320x240` screen space. Its width equals
/// [`CURSOR_HAND_WIDTH`].
pub const CURSOR_REFUSED_HEIGHT: f32 = 16.0;

/// Display width of the cursor shadow in logical UI pixels.
///
/// Source: the high-resolution cursor shadow rectangle is `48x8` texture
/// pixels and displays at half scale in the `320x240` screen space.
pub(crate) const CURSOR_SHADOW_WIDTH: f32 = 24.0;

/// Display height of the cursor shadow in logical UI pixels.
///
/// Source: the high-resolution cursor shadow rectangle is `48x8` texture
/// pixels and displays at half scale in the `320x240` screen space.
pub(crate) const CURSOR_SHADOW_HEIGHT: f32 = 4.0;

/// Hi-res hand pointer sprite region in `btl_win_b_h.tex`.
const CURSOR_HAND_RECT: AtlasRect = AtlasRect {
    x: 192,
    y: 16,
    w: 48,
    h: 26,
};

/// Hi-res region of the hand with a red cross in `btl_win_a_h.tex`.
const CURSOR_REFUSED_RECT: AtlasRect = AtlasRect {
    x: 80,
    y: 32,
    w: 48,
    h: 32,
};

/// Hi-res region of the red cross inside [`CURSOR_REFUSED_RECT`].
const REFUSAL_CROSS_RECT: AtlasRect = AtlasRect {
    x: 82,
    y: 32,
    w: 40,
    h: 32,
};

/// Display width of the red cross in logical UI pixels, half of its source width.
const REFUSAL_CROSS_WIDTH: f32 = 20.0;

/// Hi-res shadow sprite region in `btl_win_a_h.tex`.
const CURSOR_SHADOW_RECT: AtlasRect = AtlasRect {
    x: 48,
    y: 152,
    w: 48,
    h: 8,
};

/// Resource holding hand cursor atlas metadata.
///
/// The cursor consists of a hand pointer and a shadow underneath. The resource
/// is stored in [`super::GuiResources`] after shared GUI loading completes.
#[derive(Resource, Debug)]
pub struct CursorResource {
    /// Hand pointer sprite metadata in the unified UI atlas for each [`UiArtSet`](super::UiArtSet) context.
    ///
    /// The [`UiArtSet::Low`](super::UiArtSet::Low) sprite samples the `_h` hand narrowed by
    /// [`LOW_HAND_STRETCH`] on the same quad.
    pub hand: UiArtVariants<UiAtlasSprite>,
    /// Shadow sprite metadata in the unified UI atlas for each [`UiArtSet`](super::UiArtSet) context.
    pub shadow: UiArtVariants<UiAtlasSprite>,
    /// Hand with a red cross that battle recipient hands alternate with while
    /// the battle lock refuses confirmation.
    pub refused: UiAtlasSprite,
    /// Red cross of [`Self::refused`] without the hand, for status icons.
    pub refusal_cross: UiPaletteSprite,
    /// Unified-atlas palette material used by the hand pointer.
    pub hand_material: Handle<UiGlyphMaterial>,
    /// Unified-atlas palette material used by [`Self::refused`].
    pub refused_material: Handle<UiGlyphMaterial>,
    /// Unified-atlas alpha-adjusted palette material used by the cursor shadow.
    pub(crate) shadow_material: Handle<UiGlyphMaterial>,
}

/// Builds cursor sprite metadata for the unified UI atlas.
pub(super) fn load_cursor_from_unified_atlas(
    atlas: &UiResourceAtlas,
) -> anyhow::Result<CursorResource> {
    let hand_material = atlas
        .material_for_battle_window_palette(CURSOR_HAND_PALETTE_INDEX)
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("Cursor hand palette is unavailable"))?;
    let refused_material = atlas
        .material_for_battle_window_palette(CURSOR_REFUSED_PALETTE_INDEX)
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("Refused cursor palette is unavailable"))?;
    let shadow_material = atlas
        .cursor_shadow_material()
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("Cursor shadow palette is unavailable"))?;
    let refusal_cross_material = atlas
        .refusal_cross_material()
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("Refusal cross palette is unavailable"))?;
    let hand = create_cursor_glyph(
        offset_rect(&CURSOR_HAND_RECT, 0, atlas.battle_window_y_offset()),
        CURSOR_HAND_WIDTH,
        CURSOR_HAND_HEIGHT,
        atlas.width() as usize,
        atlas.height() as usize,
    );
    let shadow = create_cursor_glyph(
        offset_rect(
            &CURSOR_SHADOW_RECT,
            atlas.btl_win_a_x_offset(),
            atlas.battle_window_y_offset(),
        ),
        CURSOR_SHADOW_WIDTH,
        CURSOR_SHADOW_HEIGHT,
        atlas.width() as usize,
        atlas.height() as usize,
    );
    info!("Loaded cursor sprite metadata from unified UI atlas");
    Ok(CursorResource {
        hand: UiArtVariants {
            low: hand.stretched(LOW_HAND_STRETCH),
            high: hand,
        },
        shadow: UiArtVariants {
            low: shadow.stretched(LOW_HAND_STRETCH),
            high: shadow,
        },
        refused: create_cursor_glyph(
            offset_rect(
                &CURSOR_REFUSED_RECT,
                atlas.btl_win_a_x_offset(),
                atlas.battle_window_y_offset(),
            ),
            CURSOR_HAND_WIDTH,
            CURSOR_REFUSED_HEIGHT,
            atlas.width() as usize,
            atlas.height() as usize,
        ),
        refusal_cross: UiPaletteSprite {
            sprite: create_cursor_glyph(
                offset_rect(
                    &REFUSAL_CROSS_RECT,
                    atlas.btl_win_a_x_offset(),
                    atlas.battle_window_y_offset(),
                ),
                REFUSAL_CROSS_WIDTH,
                CURSOR_REFUSED_HEIGHT,
                atlas.width() as usize,
                atlas.height() as usize,
            ),
            material: refusal_cross_material,
        },
        hand_material,
        refused_material,
        shadow_material,
    })
}

/// Returns `rect` shifted into the unified atlas coordinate space.
fn offset_rect(rect: &AtlasRect, x_offset: usize, y_offset: usize) -> AtlasRect {
    AtlasRect {
        x: rect.x.saturating_add(x_offset),
        y: rect.y.saturating_add(y_offset),
        w: rect.w,
        h: rect.h,
    }
}

/// Creates cursor sprite metadata from atlas coordinates.
///
/// The UVs end at the centers of the edge texels, so filtering at the
/// sprite edges does not sample the neighbouring atlas art.
fn create_cursor_glyph(
    rect: AtlasRect,
    width: f32,
    height: f32,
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
        width,
        height,
    }
}
