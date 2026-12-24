//! Parallax scrolling for background layers 2 and 3.
//!
//! Field backgrounds can have layers that scroll relative to the camera
//! at a configurable rate. The map section defines per-layer parallax
//! multipliers and tile area dimensions in pixels for wrapping. Scripted scroll updates
//! set per-frame scroll velocity via [`BackgroundCommand::SetBackgroundScroll`].
//!
//! All background tiles move 1:1 with the camera through the Bevy projection
//! offset. Parallax layers should move slower. This system counteracts the
//! excess camera movement by shifting parallax tiles back in field space so
//! the net on-screen movement matches field data rules.
//!
//! [`parallax_tick`] adds the scroll velocity to the accumulators once per
//! field tick, as the field camera update does. Each engine frame then draws
//! the accumulator interpolated over the tick by the fixed overstep fraction,
//! so a steady scroll moves smoothly. A tick whose velocity changed draws its
//! final position at once: a script that sets a large velocity for one tick
//! to jump the layer back (field `woa_2`, entity 13) moves it in one step and
//! keeps the scroll cycle exact.

use super::{
    material::{
        write_field_background_tile_rect, FieldBackgroundFieldRect, FieldBackgroundMaterialRefresh,
    },
    tile::{BackgroundTileDataRow, BackgroundTileInfo},
    FieldLayerType,
};
use crate::background::script_layer;
use crate::camera::FIELD_LOGICAL_VIEWPORT_WIDTH;
use crate::vm::FieldScript;
use crate::{
    camera::{
        position::FieldCameraWindow, FIELD_RENDER_VIEWPORT_HEIGHT, FIELD_RENDER_VIEWPORT_WIDTH,
    },
    quirks, Field,
};

use bevy::{ecs::message::MessageReader, prelude::*};
use lifestream_vm_field::BackgroundCommand;
use log::{debug, error};
use std::array;

/// Runtime parallax scrolling state for a background layer.
#[derive(Debug, Clone)]
struct ParallaxLayerState {
    /// Tile area width in field pixels; tiles repeat at this distance.
    area_width: f32,
    /// Tile area height in field pixels; tiles repeat at this distance.
    area_height: f32,
    /// X scroll accumulator in sub-pixel units (16 per pixel); positive moves the layer left.
    scroll_x: f32,
    /// Y scroll accumulator in sub-pixel units (16 per pixel); positive moves the layer up.
    scroll_y: f32,
    /// X and Y scroll accumulators before the latest field tick, in sub-pixel units.
    previous_scroll: Vec2,
    /// Whether frames interpolate from [`Self::previous_scroll`] by the
    /// velocity; false after a tick whose velocity changed.
    interpolate: bool,
    /// Whether a velocity change waits for the next field tick.
    velocity_changed: bool,
    /// Wrap modulus for the X scroll accumulator (area width in sub-pixel units).
    wrap_x: f32,
    /// Wrap modulus for the Y scroll accumulator (area height in sub-pixel units).
    wrap_y: f32,
    /// Parallax multiplier for X as a fraction (0.25 = quarter camera speed).
    multiplier_x: f32,
    /// Parallax multiplier for Y as a fraction (0.25 = quarter camera speed).
    multiplier_y: f32,
    /// X scroll velocity in sub-pixel units per field tick.
    velocity_x: f32,
    /// Y scroll velocity in sub-pixel units per field tick.
    velocity_y: f32,
    /// Left and right edges of the layer's tiles in field pixels before the
    /// parallax offset, including quirk copies; [`None`] for a layer without
    /// tiles, and for a layer whose tiles do not cover every position the
    /// original 320 px view reaches, whose edge the original shows. A script
    /// that scrolls the layer in X also sets it to [`None`].
    content_x: Option<(f32, f32)>,
    /// Last effective tile-data offset and original view top-left corner in field pixels.
    ///
    /// The cache prevents unchanged parallax output from marking background
    /// tile-data textures as modified during idle frames.
    last_offset: Option<(Vec2, Vec2)>,
}

/// Resource holding parallax state for layers 2 and 3.
///
/// Index 0 is layer 2, index 1 is layer 3. [`None`] when the layer has no
/// parallax configuration.
#[derive(Resource, Debug)]
pub struct FieldParallaxState {
    /// Parallax state for layers 2 and 3.
    layers: [Option<ParallaxLayerState>; 2],
}

