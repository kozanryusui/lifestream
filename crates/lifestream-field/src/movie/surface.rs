//! Movie render-surface helpers live here.
//!
//! The movie surface is a field-camera child drawn as a 3D material plane.
//! Decoded video planes upload into textures, and the shader draws them at a
//! screen rectangle independent of camera-window scroll while preserving the
//! surface depth used for field-scene composition.
//!
//! # Screen placement
//!
//! The movie keeps its aspect ratio and uses the field frame
//! ([`UiFrame::field`]), the same frame as the field view and field windows:
//!
//! | Part | Rule |
//! | --- | --- |
//! | Width | The 320 frame columns, `320 * s` window pixels for field frame scale `s` |
//! | Height | `320 * video_height / video_width` frame rows, top edge at frame row 0 |
//!
//! A `320x224` movie (`1280x896` or `640x448` video) covers frame rows
//! `0..224`, the rows of the field view, so it fills the window height at 10:7
//! or wider and lines up with the field before and after it. Field models draw
//! over the movie through the field camera.
//!
//! When the visible window is larger than the field, the rendered field and
//! the original `320x224` view can have different centers. The movie and its
//! mask then move by the original center minus the rendered center, so the
//! movie covers the field part that the original view shows and the models
//! keep their place on the movie.
//!
//! # Mask
//!
//! Each surface owns a mask: a frame camera on [`UiPlane::MovieMask`] and
//! black rectangles around the movie rectangle. The mask covers every scene and
//! UI camera outside the movie, so the field does not show beside a movie in a
//! window wider than 10:7, or above and below it in a narrower window. The mask
//! lives as long as the surface: it appears with the first decoded frame and
//! goes when the surface is despawned at movie cleanup, at a replacing movie, or
//! with the field scene.
//!
//! The quad and the mask stay hidden until the first decoded frame uploads,
//! so the field keeps showing while the decoder and the movie audio start.

