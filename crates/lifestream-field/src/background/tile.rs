//! Background tile entity creation and depth updates.
//!
//! This module owns the Bevy entities that represent field background
//! tiles. Startup creates non-rendered metadata entities for layer 0, uploads
//! decoded texture pages for overlay tiles, assigns source rectangles to
//! tile-data textures, and reads palette, visibility, field-space rectangle,
//! and depth metadata from the loaded field and active field VM state. Runtime
//! systems update transforms and submitted depth rows when script state changes
//! a layer depth. Layer 0 rendering is handled by the base background module
//! because it renders at fixed transformed renderer depth.
//!
//! # Coordinate Space
//! - Field tile positions use field pixels with positive Y downward.
//! - Bevy local positions use positive Y upward under the fixed field camera.
//! - Tile `z_order` values are sprite-id depth selectors.
//!   [`crate::camera::FieldCamera`] converts them into normalized
//!   renderer depth and camera-depth placement.

use crate::background::script_layer;
use crate::vm::FieldScript;
use crate::{
    camera::{FieldCamera, FieldModelCamera},
    quirks, Field, FieldSceneEntity,
};

use super::{
    material::{
        append_field_background_tile_data, field_background_mesh,
        write_field_background_tile_depth, BackgroundColorOperation, BackgroundOutputOperation,
        BackgroundPaletteSource, FieldBackgroundFieldRect, FieldBackgroundMaterial,
        FieldBackgroundMaterialParams, FieldBackgroundMaterialRefresh, FieldBackgroundTextureRect,
        FieldBackgroundTileDataParams, FIELD_BACKGROUND_TILE_DATA_ROWS_PER_TILE,
    },
    palette::FieldBackgroundPaletteTexture,
    texture::{
        pack_background_direct_pixel, pack_background_transparent_pixel, DecodedBackgroundTextures,
    },
    vertical_adjustment::FieldBackgroundVerticalAdjustment,
    FieldLayerType,
};

