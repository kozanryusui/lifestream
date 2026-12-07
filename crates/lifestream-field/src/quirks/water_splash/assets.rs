//! Texture and material assets for shallow-water KAWAI splashes.
//!
//! `KAWAI/08` and `KAWAI/09` select four `sibuki` textures in sequence. This
//! module loads those TEX files and exposes matching Bevy material handles for
//! the splash runtime.

use crate::{FieldDataLoadedSystems, FieldPhase, VFS};
use lifestream_render::model::UnlitMaterial;

use bevy::{
    asset::RenderAssetUsages,
    image::{ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use lifestream_formats::TEX;
use log::warn;

/// Texture filenames used by the shallow-water splash sequence.
pub(super) const WATER_SPLASH_TEXTURES: [&str; 4] = ["sibuki1", "sibuki2", "sibuki3", "sibuki4"];
/// Sprite alpha in normalized display-channel units, derived from vertex color `0x80ffffff`.
const WATER_SPLASH_ALPHA: f32 = 0.5;

/// Texture, material, and mesh handles used by active splash entities.
#[derive(Resource)]
pub(super) struct FieldModelWaterSplashAssets {
    /// Unit quad mesh used for each splash sprite.
    pub(super) mesh: Handle<Mesh>,
    /// `sibuki1..4` materials in animation order.
    pub(super) materials: Vec<Handle<UnlitMaterial>>,
}

/// Loads the `sibuki` textures used by shallow-water splash effects.
///
/// Runs during [`FieldDataLoadedSystems::ContentLoad`] so render-frame splash
/// updates can read [`FieldModelWaterSplashAssets`] after the field enters
/// [`FieldPhase::Ready`].
fn field_model_load_water_splash_assets(
    mut commands: Commands,
    vfs: Res<VFS>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<UnlitMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let mut splash_materials = Vec::<Handle<UnlitMaterial>>::with_capacity(4);
    for texture_name in WATER_SPLASH_TEXTURES {
        let image_handle = load_splash_image(&vfs, &mut images, texture_name);
        let material = materials.add(UnlitMaterial {
            base_color_texture: Some(image_handle),
            base_color: Color::WHITE.with_alpha(WATER_SPLASH_ALPHA),
            alpha_mode: AlphaMode::Blend,
            ..default()
        });
        splash_materials.push(material);
    }

    commands.insert_resource(FieldModelWaterSplashAssets {
        mesh: meshes.add(Mesh::from(Rectangle::new(1.0, 1.0))),
        materials: splash_materials,
    });
}

/// Loads a splash image from a TEX file, falling back to a transparent pixel on error.
fn load_splash_image(vfs: &VFS, images: &mut Assets<Image>, texture_name: &str) -> Handle<Image> {
    match vfs.get_parsed::<TEX>(&format!("ff7/data/field/{texture_name}.tex")) {
        Ok(texture) => images.add(image_from_tex(&texture)),
        Err(error) => {
            warn!("Failed to load water splash texture {texture_name}: {error}");
            images.add(Image::new_fill(
                Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                TextureDimension::D2,
                &[0, 0, 0, 0],
                TextureFormat::Rgba8UnormSrgb,
                RenderAssetUsages::all(),
            ))
        }
    }
}

/// Builds a Bevy image from decoded [`TEX`] splash data.
fn image_from_tex(texture: &TEX) -> Image {
    let mut image = Image::new_fill(
        Extent3d {
            width: texture.width as u32,
            height: texture.height as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        texture.rgba_data(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::all(),
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..default()
    });
    image
}

/// Registers shallow-water splash asset loading.
pub(super) fn plugin(app: &mut App) {
    app.add_systems(
        OnEnter(FieldPhase::Load),
        field_model_load_water_splash_assets.in_set(FieldDataLoadedSystems::ContentLoad),
    );
}