impl FieldParallaxState {
    /// Sets the scroll velocity for a layer. No-op for layers without parallax.
    ///
    /// A layer that a script scrolls in X no longer stops at the edges of its
    /// tiles: the script moves it across the view and past the edges, as the
    /// wind of field `woa_2` (352 px of tiles in a 640 px area).
    pub fn set_velocity(&mut self, layer: FieldLayerType, velocity_x: f32, velocity_y: f32) {
        let array_index = match layer {
            FieldLayerType::Layer(2) => 0,
            FieldLayerType::Layer(3) => 1,
            _ => return,
        };
        if let Some(state) = &mut self.layers[array_index] {
            state.velocity_changed |=
                state.velocity_x != velocity_x || state.velocity_y != velocity_y;
            state.velocity_x = velocity_x;
            state.velocity_y = velocity_y;
            if velocity_x != 0.0 {
                state.content_x = None;
            }
        }
    }

    /// Adds the scroll velocity to the accumulators of every parallax layer.
    ///
    /// Must run once per field tick, after the tick's velocity changes.
    fn tick(&mut self) {
        for layer in self.layers.iter_mut().flatten() {
            layer.previous_scroll = Vec2::new(layer.scroll_x, layer.scroll_y);
            layer.interpolate = !layer.velocity_changed;
            layer.velocity_changed = false;
            layer.scroll_x = wrap(layer.scroll_x + layer.velocity_x, layer.wrap_x);
            layer.scroll_y = wrap(layer.scroll_y + layer.velocity_y, layer.wrap_y);
        }
    }

    /// Computes the per-layer tile offset for each active parallax layer.
    ///
    /// `fraction` is the fixed overstep fraction from zero through one that
    /// places the frame between the previous and the latest field tick.
    /// `visible_x` is the left and right edge in field pixels of the part of
    /// the rendered view that the field mask leaves visible.
    /// Returns a [`ParallaxLayerOffset`] for each layer whose offset changed.
    /// The caller uses the offsets to reposition tiles in the tile-data
    /// texture.
    fn advance(
        &mut self,
        camera_x: f32,
        camera_y: f32,
        view_top_left: Vec2,
        visible_x: (f32, f32),
        fraction: f32,
    ) -> Vec<ParallaxLayerOffset> {
        let mut offsets = Vec::new();

        for (array_index, maybe_layer) in self.layers.iter_mut().enumerate() {
            let Some(layer) = maybe_layer else {
                continue;
            };

            // Interpolating from the unwrapped previous value keeps a wrap
            // inside the tick from sweeping across the whole area.
            let (scroll_x, scroll_y) = if layer.interpolate {
                (
                    wrap(
                        layer.previous_scroll.x + layer.velocity_x * fraction,
                        layer.wrap_x,
                    ),
                    wrap(
                        layer.previous_scroll.y + layer.velocity_y * fraction,
                        layer.wrap_y,
                    ),
                )
            } else {
                (layer.scroll_x, layer.scroll_y)
            };

            // The Bevy projection moves all tiles by camera_pos (1:1). The
            // parallax layer should only move by camera_pos * multiplier.
            // The correction is camera_pos * (1 - multiplier), which we
            // add back to each tile's field-space position.
            let correction_x = camera_x * (1.0 - layer.multiplier_x);
            // The Bevy projection offset for Y is `+camera_window.y`, so
            // raising `camera_y` shifts all rendered geometry UP on screen.
            // To cancel that shift by `(1 - multiplier_y)` and leave only
            // the desired parallax fraction, the tile must move DOWN on
            // screen by `camera_y * (1 - multiplier_y)`. In Bevy's
            // positive-up local Y, that is a negative shift. The X
            // correction is positive because the projection offset for X
            // is `-camera_window.x`, which has the opposite sign.
            let correction_y = -camera_y * (1.0 - layer.multiplier_y);

            // The scroll accumulator adds to the layer origin, which the
            // renderer subtracts from tile positions, so a positive scroll
            // moves the tiles left and up on screen. Convert from sub-pixel
            // units to pixels (16 units = 1 pixel). Bevy local Y points up,
            // so the upward shift adds in Y and the leftward shift subtracts in X.
            let scroll_px_x = scroll_x / 16.0;
            let scroll_px_y = scroll_y / 16.0;

            let mut offset_x = correction_x - scroll_px_x;
            let offset_y = correction_y + scroll_px_y;

            // A wrap area wider than the tiles leaves a gap without pixels
            // between the copies. The original view never reaches it, but a
            // wider view can, as in field `mtcrl_4` (640 px of tiles in a
            // 1024 px area). When the tiles can cover the visible view, the
            // layer stops where their edge would enter it. `parallax_init`
            // keeps no edges for a layer whose edge the original view shows.
            if let Some((min, max)) = layer.content_x {
                let width = max - min;
                let (visible_left, visible_right) = visible_x;
                if width < layer.area_width && width >= visible_right - visible_left {
                    let visible_center = (visible_left + visible_right) / 2.0;
                    let left = min + offset_x;
                    // The copy nearest to the view is the one the view shows.
                    let copy = ((visible_center - (left + width / 2.0)) / layer.area_width).round();
                    let left = left + copy * layer.area_width;
                    let right = left + width;
                    if left > visible_left {
                        offset_x -= left - visible_left;
                    } else if right < visible_right {
                        offset_x += visible_right - right;
                    }
                }
            }
            let offset = Vec2::new(offset_x, offset_y);

            if layer.last_offset == Some((offset, view_top_left)) {
                continue;
            }
            layer.last_offset = Some((offset, view_top_left));

            offsets.push(ParallaxLayerOffset {
                layer: FieldLayerType::Layer(array_index + 2),
                offset_x,
                offset_y,
                area_width: layer.area_width,
                area_height: layer.area_height,
                view_top_left,
            });
        }

        offsets
    }
}

