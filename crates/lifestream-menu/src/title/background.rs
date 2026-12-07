//! Main-screen background loading and rendering.
//!
//! This module owns the boot-menu background texture from the `menu` archive.
//! The background is spawned during [`super::TitlePhase::Load`] after
//! the VFS and common UI resources are available. The spawned quad stays scoped
//! to the active main-screen scene through [`MainScreenEntity`].

use super::{camera::MAIN_SCREEN_HEIGHT, MainScreenEntity};

use lifestream_app::vfs::VFS;
use lifestream_render::layer::UiPlane;

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::RenderLayers;
use bevy::image::{ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use lifestream_formats::TEX;

/// Marker component for the main-screen background quad.
///
/// Spawned by [`main_screen_spawn_background`]. It uses logical screen pixels
/// in the `320x240` main-screen viewport.
#[derive(Component, Debug)]
pub(super) struct MainScreenBackground;

/// VFS path for the main-screen background texture.
///
/// Owned by the game data VFS. The file is a `256x256` indexed [`TEX`].
const BACKGROUND_TEXTURE_PATH: &str = "ff7/data/menu/buster.tex";

/// X coordinate of the background crop in logical screen pixels.
///
/// Source: boot-menu low-resolution draw constant. Coordinates use a top-left
/// origin in the `320x240` main-screen viewport.
const BACKGROUND_X: f32 = 93.0;

/// Y coordinate of the background crop in logical screen pixels.
///
/// Source: boot-menu low-resolution draw constant. Coordinates use a top-left
/// origin in the `320x240` main-screen viewport.
const BACKGROUND_Y: f32 = 90.0;

/// Display width of the background crop in logical screen pixels.
const BACKGROUND_WIDTH: f32 = 150.0;

/// Display height of the background crop in logical screen pixels.
const BACKGROUND_HEIGHT: f32 = 161.0;

/// Right edge of the background source crop in texture UV space.
const BACKGROUND_U_MAX: f32 = 150.0 / 256.0;

/// Bottom edge of the background source crop in texture UV space.
const BACKGROUND_V_MAX: f32 = 150.0 / 256.0;

/// Loads and spawns the main-screen background quad.
///
/// Runs when [`super::TitlePhase::Load`] starts. The texture is
/// decoded with palette `0`, which is the only palette in the source texture.
pub(super) fn main_screen_spawn_background(
    mut commands: Commands,
    vfs: Res<VFS>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
) -> Result {
    let tex: TEX = vfs.get_parsed(BACKGROUND_TEXTURE_PATH)?;
    let rgba = match tex.to_rgba_with_palette(0) {
        Some(rgba) => rgba,
        None => tex.rgba_data().to_vec(),
    };

    let mut image = Image::new(
        Extent3d {
            width: tex.width as u32,
            height: tex.height as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::all(),
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        mag_filter: ImageFilterMode::Nearest,
        min_filter: ImageFilterMode::Nearest,
        ..default()
    });

    let image_handle = images.add(image);
    let material = materials.add(ColorMaterial {
        color: Color::WHITE,
        texture: Some(image_handle),
        ..default()
    });
    let mesh = meshes.add(build_background_mesh());
    let layer = RenderLayers::layer(UiPlane::Title.id());

    commands.spawn((
        MainScreenEntity::new(),
        MainScreenBackground,
        Mesh2d(mesh),
        MeshMaterial2d(material),
        Transform::from_xyz(
            BACKGROUND_X + BACKGROUND_WIDTH / 2.0,
            MAIN_SCREEN_HEIGHT - BACKGROUND_Y - BACKGROUND_HEIGHT / 2.0,
            1.0,
        ),
        layer,
    ));

    Ok(())
}

/// Builds the cropped background quad.
fn build_background_mesh() -> Mesh {
    let half_width = BACKGROUND_WIDTH / 2.0;
    let half_height = BACKGROUND_HEIGHT / 2.0;

    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_POSITION,
        vec![
            [-half_width, -half_height, 0.0],
            [half_width, -half_height, 0.0],
            [half_width, half_height, 0.0],
            [-half_width, half_height, 0.0],
        ],
    )
    .with_inserted_attribute(
        Mesh::ATTRIBUTE_UV_0,
        vec![
            [0.0, BACKGROUND_V_MAX],
            [BACKGROUND_U_MAX, BACKGROUND_V_MAX],
            [BACKGROUND_U_MAX, 0.0],
            [0.0, 0.0],
        ],
    )
    .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]))
}
