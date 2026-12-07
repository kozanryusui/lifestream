//! Dialog text clip implementation lives here.

use super::*;

/// Builds a clipped glyph mesh and Bevy local center position.
pub(super) fn clipped_glyph_mesh_and_position(
    dialog: &DialogContent,
    layout: &DialogGlyphLayout,
    scroll: f32,
) -> (Mesh, f32, f32) {
    let mesh = clipped_glyph_mesh(layout, scroll);
    let (local_x, local_y) = glyph_local_position(dialog, layout, scroll);
    (mesh, local_x, local_y)
}

/// Builds a glyph mesh clipped against the top text boundary.
pub(super) fn clipped_glyph_mesh(layout: &DialogGlyphLayout, scroll: f32) -> Mesh {
    let crop_top = top_crop_px(layout, scroll);
    let visible_height = (layout.height - crop_top).max(0.0);
    let uv = clipped_glyph_uv(layout, crop_top);
    uv.build_quad_mesh(layout.width, visible_height)
}

/// Returns the Bevy local center position for a scrolled glyph.
pub(super) fn glyph_local_position(
    dialog: &DialogContent,
    layout: &DialogGlyphLayout,
    scroll: f32,
) -> (f32, f32) {
    let visible_top = layout.logical_y - scroll;
    let clipped_top = visible_top.max(TEXT_CLIP_TOP);
    let visible_height = (layout.height - top_crop_px(layout, scroll)).max(0.0);

    // Convert from logical UI space (top-left origin, Y-down) to Bevy
    // local space (center origin, Y-up). Clipped glyphs use the visible
    // rect center.
    let window_w = dialog.width as f32;
    let window_h = dialog.height as f32;
    let local_x = layout.logical_x + layout.width / 2.0 - window_w / 2.0;
    let local_y = window_h / 2.0 - clipped_top - visible_height / 2.0;
    (local_x, local_y)
}

/// Returns whether the glyph intersects the top text boundary.
pub(super) fn glyph_intersects_clip_top(layout: &DialogGlyphLayout, scroll: f32) -> bool {
    let visible_top = layout.logical_y - scroll;
    let visible_bottom = visible_top + layout.height;
    visible_top < TEXT_CLIP_TOP && visible_bottom > TEXT_CLIP_TOP
}

/// Returns how many logical pixels to crop from the glyph top.
fn top_crop_px(layout: &DialogGlyphLayout, scroll: f32) -> f32 {
    let visible_top = layout.logical_y - scroll;
    (TEXT_CLIP_TOP - visible_top).clamp(0.0, layout.height)
}

/// Returns UV coordinates cropped to the visible glyph height.
fn clipped_glyph_uv(layout: &DialogGlyphLayout, crop_top: f32) -> UiAtlasUv {
    if layout.height <= 0.0 {
        return UiAtlasUv {
            u_min: layout.uv.u_min,
            v_min: layout.uv.v_min,
            u_max: layout.uv.u_max,
            v_max: layout.uv.v_min,
        };
    }

    let v_span = layout.uv.v_max - layout.uv.v_min;
    let top_fraction = (crop_top / layout.height).clamp(0.0, 1.0);
    let v_min = layout.uv.v_min + v_span * top_fraction;
    UiAtlasUv {
        u_min: layout.uv.u_min,
        v_min,
        u_max: layout.uv.u_max,
        v_max: layout.uv.v_max.max(v_min),
    }
}