use crate::{
    camera::{
        field::{apply_field_camera_pose_to_entity, FieldCamera},
        FieldModelCamera,
    },
    FieldSceneEntity,
};
use lifestream_render::layer::{UiPlane, FIELD_MOVIE_LAYER};
use lifestream_ui::camera::{frame_camera, UiFrame, UI_FIELD_HEIGHT, UI_HEIGHT, UI_WIDTH};

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::{NoFrustumCulling, RenderLayers},
    image::{ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use lifestream_app::scene::{Scene, SceneCamera};
use lifestream_media::movie::{
    MovieDecoder, MovieMaterial, MovieVideoFrame, MovieYuv420Dimensions, MovieYuv420Planes,
};
use log::{error, warn};

/// Sprite-id depth used by movie frame quads.
///
/// Layer 0 background tiles use sprite id `4095` (`0x0fff`), so this surface
/// stays behind the back-most background plane while the shader fills the
/// screen in clip-space X/Y.
const MOVIE_BACKGROUND_SPRITE_ID: u16 = 4096;

/// Limited-range BT.601 luma byte for black in `Yuv420P` movie textures.
const MOVIE_BLACK_LUMA: u8 = 16;

/// Limited-range BT.601 chroma byte for neutral color in `Yuv420P` movie textures.
const MOVIE_NEUTRAL_CHROMA: u8 = 128;

/// Extent in logical frame pixels of the mask rectangles beyond the frame edges.
///
/// The value exceeds the visible area of any window: a window must be more than
/// `8192 * 240` pixels wide or tall to show past it.
const MOVIE_MASK_EXTENT: f32 = 8192.0;

/// Marker component for the textured movie frame quad.
#[derive(Component, Debug)]
struct FieldMovieVideoSurface;

/// Marks the frame camera that draws the movie mask.
#[derive(Component, Debug)]
pub(super) struct FieldMovieMaskCamera;

/// Active movie texture and quad owned by the movie runtime.
#[derive(Debug)]
pub(super) struct MovieVideoSurface {
    /// Expected `Yuv420P` plane dimensions for every uploaded movie frame.
    dimensions: MovieYuv420Dimensions,
    /// [`Image`] asset that receives the decoded luma plane as texture pixels.
    y_texture: Handle<Image>,
    /// [`Image`] asset that receives the decoded chroma-blue plane as texture pixels.
    u_texture: Handle<Image>,
    /// [`Image`] asset that receives the decoded chroma-red plane as texture pixels.
    v_texture: Handle<Image>,
    /// [`MovieMaterial`] asset that binds the movie plane textures to the quad.
    material: Handle<MovieMaterial>,
    /// Entity that draws the current movie frame behind field background tiles.
    entity: Entity,
    /// Frame camera that draws the mask outside the frame.
    mask_camera: Entity,
    /// Parent of the black mask rectangles in frame coordinates.
    mask_root: Entity,
}

/// Spawns a movie video surface for decoded frames.
///
/// `visible` shows the quad and its mask at once; callers pass it when they
/// upload the first frame in the same update.
pub(super) fn movie_spawn_video_surface(
    commands: &mut Commands,
    images: &mut Assets<Image>,
    materials: &mut Assets<MovieMaterial>,
    meshes: &mut Assets<Mesh>,
    field_camera: &FieldCamera,
    field_camera_entity: Entity,
    decoder: &MovieDecoder,
    visible: bool,
) -> Option<MovieVideoSurface> {
    let width = decoder.metadata.video.width;
    let height = decoder.metadata.video.height;
    let dimensions = match MovieYuv420Dimensions::new(width, height) {
        Ok(dimensions) => dimensions,
        Err(error) => {
            warn!("Could not create movie surface dimensions: {error}");
            return None;
        }
    };
    let y_texture = images.add(movie_plane_image(
        dimensions.width,
        dimensions.height,
        dimensions.y_byte_len,
        MOVIE_BLACK_LUMA,
    ));
    let u_texture = images.add(movie_plane_image(
        dimensions.chroma_width,
        dimensions.chroma_height,
        dimensions.chroma_byte_len,
        MOVIE_NEUTRAL_CHROMA,
    ));
    let v_texture = images.add(movie_plane_image(
        dimensions.chroma_width,
        dimensions.chroma_height,
        dimensions.chroma_byte_len,
        MOVIE_NEUTRAL_CHROMA,
    ));
    let material = materials.add(MovieMaterial::new(
        y_texture.clone(),
        u_texture.clone(),
        v_texture.clone(),
    ));
    let visibility = if visible {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    let mesh = meshes.add(build_unit_textured_quad());
    let camera_depth = field_camera.compute_tile_camera_depth(MOVIE_BACKGROUND_SPRITE_ID);
    let mesh_position = field_camera.scale_2d_point_at_camera_depth(0.0, 0.0, camera_depth);
    let entity = commands
        .spawn((
            FieldSceneEntity::new(),
            FieldMovieVideoSurface,
            Mesh3d(mesh),
            MeshMaterial3d(material.clone()),
            NoFrustumCulling,
            // The field camera can draw this layer without the field scene.
            RenderLayers::layer(FIELD_MOVIE_LAYER),
            Transform::from_translation(mesh_position),
            // Without a frame to show, the first uploaded frame shows the quad.
            visibility,
        ))
        .id();
    commands.entity(field_camera_entity).add_child(entity);

    let mask_layer = RenderLayers::layer(UiPlane::MovieMask.id());
    let mask_camera = commands
        .spawn((
            FieldSceneEntity::new(),
            FieldMovieMaskCamera,
            SceneCamera {
                scene: Scene::Field,
                ready: true,
            },
            frame_camera(UiPlane::MovieMask),
        ))
        .id();
    // Frame coordinates have Y up with frame row 0 at `y = 240`. The movie
    // covers frame rows `0..movie_height`, so `y = 240 - movie_height..240`.
    let extent = MOVIE_MASK_EXTENT;
    let movie_bottom = UI_HEIGHT - movie_frame_height(&dimensions);
    let mask_rects = [
        Rect::new(-extent, -extent, 0.0, UI_HEIGHT + extent),
        Rect::new(UI_WIDTH, -extent, UI_WIDTH + extent, UI_HEIGHT + extent),
        Rect::new(0.0, UI_HEIGHT, UI_WIDTH, UI_HEIGHT + extent),
        Rect::new(0.0, -extent, UI_WIDTH, movie_bottom),
    ];
    let mask_root = commands
        .spawn((FieldSceneEntity::new(), Transform::default(), visibility))
        .with_children(|parent| {
            for rect in mask_rects {
                parent.spawn((
                    Sprite::from_color(Color::BLACK, rect.size()),
                    Transform::from_translation(rect.center().extend(0.0)),
                    mask_layer.clone(),
                ));
            }
        })
        .id();

    Some(MovieVideoSurface {
        dimensions,
        y_texture,
        u_texture,
        v_texture,
        material,
        entity,
        mask_camera,
        mask_root,
    })
}

/// Uploads the decoded movie frame into the active movie plane textures.
pub(super) fn movie_upload_video_frame(
    surface: &MovieVideoSurface,
    frame: MovieVideoFrame,
    images: &mut Assets<Image>,
    materials: &mut Assets<MovieMaterial>,
) {
    let planes = frame.planes;
    if let Err(error) = validate_movie_frame_upload(surface, &planes, images) {
        warn!("Could not upload movie frame: {error}");
        return;
    }

    if let Err(error) = write_movie_frame_upload(surface, planes, images) {
        warn!("Could not write movie frame after validation: {error}");
        return;
    }

    // Touch the material asset to force texture resource updates.
    // Workaround for Bevy issue #17220.
    if materials.get_mut(&surface.material).is_none() {
        warn!("Could not find movie material for texture refresh");
    }
}

/// Shows the movie quad and mask of `surface`; both stay hidden until the first frame upload.
pub(super) fn movie_show_video_surface(
    surface: &MovieVideoSurface,
    visibilities: &mut Query<&mut Visibility>,
) {
    for entity in [surface.entity, surface.mask_root] {
        if let Ok(mut visibility) = visibilities.get_mut(entity) {
            visibility.set_if_neq(Visibility::Visible);
        }
    }
}

/// Despawns the movie video surface entity when it is still present.
pub(super) fn movie_despawn_video_surface(
    commands: &mut Commands,
    surface: Option<MovieVideoSurface>,
) {
    let Some(surface) = surface else {
        return;
    };

    commands.entity(surface.entity).try_despawn();
    commands.entity(surface.mask_camera).try_despawn();
    commands.entity(surface.mask_root).try_despawn();
}

/// Places the movie quad and mask of `surface` at its frame rectangle in the field camera's viewport.
///
/// Call after camera updates so the viewport is current. The
/// rectangle follows the rules in the module header, moved by `offset` in frame
/// pixels, Y down. A camera without a known viewport leaves the quad
/// where it is. Unchanged values are not written, so the material does not
/// upload again.
pub(super) fn movie_place_video_surface(
    surface: &MovieVideoSurface,
    field_camera: &Camera,
    offset: Vec2,
    materials: &mut Assets<MovieMaterial>,
    transforms: &mut Query<&mut Transform>,
) {
    // The mask root uses frame coordinates with Y up.
    if let Ok(mut transform) = transforms.get_mut(surface.mask_root) {
        let translation = Vec3::new(offset.x, -offset.y, 0.0);
        if transform.translation != translation {
            transform.translation = translation;
        }
    }
    let Some(viewport) = field_camera.physical_viewport_rect() else {
        return;
    };
    let viewport_size = viewport.size().as_vec2();
    let Some(frame) = UiFrame::field(viewport_size) else {
        return;
    };
    if surface.dimensions.width == 0 {
        return;
    }
    // Physical pixels from the viewport's top-left corner, Y down. Frame row 0
    // is `-top` field frame rows below the viewport top.
    let movie_height = movie_frame_height(&surface.dimensions);
    let top_left = (offset - Vec2::new(frame.left(), frame.top)) * frame.scale;
    let bottom_right = top_left + Vec2::new(UI_WIDTH, movie_height) * frame.scale;
    // Normalized device coordinates span -1..=1 across the viewport with Y up.
    let to_ndc = |pixel: Vec2| {
        let unit = pixel / viewport_size;
        Vec2::new(unit.x * 2.0 - 1.0, 1.0 - unit.y * 2.0)
    };
    let min = to_ndc(Vec2::new(top_left.x, bottom_right.y));
    let max = to_ndc(Vec2::new(bottom_right.x, top_left.y));
    let screen_rect = Vec4::new(min.x, min.y, max.x, max.y);
    if materials
        .get(&surface.material)
        .is_some_and(|material| material.screen_rect == screen_rect)
    {
        return;
    }
    let Some(mut material) = materials.get_mut(&surface.material) else {
        warn!("Could not find movie material for screen placement");
        return;
    };
    material.screen_rect = screen_rect;
}

/// Returns the movie height in frame rows for a movie that is 320 frame columns wide.
///
/// A zero video width gives the field view height `224`.
fn movie_frame_height(dimensions: &MovieYuv420Dimensions) -> f32 {
    if dimensions.width == 0 {
        return UI_FIELD_HEIGHT;
    }
    UI_WIDTH * dimensions.height as f32 / dimensions.width as f32
}

/// Applies the active [`FieldCamera`] resource to the camera entity.
pub(super) fn apply_current_field_camera(
    field_camera: &mut FieldCamera,
    field_camera_query: &mut Query<
        (Entity, &mut Transform, &mut Projection),
        With<FieldModelCamera>,
    >,
) {
    let Ok((_entity, mut transform, mut projection)) = field_camera_query.single_mut() else {
        error!("Could not find the field camera entity for movie camera playback");
        return;
    };

    apply_field_camera_pose_to_entity(field_camera, &mut transform, &mut projection);
}

/// Creates an `R8Unorm` image initialized with a `Yuv420P` plane byte.
///
/// The byte is in decoded movie texture space and stays visible only until the
/// first decoded frame upload replaces the plane data.
fn movie_plane_image(width: u32, height: u32, byte_len: usize, fill_byte: u8) -> Image {
    let mut image = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        vec![fill_byte; byte_len],
        TextureFormat::R8Unorm,
        RenderAssetUsages::all(),
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..default()
    });

    image
}