pub(crate) use super::texture::{BackgroundTexture, BackgroundTexturePixels};

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    ecs::message::MessageReader,
    image::{ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    mesh::MeshTag,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use lifestream_formats::fld::{Layer, TileBlendMode};
use lifestream_vm_field::BackgroundCommand;
use log::{error, warn};
use std::{cmp::Reverse, collections::HashMap};

/// Camera-depth span reserved for same-depth tile draw-order placement offsets.
///
/// Adjacent sprite-depth probe values differ by four camera-depth units before
/// projection, so this span keeps same-depth tie breaking below a sprite-depth
/// step.
const FIELD_BACKGROUND_TILE_ORDER_DEPTH_SPAN: f32 = 4.0;

/// Ranks layer 1 tiles that share a position with another tile.
///
/// The original draws layer 1 tiles by texture page, then palette row, then
/// tile index, with a less-or-equal depth test. Of two tiles at the same spot
/// and depth, the one drawn later is on top: the later palette row on a page
/// (field `mtnvl2`, the bridge tiles of palettes 8 and 10), and any tile of a
/// later page (field `rcktin6`, the page 15 steam over the page 1 cutout).
/// Raw depths that differ by a few units, such as the page 15 glow at
/// `9995699` over the page 1 tiles at `9995700` in field `mtcrl_8`, also lose
/// their order in the projected depth. A batched draw has no stable order, so
/// each group sorts by raw depth from far to near, then in draw order, and each
/// later tile gets a higher rank; the caller moves ranked tiles a few float
/// steps nearer. Unshared tiles rank 0.
fn layer1_tie_ranks(layer: &Layer) -> Vec<u32> {
    let mut groups: HashMap<(i16, i16), Vec<(Reverse<u32>, u16, u16, usize)>> = HashMap::new();
    for (index, tile) in layer.tiles.iter().enumerate() {
        let page = if tile.alternate_texture_page {
            tile.texture_index2
        } else {
            tile.texture_index
        };
        groups
            .entry((tile.position_x, tile.position_y))
            .or_default()
            .push((
                Reverse(tile.runtime_z_depth_1),
                page,
                tile.active_palette_index,
                index,
            ));
    }
    let mut ranks = vec![0; layer.tiles.len()];
    for mut members in groups.into_values().filter(|members| members.len() > 1) {
        members.sort_unstable();
        for (rank, (_, _, _, index)) in members.into_iter().enumerate() {
            if let Some(slot) = ranks.get_mut(index) {
                *slot = rank as u32;
            }
        }
    }
    ranks
}

/// Returns the fixed tile source dimensions for a background layer.
///
/// Base and first overlay tiles use `0x10` texture pixels.
/// Parallax layers use `0x20` texture pixels.
fn tile_source_dimensions(layer_index: usize) -> (u32, u32) {
    if layer_index < 2 {
        (16, 16)
    } else {
        (32, 32)
    }
}

/// Image asset handle for a decoded field background texture page.
#[derive(Debug)]
struct BackgroundTexturePage {
    /// Image asset handle for the uploaded texture page.
    image_handle: Handle<Image>,
}

/// A tile visibility rule derived from field background-state metadata.
#[derive(Debug)]
pub enum BackgroundTileVisibility {
    /// The tile is always visible and is not controlled by background-state bits.
    Always,
    /// The tile is visible when the selected background-state byte contains a matching bit.
    Conditional {
        /// Background-state byte index used by this tile's visibility rule.
        register_index: usize,
        /// Bit mask tested against the selected background-state byte.
        bitmask: u8,
    },
}

/// Runtime visibility state for an overlay background tile.
///
/// The component stores latches that can change after an overlay tile is
/// spawned. Static geometry and depth metadata live in [`BackgroundTileInfo`].
/// Rendering stores each tile's field rectangle, texture-page source rectangle,
/// color selectors, and submitted renderer depth in the material tile-data
/// texture. [`bevy::mesh::MeshTag`] selects the tile row for each instanced
/// entity, and [`BackgroundTileDataRow`] stores the matching CPU-side row
/// coordinates for runtime updates. The static visibility rule from field data
/// stays separate from the runtime-computed visibility so debug overrides can
/// hide a tile layer without losing the computed state.
#[derive(Component, Debug)]
pub struct BackgroundTileState {
    /// Rule that determines whether the tile should be visible.
    pub visibility: BackgroundTileVisibility,
    /// Runtime visibility derived from the tile rule and the latest background-state byte.
    pub true_visibility: Visibility,
    /// Debug-only override that forces the tile hidden without touching the computed state.
    pub force_invisible: bool,
    /// Movie-composition override that hides background tiles while field movie playback is active.
    pub movie_invisible: bool,
}

/// Debug metadata for a background tile.
///
/// The component is attached to rendered overlay tile entities and to
/// non-rendered layer 0 metadata entities. Debug overlays consume it during
/// render-frame updates. The accompanying [`Visibility`] component is
/// authoritative for whether the tile currently contributes visible background
/// content.
#[cfg_attr(not(feature = "dev-tools"), allow(dead_code))]
#[derive(Component, Debug)]
pub(crate) struct BackgroundTileInfo {
    /// Draw order within the source background layer.
    pub(crate) draw_order: usize,
    /// Sprite-id depth selector from the field background tile data.
    pub(crate) z_order: u16,
    /// Serialized transformed renderer-depth slot.
    pub(crate) raw_z_depth: u32,
    /// X position of the tile's top-left corner in field pixels with positive right.
    pub(crate) x: f32,
    /// Y position of the tile's top-left corner in field pixels with positive downward.
    pub(crate) y: f32,
    /// Width of the tile rectangle in field pixels.
    pub(crate) width: f32,
    /// Height of the tile rectangle in field pixels.
    pub(crate) height: f32,
    /// Background layer that owns the tile.
    pub(crate) layer: FieldLayerType,
}

/// Runtime tile-data row selected by a background tile entity.
#[derive(Component, Debug)]
pub(super) struct BackgroundTileDataRow {
    /// Material asset touched after the tile-data image changes.
    pub(super) material_handle: Handle<FieldBackgroundMaterial>,
    /// Tile-data image that stores this tile's shader rows.
    pub(super) tile_data_texture: Handle<Image>,
    /// Tile-data texture row selected through [`bevy::mesh::MeshTag`].
    pub(super) row_index: usize,
}

/// Source pixels used to stamp a visible overlay tile into the base image.
///
/// Only layer 1 cutout tiles receive this component. [`super::base`] consumes
/// it during base-image recomposition when visibility changes.
#[derive(Component, Debug)]
pub(crate) struct BackgroundStampSource {
    /// Draw order within layer 1.
    pub(crate) draw_order: usize,
    /// X position of the tile in field pixels with positive right.
    pub(crate) x: i16,
    /// Y position of the tile in field pixels with positive downward.
    pub(crate) y: i16,
    /// Active palette texture row used when source pixels are paletted.
    pub(crate) palette_row: u8,
    /// Decoded source window in texture pixels.
    pub(crate) texture: BackgroundTexture,
}

/// Render path selected for a background tile.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum BackgroundTileRenderMode {
    /// Cutout tile that discards transparent source texels in the background shader.
    Cutout,
    /// Additive tile that draws in the transparent phase.
    Additive,
    /// Alpha-blended tile that draws in the transparent phase.
    Blend,
    /// Subtractive tile that draws in the transparent phase.
    ///
    /// The target color loses the full source color, as blend selector 2
    /// does on the PlayStation. The PC executable draws these tiles
    /// additively, which brightens the shadow masks of field `kuro_7`.
    Subtractive,
}