/// Wraps a scroll accumulator into `[0, modulus)`; a zero modulus leaves it unchanged.
fn wrap(scroll: f32, modulus: f32) -> f32 {
    if modulus > 0.0 {
        scroll.rem_euclid(modulus)
    } else {
        scroll
    }
}

/// Computed parallax offset for a layer, produced by
/// [`FieldParallaxState::advance`].
struct ParallaxLayerOffset {
    /// The background layer these offsets apply to.
    layer: FieldLayerType,
    /// X offset to apply to each tile's field-space center.
    offset_x: f32,
    /// Y offset to apply to each tile's field-space center.
    offset_y: f32,
    /// Tile area width for wrapping.
    area_width: f32,
    /// Tile area height for wrapping.
    area_height: f32,
    /// Top-left corner of the original `320x224` view in field pixels, Y
    /// down; the wrap window is placed around this view.
    view_top_left: Vec2,
}

/// Initializes the parallax state resource from the field's map section data.
///
/// Runs during [`crate::FieldPhase::Load`] after background tile
/// creation. The resource stores layer 2 and 3 scroll configuration until the
/// next field load replaces it.
pub(crate) fn parallax_init(
    mut commands: Commands,
    field: Res<Field>,
    tiles: Query<&BackgroundTileInfo>,
) {
    // Index 0 is layer 2 and index 1 is layer 3.
    let layers = array::from_fn(|index| {
        let config = field.fld.parallax.get(index)?.as_ref()?;
        // Layer copies widen the wrap area; the scroll wrap keeps the area
        // of a single copy because the pattern repeats there.
        let copies = quirks::background::parallax_layer_copies(&field.fld.name, index + 2);
        let area_width = f32::from(config.width) * f32::from(copies);
        let area_height = f32::from(config.height) * f32::from(copies);
        // The original 320 px view, centered between the camera range edges,
        // shows layer X from `multiplier * center + scroll - 160` to
        // `multiplier * center + scroll + 160`; the scroll counts 16 units
        // per pixel. Tiles that leave part of that span uncovered show their
        // edge in the original, as the water of field `ujunon2` (tiles from
        // X -168 in a view that reaches X -312), so the edge stop does not
        // apply to them.
        let half_view = FIELD_LOGICAL_VIEWPORT_WIDTH / 2.0;
        let range = &field.fld.camera_range;
        let multiplier_x = f32::from(config.parallax_multiplier_x) / 256.0;
        let scroll_px_x = f32::from(config.initial_scroll_x) / 16.0;
        let first_center = f32::from(range.left) + half_view;
        let last_center = (f32::from(range.right) - half_view).max(first_center);
        let reached_left = multiplier_x * first_center + scroll_px_x - half_view;
        let reached_right = multiplier_x * last_center + scroll_px_x + half_view;
        let content_x = tiles
            .iter()
            .filter(|tile| tile.layer == FieldLayerType::Layer(index + 2))
            .fold(None, |extent: Option<(f32, f32)>, tile| {
                let (min, max) = extent.unwrap_or((tile.x, tile.x + tile.width));
                Some((min.min(tile.x), max.max(tile.x + tile.width)))
            })
            .filter(|(min, max)| *min <= reached_left && *max >= reached_right);
        debug!(
            "Parallax layer: area {}x{} px, scroll ({}, {}), multiplier ({}, {})",
            area_width,
            area_height,
            config.initial_scroll_x,
            config.initial_scroll_y,
            config.parallax_multiplier_x,
            config.parallax_multiplier_y,
        );
        // The map stores the area in field pixels; the scroll accumulators
        // count 16 units per pixel, so their modulus is `pixels * 16`.
        Some(ParallaxLayerState {
            area_width,
            area_height,
            scroll_x: f32::from(config.initial_scroll_x),
            scroll_y: f32::from(config.initial_scroll_y),
            previous_scroll: Vec2::new(
                f32::from(config.initial_scroll_x),
                f32::from(config.initial_scroll_y),
            ),
            interpolate: false,
            velocity_changed: false,
            wrap_x: f32::from(config.width) * 16.0,
            wrap_y: f32::from(config.height) * 16.0,
            multiplier_x,
            multiplier_y: f32::from(config.parallax_multiplier_y) / 256.0,
            velocity_x: 0.0,
            velocity_y: 0.0,
            content_x,
            last_offset: None,
        })
    });

    commands.insert_resource(FieldParallaxState { layers });
}