/// Validates a decoded movie frame before any texture data is mutated.
fn validate_movie_frame_upload(
    surface: &MovieVideoSurface,
    planes: &MovieYuv420Planes,
    images: &Assets<Image>,
) -> Result<(), String> {
    if planes.dimensions != surface.dimensions {
        return Err(format!(
            "frame dimensions {}x{} do not match surface dimensions {}x{}",
            planes.dimensions.width,
            planes.dimensions.height,
            surface.dimensions.width,
            surface.dimensions.height
        ));
    }

    validate_movie_plane(
        &surface.y_texture,
        &planes.y,
        surface.dimensions.width,
        surface.dimensions.height,
        surface.dimensions.y_byte_len,
        "Y",
        images,
    )?;
    validate_movie_plane(
        &surface.u_texture,
        &planes.u,
        surface.dimensions.chroma_width,
        surface.dimensions.chroma_height,
        surface.dimensions.chroma_byte_len,
        "U",
        images,
    )?;
    validate_movie_plane(
        &surface.v_texture,
        &planes.v,
        surface.dimensions.chroma_width,
        surface.dimensions.chroma_height,
        surface.dimensions.chroma_byte_len,
        "V",
        images,
    )?;

    Ok(())
}

/// Validates a decoded movie plane against its texture and expected byte length.
fn validate_movie_plane(
    texture: &Handle<Image>,
    data: &[u8],
    width: u32,
    height: u32,
    expected_len: usize,
    plane_name: &str,
    images: &Assets<Image>,
) -> Result<(), String> {
    let Some(image) = images.get(texture) else {
        return Err(format!(
            "missing movie {plane_name} texture for frame upload"
        ));
    };
    if data.len() != expected_len {
        return Err(format!(
            "Movie {plane_name} plane has {} bytes but expected {}",
            data.len(),
            expected_len
        ));
    }

    let size = Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    if image.texture_descriptor.size != size {
        return Err(format!(
            "movie {plane_name} texture is {}x{} but frame needs {}x{}",
            image.texture_descriptor.size.width,
            image.texture_descriptor.size.height,
            width,
            height
        ));
    }

    Ok(())
}

/// Writes a validated decoded movie frame into its plane textures.
fn write_movie_frame_upload(
    surface: &MovieVideoSurface,
    planes: MovieYuv420Planes,
    images: &mut Assets<Image>,
) -> Result<(), String> {
    write_movie_plane(&surface.y_texture, planes.y, "Y", images)?;
    write_movie_plane(&surface.u_texture, planes.u, "U", images)?;
    write_movie_plane(&surface.v_texture, planes.v, "V", images)
}

/// Writes a validated decoded movie plane into its texture.
fn write_movie_plane(
    texture: &Handle<Image>,
    data: Vec<u8>,
    plane_name: &str,
    images: &mut Assets<Image>,
) -> Result<(), String> {
    let Some(mut image) = images.get_mut(texture) else {
        return Err(format!(
            "missing movie {plane_name} texture for frame upload"
        ));
    };

    image.data = Some(data);
    Ok(())
}

/// Builds the unit textured quad used for movie frames.
fn build_unit_textured_quad() -> Mesh {
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![
            [-0.5, -0.5, 0.0],
            [0.5, -0.5, 0.0],
            [0.5, 0.5, 0.0],
            [-0.5, 0.5, 0.0],
        ],
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_UV_0,
        vec![[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]],
    )
    .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]))
}