/// Returns the Bevy alpha mode for a background render path.
fn render_alpha_mode(render_mode: &BackgroundTileRenderMode) -> AlphaMode {
    match render_mode {
        BackgroundTileRenderMode::Additive | BackgroundTileRenderMode::Subtractive => {
            AlphaMode::Add
        }
        BackgroundTileRenderMode::Blend => AlphaMode::Blend,
        BackgroundTileRenderMode::Cutout => AlphaMode::Mask(0.5),
    }
}

/// Pending overlay render group with compatible texture and render state.
#[derive(Debug)]
struct BackgroundOverlayRenderGroup {
    /// Texture page index from the loaded field background texture list.
    texture_index: usize,
    /// Render path selected from primary or alternate-page tile state.
    render_mode: BackgroundTileRenderMode,
    /// Source texture asset used by every tile in this group.
    source_texture: Handle<Image>,
    /// Tile-data texture bytes for tiles in this group.
    tile_data: Vec<u8>,
    /// Tiles that share this render group state.
    tiles: Vec<PendingBackgroundTile>,
}

/// Pending overlay tile data collected before render assets are finalized.
#[derive(Debug)]
struct PendingBackgroundTile {
    /// Debug metadata component to spawn.
    background_tile_info: BackgroundTileInfo,
    /// Runtime visibility-state component to spawn.
    background_tile_state: BackgroundTileState,
    /// Optional CPU stamp source for base-layer recomposition.
    stamp_source: Option<BackgroundStampSource>,
    /// Optional field-specific layer 1 vertical adjustment state.
    vertical_adjustment: Option<FieldBackgroundVerticalAdjustment>,
    /// Transform used for Bevy depth placement.
    transform: Transform,
    /// Tile-data texture row selected through [`bevy::mesh::MeshTag`].
    tile_data_index: usize,
}

/// Returns the background shader color operation for an alternate-page blend selector.
fn background_blend_operation(blend_mode: &TileBlendMode) -> BackgroundColorOperation {
    match blend_mode {
        TileBlendMode::AddQuarter => BackgroundColorOperation::Quarter,
        _ => BackgroundColorOperation::Unchanged,
    }
}

/// Returns the render path selected by primary or alternate-page tile state.
fn background_render_mode_for_tile(
    use_alternate_texture_page: bool,
    blend_mode: &TileBlendMode,
    tile_index: usize,
) -> BackgroundTileRenderMode {
    if !use_alternate_texture_page {
        return BackgroundTileRenderMode::Cutout;
    }

    match blend_mode {
        TileBlendMode::Blend => BackgroundTileRenderMode::Blend,
        TileBlendMode::Subtract => BackgroundTileRenderMode::Subtractive,
        TileBlendMode::Add | TileBlendMode::AddQuarter => BackgroundTileRenderMode::Additive,
        TileBlendMode::None
        | TileBlendMode::Unknown34
        | TileBlendMode::Unknown60
        | TileBlendMode::Unknown349 => {
            warn!(
                "Background tile {} uses unsupported alternate-page blend selector {:?}",
                tile_index, blend_mode
            );
            BackgroundTileRenderMode::Blend
        }
    }
}

/// Returns the alpha multiplier for background shader output.
fn background_alpha_multiplier(render_mode: &BackgroundTileRenderMode) -> f32 {
    match render_mode {
        BackgroundTileRenderMode::Additive
        | BackgroundTileRenderMode::Subtractive
        | BackgroundTileRenderMode::Cutout => 1.0,
        BackgroundTileRenderMode::Blend => 0.5,
    }
}

