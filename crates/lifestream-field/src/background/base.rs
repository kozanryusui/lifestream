//! Base background layer composition and runtime updates.
//!
//! This module owns the renderer path for layer 0. The layer is composed into
//! a tagged hybrid image on the CPU during field loading, then rendered as a
//! Bevy mesh at a fixed background depth. The background shader resolves paletted
//! pixels through the active palette texture and emits direct-color pixels as
//! stored RGB. Overlay layers stay in [`super::tile`] because they can be
//! hidden, blended, scrolled, and moved across depth planes independently.
//!
//! Visible layer 1 cutout tiles are stamped into the composed base image to
//! cover sub-pixel gaps between overlay meshes and their backing pixels. Layers
//! 2 and 3 can parallax-scroll, so they are not stamped into the static base
//! image.
//!
//! # Coordinate Space
//! - Tile positions use field pixels with positive Y downward.
//! - The composed image covers the layer 0 field rectangle in texture pixels.
//! - The mesh rectangle uses Bevy local positive Y upward under the field
//!   camera.
//! - The base layer uses transformed renderer depth `0.9997`, matching the
//!   fixed layer 0 submission plane.

use crate::{
    background::{
        compose::{
            compose_base_background, recompose_base_background_regions, BaseBackgroundBounds,
            BaseBackgroundImage, ImageRegion,
        },
        material::{
            field_background_mesh, field_background_tile_data, BackgroundColorOperation,
            BackgroundOutputOperation, BackgroundPaletteSource, FieldBackgroundFieldRect,
            FieldBackgroundMaterial, FieldBackgroundMaterialParams, FieldBackgroundMaterialRefresh,
            FieldBackgroundTextureRect, FieldBackgroundTileDataParams,
            FIELD_BACKGROUND_TILE_DATA_ROWS_PER_TILE,
        },
        palette::FieldBackgroundPaletteTexture,
        texture::DecodedBackgroundTextures,
        tile::{BackgroundStampSource, BackgroundTileDataRow, BackgroundTileInfo},
        vertical_adjustment::FieldBackgroundVerticalAdjustment,
        FieldLayerType,
    },
    camera::{FieldCamera, FieldModelCamera},
    Field,
};

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    ecs::message::MessageReader,
    image::{ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    mesh::MeshTag,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use log::error;

/// Transformed renderer depth used by layer 0 background tiles.
///
/// Layer 0 submits literal depth `0x3f7fec57`, which is approximately
/// `0.9997` in normalized transformed renderer-depth space.
const BASE_BACKGROUND_RENDERER_DEPTH: f32 = 0.9997;

/// Runtime entity state for the composed base background layer.
#[derive(Component, Debug)]
pub(super) struct BaseBackground {
    /// Debug-only override that forces the base layer hidden.
    force_invisible: bool,
    /// Movie-composition override that hides the base layer while field movie playback is active.
    movie_invisible: bool,
    /// Field-space rectangle covered by the base image in field pixels.
    bounds: BaseBackgroundBounds,
    /// Original layer 0 hybrid pixels before overlay stamping.
    original_pixels: Vec<u8>,
    /// Image asset handle for the composed layer 0 hybrid texture.
    image_handle: Handle<Image>,
    /// Material asset handle for the composed layer 0 hybrid surface.
    material_handle: Handle<FieldBackgroundMaterial>,
}

impl BaseBackground {
    /// Toggles the debug-only visibility override.
    pub(super) fn toggle_force_invisible(&mut self) {
        self.force_invisible = !self.force_invisible;
    }

    /// Sets whether movie composition hides the base layer.
    pub(super) fn set_movie_invisible(&mut self, suppressed: bool) {
        self.movie_invisible = suppressed;
    }

    /// Returns the Bevy visibility after debug and movie composition overrides.
    pub(super) fn effective_visibility(&self) -> Visibility {
        if self.force_invisible || self.movie_invisible {
            Visibility::Hidden
        } else {
            Visibility::Visible
        }
    }
}

/// Creates the composed base background entity for the loaded field.
///
/// Runs during [`crate::FieldPhase::Load`] after the field camera
/// exists. The entity stays parented to the field camera so map teardown owns
/// it with the rest of the field scene.
pub(super) fn background_create_base_layer(
    mut commands: Commands,
    field: Res<Field>,
    field_camera: Res<FieldCamera>,
    palette_texture: Res<FieldBackgroundPaletteTexture>,
    textures: Res<DecodedBackgroundTextures>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<FieldBackgroundMaterial>>,
    field_camera_entity: Query<Entity, With<FieldModelCamera>>,
) -> Result {
    let Some(layer) = field.fld.layers.first().and_then(Option::as_ref) else {
        error!("Base background creation skipped because layer 0 is missing");
        return Ok(());
    };

    let Some(base_image) = compose_base_background(field.fld.name.as_str(), layer, &textures.pages)
    else {
        return Ok(());
    };
    let BaseBackgroundImage { bounds, pixels } = base_image;
    let original_pixels = pixels.clone();

    let mut image = Image::new(
        Extent3d {
            width: bounds.width,
            height: bounds.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8Uint,
        RenderAssetUsages::all(),
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        mag_filter: ImageFilterMode::Nearest,
        min_filter: ImageFilterMode::Nearest,
        ..default()
    });

    let image_handle = images.add(image);
    let center_x = bounds.left as f32 + bounds.width as f32 / 2.0;
    let center_y = -(bounds.top as f32 + bounds.height as f32 / 2.0);
    let tile_data = field_background_tile_data(FieldBackgroundTileDataParams {
        field_rect: FieldBackgroundFieldRect {
            center_x,
            center_y,
            width: bounds.width as f32,
            height: bounds.height as f32,
        },
        source_rect: FieldBackgroundTextureRect {
            x: 0,
            y: 0,
            width: bounds.width,
            height: bounds.height,
        },
        color_operation: BackgroundColorOperation::Unchanged,
        alpha_multiplier: 1.0,
        output_operation: BackgroundOutputOperation::Cutout,
        palette_source: BackgroundPaletteSource::TaggedHybrid,
        submitted_renderer_depth: BASE_BACKGROUND_RENDERER_DEPTH,
    });
    let tile_data_texture = images.add(Image::new(
        Extent3d {
            width: FIELD_BACKGROUND_TILE_DATA_ROWS_PER_TILE as u32,
            height: 1,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        tile_data,
        TextureFormat::Rgba32Float,
        RenderAssetUsages::all(),
    ));
    let material_handle = materials.add(FieldBackgroundMaterial::new(
        FieldBackgroundMaterialParams {
            source_texture: image_handle.clone(),
            palette_texture: palette_texture.image_handle.clone(),
            tile_data_texture: tile_data_texture.clone(),
            zoom: field_camera.current_position.zoom,
            tile_count: 1,
            alpha_mode: AlphaMode::Opaque,
            subtractive: false,
        },
    ));
    let mesh = field_background_mesh();

    let camera_depth =
        field_camera.compute_perspective_camera_depth_from_z_depth(BASE_BACKGROUND_RENDERER_DEPTH);
    let mesh_position =
        field_camera.scale_2d_point_at_camera_depth(center_x, center_y, camera_depth);
    let mesh_handle = meshes.add(mesh);
    let field_camera_entity_id = field_camera_entity.single()?;
    let adjustment_width = bounds.width as f32;
    let adjustment_height = bounds.height as f32;

    let base_entity_id = commands
        .spawn((
            BaseBackground {
                force_invisible: false,
                movie_invisible: false,
                bounds,
                original_pixels,
                image_handle,
                material_handle: material_handle.clone(),
            },
            BackgroundTileDataRow {
                material_handle: material_handle.clone(),
                tile_data_texture,
                row_index: 0,
            },
            FieldBackgroundVerticalAdjustment {
                layer_index: 0,
                center_x,
                center_y,
                width: adjustment_width,
                height: adjustment_height,
                applied_adjustment: 0.0,
            },
            Mesh3d(mesh_handle),
            NoFrustumCulling,
            Transform::from_translation(mesh_position),
            MeshMaterial3d(material_handle),
            MeshTag::new(0),
            Visibility::Visible,
        ))
        .id();
    commands
        .entity(field_camera_entity_id)
        .add_child(base_entity_id);

    Ok(())
}

/// Recomposes the base image where layer 1 cutout tiles changed visibility.
///
/// Runs after startup visibility application and after runtime visibility
/// changes. Only the rectangles of stamp sources whose visibility changed
/// since this system last ran return to the layer 0 pixels and receive the
/// visible stamps again; a first run covers every stamp source. The stamp
/// mask uses the current palette alpha values, but palette updates do not
/// trigger recomposition. Field background palettes are assumed not to change
/// which source indices are transparent during a field load. Layers 2 and 3
/// are excluded because parallax can move them after the static base texture
/// is composed.
pub(super) fn background_recompose_base_stamps(
    bases: Query<&BaseBackground>,
    stamp_sources: Query<(&BackgroundStampSource, Ref<Visibility>)>,
    palette_texture: Res<FieldBackgroundPaletteTexture>,
    mut images: ResMut<Assets<Image>>,
    mut material_refresh: FieldBackgroundMaterialRefresh,
) {
    for base in bases.iter() {
        let regions = stamp_sources
            .iter()
            .filter(|(_, visibility)| visibility.is_changed())
            .map(|(stamp_source, _)| ImageRegion::of_stamp(stamp_source, &base.bounds))
            .collect::<Vec<_>>();
        if regions.is_empty() {
            continue;
        }
        let Some(palette_alpha_data) =
            palette_alpha_data(&images, &palette_texture.image_handle).map(<[u8]>::to_vec)
        else {
            error!("Base background stamp recomposition skipped because the palette texture is unavailable");
            continue;
        };
        let visible_stamp_sources = stamp_sources
            .iter()
            .filter(|(_, visibility)| **visibility == Visibility::Visible)
            .map(|(stamp_source, _)| stamp_source)
            .collect::<Vec<&BackgroundStampSource>>();

        let Some(mut image) = images.get_mut(&base.image_handle) else {
            error!(
                "Base background stamp recomposition skipped because the image asset is missing"
            );
            continue;
        };
        let Some(image_data) = image.data.as_mut() else {
            error!("Base background stamp recomposition skipped because the image has no CPU data");
            continue;
        };
        if image_data.len() != base.original_pixels.len() {
            error!(
                "Base background stamp image size mismatch: expected {} bytes, got {} bytes",
                base.original_pixels.len(),
                image_data.len()
            );
            continue;
        }
        if recompose_base_background_regions(
            image_data,
            &base.original_pixels,
            &base.bounds,
            &regions,
            visible_stamp_sources,
            &palette_alpha_data,
        ) {
            material_refresh.touch(&base.material_handle);
        }
    }
}

/// Applies movie-composition visibility changes to the composed base layer.
///
/// Runs during the data-loaded startup pass, fixed VM-apply stage, and
/// render-frame movie playback stage. The movie flag stays latched until the
/// next movie-composition message changes it.
pub(crate) fn background_apply_base_movie_visibility(
    mut events: MessageReader<super::visibility::FieldBackgroundMovieVisibilityMessage>,
    mut bases: Query<(&mut BaseBackground, &mut Visibility)>,
    mut tile_infos: Query<(&BackgroundTileInfo, &mut Visibility), Without<BaseBackground>>,
) {
    for event in events.read() {
        let mut base_visibility = None;
        for (mut base, mut visibility) in bases.iter_mut() {
            base.set_movie_invisible(event.suppressed);
            let next_visibility = base.effective_visibility();
            base_visibility = Some(next_visibility);

            if *visibility == next_visibility {
                continue;
            }

            *visibility = next_visibility;
        }

        if let Some(next_visibility) = base_visibility {
            for (tile_info, mut visibility) in tile_infos.iter_mut() {
                if tile_info.layer != FieldLayerType::Background {
                    continue;
                }

                *visibility = next_visibility;
            }
        }
    }
}

/// Returns the active-palette texture data used for stamp transparency checks.
fn palette_alpha_data<'a>(
    images: &'a Assets<Image>,
    palette_image_handle: &Handle<Image>,
) -> Option<&'a [u8]> {
    images
        .get(palette_image_handle)
        .and_then(|image| image.data.as_deref())
}