/// Applies incoming BGSCR scroll velocity messages to the parallax state.
///
/// Runs during the data-loaded startup pass and fixed VM-apply stage after
/// scroll messages are dispatched. The velocity stays latched in
/// [`FieldParallaxState`] until another message targets the same layer.
pub(crate) fn parallax_apply_scroll_velocity(
    mut messages: MessageReader<FieldScript<BackgroundCommand>>,
    mut parallax: ResMut<FieldParallaxState>,
) {
    for (layer, velocity_x, velocity_y) in
        messages
            .read()
            .filter_map(|FieldScript(command)| match command {
                BackgroundCommand::SetBackgroundScroll { layer, x, y } => {
                    Some((script_layer(layer), f32::from(*x), f32::from(*y)))
                }
                _ => None,
            })
    {
        parallax.set_velocity(layer, velocity_x, velocity_y);
    }
}

/// Advances the parallax scroll accumulators once per field tick.
///
/// Runs in [`crate::FieldApply`] after [`parallax_apply_scroll_velocity`]
/// while the field runs, so a velocity set by a script in this tick moves the
/// layer in the same tick.
pub(crate) fn parallax_tick(mut parallax: ResMut<FieldParallaxState>) {
    parallax.tick();
}

/// Shifts parallax tile positions each frame.
///
/// The Bevy projection offset already moves all background tiles 1:1 with
/// the camera. Parallax layers need to move at a fraction of that rate
/// (determined by the multiplier). To achieve this, the system computes the
/// difference between the unscaled camera movement and the desired fractional
/// movement, and shifts parallax tiles back by that difference.
///
/// For BGSCR auto-scroll, the scroll accumulator adds an independent offset
/// on top of the camera-relative correction, interpolated over the field
/// tick by the fixed overstep fraction.
pub(super) fn parallax_update(
    time: Res<Time<Fixed>>,
    mut parallax: ResMut<FieldParallaxState>,
    camera_window: Res<FieldCameraWindow>,
    tiles: Query<(&BackgroundTileInfo, &BackgroundTileDataRow)>,
    mut material_refresh: FieldBackgroundMaterialRefresh,
    mut images: ResMut<Assets<Image>>,
) {
    let camera_center = camera_window.effective_center();
    // The original view keeps its own center when a wider rendered view
    // clamps to the camera range differently; shake and the developer offset
    // move both views.
    let original_center =
        camera_center + camera_window.original - Vec2::new(camera_window.x, camera_window.y);
    let view_top_left = original_center
        - Vec2::new(FIELD_RENDER_VIEWPORT_WIDTH, FIELD_RENDER_VIEWPORT_HEIGHT) / 2.0;
    // The rendered center appears at the view's column 160, and the field
    // mask hides everything outside the field rectangle. That rectangle
    // always contains the original view, so a layer narrower than the
    // original view never stops, as in field `zcoal_3`: layer 3 holds a
    // 192 px wall in a 1024 px area and layers 0 and 1 cover only 192 px.
    let half_view = FIELD_RENDER_VIEWPORT_WIDTH / 2.0;
    let mask = camera_window.visible_field_rect(original_center);
    let visible_x = (
        (camera_center.x + camera_window.view.min.x - half_view).max(mask.min.x),
        (camera_center.x + camera_window.view.max.x - half_view).min(mask.max.x),
    );
    let offsets = parallax.advance(
        camera_center.x,
        camera_center.y,
        view_top_left,
        visible_x,
        time.overstep_fraction(),
    );
    let mut changed_tile_data_textures = Vec::<Handle<Image>>::new();

    for layer_offset in &offsets {
        for (tile, tile_data_row) in tiles.iter() {
            if tile.layer != layer_offset.layer {
                continue;
            }

            let Some(mut image) = images.get_mut(&tile_data_row.tile_data_texture) else {
                error!("Parallax update skipped because a background tile-data texture is missing");
                continue;
            };
            let field_rect = parallax_tile_field_rect(tile, layer_offset);
            if let Err(error) =
                write_field_background_tile_rect(&mut image, tile_data_row.row_index, &field_rect)
            {
                error!(
                    "Parallax update skipped because a background tile-data texture is invalid: {error}"
                );
                continue;
            }

            if !changed_tile_data_textures.contains(&tile_data_row.tile_data_texture) {
                changed_tile_data_textures.push(tile_data_row.tile_data_texture.clone());
                material_refresh.touch(&tile_data_row.material_handle);
            }
        }
    }
}