/// Returns the background shader alpha output operation.
fn background_output_operation(
    render_mode: &BackgroundTileRenderMode,
) -> BackgroundOutputOperation {
    match render_mode {
        BackgroundTileRenderMode::Cutout => BackgroundOutputOperation::Cutout,
        BackgroundTileRenderMode::Additive | BackgroundTileRenderMode::Subtractive => {
            BackgroundOutputOperation::Additive
        }
        BackgroundTileRenderMode::Blend => BackgroundOutputOperation::Blend,
    }
}

/// Returns an overlay render group index for matching texture and render mode.
fn overlay_render_group_index(
    groups: &mut Vec<BackgroundOverlayRenderGroup>,
    texture_index: usize,
    source_texture: &Handle<Image>,
    render_mode: &BackgroundTileRenderMode,
) -> usize {
    for (index, group) in groups.iter().enumerate() {
        if group.texture_index == texture_index && group.render_mode == *render_mode {
            return index;
        }
    }

    groups.push(BackgroundOverlayRenderGroup {
        texture_index,
        render_mode: *render_mode,
        source_texture: source_texture.clone(),
        tile_data: Vec::new(),
        tiles: Vec::new(),
    });

    groups.len() - 1
}

/// Creates the field's overlay background tiles.
///
/// Runs during [`crate::FieldPhase::Load`] after the field camera
/// and active palette texture exist. Every overlay tile is rendered as its own
/// entity so it can participate in Bevy's ordinary depth ordering with 3D
/// objects. Texture pages are uploaded once per field, and overlay entities
/// share mesh and material assets by texture page and alpha mode. The field
/// tile rectangle and texture-page source rectangle are stored in tile-data
/// textures so the shader can rebuild the correct 2D tile shape and load exact
/// source texels without perspective seams.
pub(super) fn background_create_tiles(
    mut commands: Commands,
    field: Res<Field>,
    field_camera: Res<FieldCamera>,
    palette_texture: Res<FieldBackgroundPaletteTexture>,
    textures: Res<DecodedBackgroundTextures>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut background_materials: ResMut<Assets<FieldBackgroundMaterial>>,
    field_camera_entity: Query<Entity, With<FieldModelCamera>>,
) -> Result {
    let texture_pages = upload_background_texture_pages(&textures.pages, &mut images);
    let mut overlay_groups = Vec::<BackgroundOverlayRenderGroup>::new();

    let field_camera_entity_id = field_camera_entity.single()?;

    for (layer_index, layer) in field.fld.layers.iter().enumerate() {
        let Some(layer) = layer else {
            continue;
        };

        if layer_index == 0 {
            spawn_layer0_tile_info_entities(
                &mut commands,
                field_camera_entity_id,
                field.fld.name.as_str(),
                layer,
            );
            continue;
        }
        let layer_type = FieldLayerType::Layer(layer_index);

        let (tile_width, tile_height) = tile_source_dimensions(layer_index);
        let num_tiles = layer.tiles.len() as f32;
        let palette_count = field.fld.palette.len();
        let tie_ranks = if layer_index == 1 {
            layer1_tie_ranks(layer)
        } else {
            Vec::new()
        };

        // Copies of a parallax layer repeat its tiles one area apart.
        let copies =
            quirks::background::parallax_layer_copies(field.fld.name.as_str(), layer_index);
        let area = layer_index
            .checked_sub(2)
            .and_then(|index| field.fld.parallax.get(index))
            .and_then(|config| config.as_ref())
            .map_or(Vec2::ZERO, |config| {
                Vec2::new(f32::from(config.width), f32::from(config.height))
            });
        // Screen-fixed layers add copies at fixed offsets instead.
        let copy_shifts = (0..copies)
            .flat_map(|row| {
                (0..copies).map(move |column| area * Vec2::new(f32::from(column), f32::from(row)))
            })
            .chain(
                quirks::background::screen_layer_copy_offsets(field.fld.name.as_str(), layer_index)
                    .iter()
                    .copied(),
            );
        let tiles = copy_shifts.flat_map(|copy_shift| {
            layer
                .tiles
                .iter()
                .enumerate()
                .map(move |(k, tile)| (k, tile, copy_shift))
        });
        for (k, tile, copy_shift) in tiles {
            if layer_type == FieldLayerType::Layer(1)
                && quirks::background::layer1_tile_is_offscreen_hidden(
                    field.fld.name.as_str(),
                    tile.active_palette_index,
                    palette_count,
                )
            {
                continue;
            }

            let use_alternate_texture_page = tile.alternate_texture_page;
            let (texture_index, texture_x, texture_y) = if use_alternate_texture_page {
                (
                    tile.texture_index2 as usize,
                    tile.source_x2 as u32,
                    tile.source_y2 as u32,
                )
            } else {
                (
                    tile.texture_index as usize,
                    tile.source_x as u32,
                    tile.source_y as u32,
                )
            };

            // Find the texture for this tile.
            let Some(tile_texture_maybe) = textures.pages.get(texture_index) else {
                error!(
                    "Tile {} referred to invalid texture index {}",
                    k, texture_index
                );
                continue;
            };
            let Some(tile_texture) = tile_texture_maybe.as_ref() else {
                error!("Tile {} referred to empty texture {}", k, texture_index);
                continue;
            };
            let Some(texture_page_maybe) = texture_pages.get(texture_index) else {
                error!(
                    "Tile {} referred to missing texture page {}",
                    k, texture_index
                );
                continue;
            };
            let Some(texture_page) = texture_page_maybe.as_ref() else {
                error!(
                    "Tile {} referred to unavailable texture page {}",
                    k, texture_index
                );
                continue;
            };

            if let Err(error) =
                tile_texture.validate_subtexture(texture_x, texture_y, tile_width, tile_height)
            {
                error!("Failed to validate source window for tile {}: {}", k, error);
                continue;
            }

            let color_operation = if use_alternate_texture_page {
                background_blend_operation(&tile.blend_mode)
            } else {
                BackgroundColorOperation::Unchanged
            };
            let render_mode =
                background_render_mode_for_tile(use_alternate_texture_page, &tile.blend_mode, k);

            let palette_row = tile.active_palette_index as u8;

            // Set up conditional tile visibility
            let tile_visibility = match tile.visibility() {
                None => BackgroundTileVisibility::Always,
                Some(visibility) => BackgroundTileVisibility::Conditional {
                    register_index: usize::from(visibility.register),
                    bitmask: visibility.bitmask,
                },
            };
            // Runtime background-state bytes are applied after tile creation.
            // Conditional tiles start hidden until their first state update.
            let visibility = match &tile_visibility {
                BackgroundTileVisibility::Always => Visibility::Visible,
                BackgroundTileVisibility::Conditional { .. } => Visibility::Hidden,
            };
            let true_visibility = visibility;

            let field_center_x = tile.position_x as f32 + copy_shift.x + tile_width as f32 / 2.0;
            let field_center_y =
                -(tile.position_y as f32 + copy_shift.y + tile_height as f32 / 2.0);

            // Layer 1 stores a transformed renderer-depth slot. The background
            // quirks operate in that space, and the submitted tile vertex
            // compares against field-model depth after the model projection.
            let (tile_plane_depth, renderer_z_depth) = if layer_type == FieldLayerType::Layer(1) {
                let z_depth =
                    quirks::background::layer1_renderer_depth_from_raw(tile.runtime_z_depth_1);
                let z_depth = quirks::background::process_layer1_field_renderer_depth(
                    field.fld.name.as_str(),
                    z_depth,
                    tile.z_order,
                    tile.alternate_texture_page,
                );
                let z_depth = quirks::background::process_layer1_renderer_depth(z_depth);
                let z_depth = quirks::background::process_layer1_field_post_loop_renderer_depth(
                    field.fld.name.as_str(),
                    k,
                    tile.z_order,
                    z_depth,
                );
                // Later-ranked twins come four float steps nearer per rank. The
                // shader uses `1 - z`, so the steps are taken where the float
                // spacing is coarser: on `z` when `z >= 0.5`, otherwise on
                // `1 - z`. Both subtractions from 1 are then exact for values in
                // [0.5, 1], and the order survives.
                let rank = tie_ranks.get(k).copied().unwrap_or(0);
                let z_depth = if rank == 0 || z_depth <= 0.0 {
                    z_depth
                } else if z_depth >= 0.5 {
                    f32::from_bits(z_depth.to_bits().saturating_sub(4 * rank))
                } else {
                    let reverse =
                        f32::from_bits((1.0 - z_depth).to_bits().saturating_add(4 * rank));
                    (1.0 - reverse).max(0.0)
                };
                (
                    field_camera.compute_perspective_camera_depth_from_z_depth(z_depth),
                    z_depth,
                )
            } else {
                let z_depth = field_camera.compute_tile_z_depth(tile.z_order);
                (
                    field_camera.compute_tile_camera_depth_from_z_depth(z_depth),
                    z_depth,
                )
            };

            let palette_source = match &tile_texture.pixels {
                BackgroundTexturePixels::Paletted(_) => {
                    BackgroundPaletteSource::ActiveRow { palette_row }
                }
                BackgroundTexturePixels::RawRGBA(_) => BackgroundPaletteSource::TaggedHybrid,
            };
            let source_rect = FieldBackgroundTextureRect {
                x: texture_x,
                y: texture_y,
                width: tile_width,
                height: tile_height,
            };
            let field_rect = FieldBackgroundFieldRect {
                center_x: field_center_x,
                center_y: field_center_y,
                width: tile_width as f32,
                height: tile_height as f32,
            };
            let group_index = overlay_render_group_index(
                &mut overlay_groups,
                texture_index,
                &texture_page.image_handle,
                &render_mode,
            );
            let tile_data_index = overlay_groups[group_index].tiles.len();
            append_field_background_tile_data(
                &mut overlay_groups[group_index].tile_data,
                FieldBackgroundTileDataParams {
                    field_rect,
                    source_rect,
                    color_operation,
                    alpha_multiplier: background_alpha_multiplier(&render_mode),
                    output_operation: background_output_operation(&render_mode),
                    palette_source,
                    submitted_renderer_depth: renderer_z_depth,
                },
            );
            let stamp_source = if layer_type == FieldLayerType::Layer(1)
                && render_mode == BackgroundTileRenderMode::Cutout
            {
                let tile_subtexture = match tile_texture.get_subtexture(
                    texture_x,
                    texture_y,
                    tile_width,
                    tile_height,
                ) {
                    Ok(tile_subtexture) => tile_subtexture,
                    Err(error) => {
                        error!(
                            "Failed to get source window for stamp tile {}: {}",
                            k, error
                        );
                        continue;
                    }
                };
                Some(BackgroundStampSource {
                    draw_order: k,
                    x: tile.position_x,
                    y: tile.position_y,
                    palette_row,
                    texture: tile_subtexture,
                })
            } else {
                None
            };

            let background_tile_info = BackgroundTileInfo {
                draw_order: k,
                z_order: tile.z_order,
                raw_z_depth: tile.runtime_z_depth_1,
                x: tile.position_x as f32 + copy_shift.x,
                y: tile.position_y as f32 + copy_shift.y,
                width: tile_width as f32,
                height: tile_height as f32,
                layer: layer_type,
            };
            let background_tile_state = BackgroundTileState {
                visibility: tile_visibility,
                true_visibility,
                force_invisible: false,
                movie_invisible: false,
            };
            let vertical_adjustment = if layer_index == 1 {
                Some(FieldBackgroundVerticalAdjustment {
                    layer_index,
                    center_x: field_center_x,
                    center_y: field_center_y,
                    width: tile_width as f32,
                    height: tile_height as f32,
                    applied_adjustment: 0.0,
                })
            } else {
                None
            };

            // The transform contributes the placement plane used for `x/y`
            // projection. The shader writes unoffset submitted renderer depth
            // into the depth buffer. The placement offset remains small
            // relative to sprite-id depth values and keeps equal-depth tile
            // planes distinct for fields such as "jail3".
            let effective_depth =
                tile_plane_depth + (k as f32) / num_tiles * FIELD_BACKGROUND_TILE_ORDER_DEPTH_SPAN;
            let mesh_position = field_camera.scale_2d_point_at_camera_depth(
                field_center_x,
                field_center_y,
                effective_depth,
            );
            overlay_groups[group_index]
                .tiles
                .push(PendingBackgroundTile {
                    background_tile_info,
                    background_tile_state,
                    stamp_source,
                    vertical_adjustment,
                    transform: Transform::from_translation(mesh_position),
                    tile_data_index,
                });
        }
    }

    let overlay_mesh = meshes.add(field_background_mesh());

    spawn_overlay_render_groups(
        &mut commands,
        field_camera_entity_id,
        overlay_groups,
        &palette_texture.image_handle,
        field_camera.current_position.zoom,
        overlay_mesh,
        &mut images,
        &mut background_materials,
    );

    Ok(())
}

