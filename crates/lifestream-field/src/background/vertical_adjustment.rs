//! Field-specific vertical background presentation adjustments live here.
//!
//! Layer 0 and layer 1 normally retain their serialized field-space
//! rectangles. This module updates their shader rectangle rows when active
//! field metadata changes background submission relative to camera composition.
//! Tile ownership, visibility, and depth stay in the existing background
//! modules.

use crate::{
    background::{
        material::{
            write_field_background_tile_rect, FieldBackgroundFieldRect,
            FieldBackgroundMaterialRefresh,
        },
        tile::BackgroundTileDataRow,
    },
    camera::{position::FieldCameraWindow, FIELD_RENDER_VIEWPORT_HEIGHT},
    quirks, Field,
};

use bevy::prelude::*;
use log::error;

/// Stores a background rectangle that can receive a field-specific Y adjustment.
#[derive(Component, Debug)]
pub(super) struct FieldBackgroundVerticalAdjustment {
    /// Background layer index, restricted to layer 0 or layer 1.
    pub(super) layer_index: usize,
    /// Unadjusted rectangle center X in logical field pixels, positive right.
    pub(super) center_x: f32,
    /// Unadjusted rectangle center Y in Bevy local field pixels, positive up.
    pub(super) center_y: f32,
    /// Rectangle width in logical field pixels.
    pub(super) width: f32,
    /// Rectangle height in logical field pixels.
    pub(super) height: f32,
    /// Upward adjustment stored in the shader row, in logical field pixels.
    pub(super) applied_adjustment: f32,
}

/// Applies field-specific layer 0 and layer 1 vertical presentation adjustments.
///
/// Runs after camera-window positioning during render updates. The composition
/// lower Y value uses the `224`-pixel render viewport rather
/// than the `240`-pixel logical camera clamp.
pub(super) fn background_update_vertical_adjustments(
    field: Res<Field>,
    camera_window: Res<FieldCameraWindow>,
    mut rows: Query<(
        &mut FieldBackgroundVerticalAdjustment,
        &BackgroundTileDataRow,
    )>,
    mut images: ResMut<Assets<Image>>,
    mut material_refresh: FieldBackgroundMaterialRefresh,
) {
    let composition_lower_y = camera_window.y + FIELD_RENDER_VIEWPORT_HEIGHT / 2.0;
    for (mut adjustment, tile_data_row) in &mut rows {
        let next_adjustment = quirks::background::vertical_presentation_adjustment(
            &field.fld.name,
            adjustment.layer_index,
            composition_lower_y,
            camera_window.scripted_scroll_composition,
        );
        if next_adjustment == adjustment.applied_adjustment {
            continue;
        }

        let Some(mut image) = images.get_mut(&tile_data_row.tile_data_texture) else {
            error!("Background vertical adjustment skipped because tile data is missing");
            continue;
        };
        let field_rect = FieldBackgroundFieldRect {
            center_x: adjustment.center_x,
            center_y: adjustment.center_y + next_adjustment,
            width: adjustment.width,
            height: adjustment.height,
        };
        if let Err(error) =
            write_field_background_tile_rect(&mut image, tile_data_row.row_index, &field_rect)
        {
            error!("Background vertical adjustment skipped: {error}");
            continue;
        }

        adjustment.applied_adjustment = next_adjustment;
        material_refresh.touch(&tile_data_row.material_handle);
    }
}