/// Returns a tile field rectangle shifted by the parallax offset and wrapped
/// into the area placed around the original view.
///
/// Each tile's top-left corner moves by a multiple of the area size until it
/// lies inside the wrap window. The window starts one tile before the
/// original `320x224` view; an area larger than the view plus a tile extends
/// the window by equal amounts on both sides, so a wider rendered view also
/// gets tiles. The rectangle center uses Bevy local Y up; the wrap works in
/// field Y down, where the view corner is given.
fn parallax_tile_field_rect(
    tile: &BackgroundTileInfo,
    layer_offset: &ParallaxLayerOffset,
) -> FieldBackgroundFieldRect {
    // tile.x/y are the top-left corner in field pixels, Y down; offset_y is in
    // Bevy local Y up, so it subtracts in field Y down.
    let mut left = tile.x + layer_offset.offset_x;
    let mut top = tile.y - layer_offset.offset_y;
    // An area of the view size plus a tile, as in field `hyou1` (352x256 for
    // the 320x224 view), covers exactly the original view. The original game
    // uses the same window: screen -32..320 by -32..224.
    if layer_offset.area_width > 0.0 {
        let extra =
            (layer_offset.area_width - FIELD_RENDER_VIEWPORT_WIDTH - tile.width).max(0.0) / 2.0;
        let start = layer_offset.view_top_left.x - tile.width - extra;
        left = start + (left - start).rem_euclid(layer_offset.area_width);
    }
    if layer_offset.area_height > 0.0 {
        let extra =
            (layer_offset.area_height - FIELD_RENDER_VIEWPORT_HEIGHT - tile.height).max(0.0) / 2.0;
        let start = layer_offset.view_top_left.y - tile.height - extra;
        top = start + (top - start).rem_euclid(layer_offset.area_height);
    }

    FieldBackgroundFieldRect {
        center_x: left + tile.width / 2.0,
        center_y: -(top + tile.height / 2.0),
        width: tile.width,
        height: tile.height,
    }
}