/// Spawns non-rendered debug metadata for visible layer 0 tiles.
fn spawn_layer0_tile_info_entities(
    commands: &mut Commands,
    field_camera_entity_id: Entity,
    field_name: &str,
    layer: &Layer,
) {
    let (tile_width, tile_height) = tile_source_dimensions(0);

    for (draw_order, tile) in layer.tiles.iter().enumerate() {
        if quirks::background::layer0_tile_is_offscreen_hidden(field_name, draw_order) {
            continue;
        }

        let tile_entity_id = commands
            .spawn((
                FieldSceneEntity::new(),
                BackgroundTileInfo {
                    draw_order,
                    z_order: tile.z_order,
                    raw_z_depth: tile.runtime_z_depth_1,
                    x: f32::from(tile.position_x),
                    y: f32::from(tile.position_y),
                    width: tile_width as f32,
                    height: tile_height as f32,
                    layer: FieldLayerType::Background,
                },
                Visibility::Visible,
            ))
            .id();
        commands
            .entity(field_camera_entity_id)
            .add_child(tile_entity_id);
    }
}

/// Spawns collected overlay tiles after compatible render assets are available.
fn spawn_overlay_render_groups(
    commands: &mut Commands,
    field_camera_entity_id: Entity,
    overlay_groups: Vec<BackgroundOverlayRenderGroup>,
    palette_texture: &Handle<Image>,
    zoom: f32,
    overlay_mesh: Handle<Mesh>,
    images: &mut Assets<Image>,
    background_materials: &mut Assets<FieldBackgroundMaterial>,
) {
    for group in overlay_groups {
        if group.tiles.is_empty() {
            continue;
        }

        let tile_count = match u32::try_from(group.tiles.len()) {
            Ok(tile_count) => tile_count,
            Err(error) => {
                error!(
                    "Background overlay group skipped because tile count is too large: {}",
                    error
                );
                continue;
            }
        };
        let tile_data_texture = images.add(Image::new(
            Extent3d {
                width: FIELD_BACKGROUND_TILE_DATA_ROWS_PER_TILE as u32,
                height: tile_count,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            group.tile_data,
            TextureFormat::Rgba32Float,
            RenderAssetUsages::all(),
        ));
        let material_handle = background_materials.add(FieldBackgroundMaterial::new(
            FieldBackgroundMaterialParams {
                source_texture: group.source_texture,
                palette_texture: palette_texture.clone(),
                tile_data_texture: tile_data_texture.clone(),
                zoom,
                tile_count,
                alpha_mode: render_alpha_mode(&group.render_mode),
                subtractive: group.render_mode == BackgroundTileRenderMode::Subtractive,
            },
        ));

        for tile in group.tiles {
            let tile_data_index = match u32::try_from(tile.tile_data_index) {
                Ok(tile_data_index) => tile_data_index,
                Err(error) => {
                    error!(
                        "Background tile skipped because its tile-data index is too large: {}",
                        error
                    );
                    continue;
                }
            };
            let visibility = tile.background_tile_state.true_visibility;
            let tile_entity_id = commands
                .spawn((
                    tile.background_tile_info,
                    tile.background_tile_state,
                    BackgroundTileDataRow {
                        material_handle: material_handle.clone(),
                        tile_data_texture: tile_data_texture.clone(),
                        row_index: tile.tile_data_index,
                    },
                    Mesh3d(overlay_mesh.clone()),
                    MeshMaterial3d(material_handle.clone()),
                    MeshTag::new(tile_data_index),
                    NoFrustumCulling,
                    tile.transform,
                    visibility,
                ))
                .id();
            if let Some(stamp_source) = tile.stamp_source {
                commands.entity(tile_entity_id).insert(stamp_source);
            }
            if let Some(vertical_adjustment) = tile.vertical_adjustment {
                commands.entity(tile_entity_id).insert(vertical_adjustment);
            }
            // Parent tiles directly to the fixed field camera so scripted
            // camera pose changes move the entire background with the same
            // local-space relationship that the shader expects.
            commands
                .entity(field_camera_entity_id)
                .add_child(tile_entity_id);
        }
    }
}

/// Uploads each decoded background texture page once for overlay tile sampling.
fn upload_background_texture_pages(
    textures: &[Option<BackgroundTexture>],
    images: &mut Assets<Image>,
) -> Vec<Option<BackgroundTexturePage>> {
    textures
        .iter()
        .enumerate()
        .map(|(texture_index, maybe_texture)| {
            let texture = maybe_texture.as_ref()?;
            if texture.width == 0 || texture.height == 0 {
                error!(
                    "Background texture page {} has invalid size {}x{}",
                    texture_index, texture.width, texture.height
                );
                return None;
            }

            let (pixels, format) = match &texture.pixels {
                BackgroundTexturePixels::Paletted(pixels) => {
                    (pixels.clone(), TextureFormat::R8Uint)
                }
                BackgroundTexturePixels::RawRGBA(pixels) => {
                    (direct_page_hybrid_pixels(pixels), TextureFormat::Rgba8Uint)
                }
            };
            let mut image = Image::new(
                Extent3d {
                    width: texture.width,
                    height: texture.height,
                    depth_or_array_layers: 1,
                },
                TextureDimension::D2,
                pixels,
                format,
                RenderAssetUsages::all(),
            );
            // Field backgrounds rely on exact source texels, not filtered page samples.
            image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                mag_filter: ImageFilterMode::Nearest,
                min_filter: ImageFilterMode::Nearest,
                ..default()
            });

            Some(BackgroundTexturePage {
                image_handle: images.add(image),
            })
        })
        .collect::<Vec<Option<BackgroundTexturePage>>>()
}

/// Converts a direct-color page to tagged hybrid pixels for background sampling.
fn direct_page_hybrid_pixels(pixels: &[u8]) -> Vec<u8> {
    let mut hybrid_pixels = Vec::<u8>::with_capacity(pixels.len());
    for rgba in pixels.chunks_exact(4) {
        if rgba[3] < 128 {
            hybrid_pixels.extend_from_slice(&pack_background_transparent_pixel());
            continue;
        }
        hybrid_pixels.extend_from_slice(&pack_background_direct_pixel(rgba[0], rgba[1], rgba[2]));
    }

    hybrid_pixels
}

/// Applies BGPDH depth changes to background tile transforms and shader depth rows.
///
/// Runs during the data-loaded startup pass and fixed VM-apply stage after
/// layer-depth messages are dispatched. Recomputes the normalized renderer
/// depth and camera-depth plane for every tile in the target layer.
pub(super) fn background_apply_layer_depth(
    mut messages: MessageReader<FieldScript<BackgroundCommand>>,
    field_camera: Res<FieldCamera>,
    mut images: ResMut<Assets<Image>>,
    mut material_refresh: FieldBackgroundMaterialRefresh,
    mut tiles: Query<(&BackgroundTileInfo, &BackgroundTileDataRow, &mut Transform)>,
) {
    for (layer, z) in messages
        .read()
        .filter_map(|FieldScript(command)| match command {
            BackgroundCommand::SetBackgroundLayerZ { layer, z } => Some((script_layer(layer), *z)),
            _ => None,
        })
    {
        let target_layer = layer;

        // Treat the i16 depth value as a sprite ID for renderer-depth computation.
        // Negative values clamp to 0 via the u16 conversion.
        let sprite_id = if z < 0 { 0u16 } else { z as u16 };
        // Count tiles in the layer so tile-index offsets match creation.
        let tile_count = tiles
            .iter()
            .filter(|(tile, _, _)| tile.layer == target_layer)
            .count();
        let num_tiles = if tile_count > 0 {
            tile_count as f32
        } else {
            1.0
        };
        let renderer_z_depth = field_camera.compute_tile_z_depth(sprite_id);

        for (tile, tile_data_row, mut transform) in tiles.iter_mut() {
            if tile.layer != target_layer {
                continue;
            }

            let center_x = tile.x + tile.width / 2.0;
            let center_y = -(tile.y + tile.height / 2.0);

            let camera_depth =
                field_camera.compute_tile_camera_depth_from_z_depth(renderer_z_depth);
            let effective_depth = camera_depth
                + (tile.draw_order as f32) / num_tiles * FIELD_BACKGROUND_TILE_ORDER_DEPTH_SPAN;
            transform.translation =
                field_camera.scale_2d_point_at_camera_depth(center_x, center_y, effective_depth);

            let Some(mut image) = images.get_mut(&tile_data_row.tile_data_texture) else {
                error!(
                    "Layer-depth update skipped because the background tile-data image is unavailable"
                );
                continue;
            };
            if let Err(error) = write_field_background_tile_depth(
                &mut image,
                tile_data_row.row_index,
                renderer_z_depth,
            ) {
                error!("Layer-depth update failed for background tile data: {error}");
                continue;
            }
            material_refresh.touch(&tile_data_row.material_handle);
        }
    }
}
