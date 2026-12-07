//! Displays Glacier snow channels as scene-owned additive quads.
//!
//! The fixed snow clock owns intensity and texture offsets. This module binds
//! each channel to its image and applies the latest sample after world updates.
//! The quads draw on the world UI camera and fill its visible area. The snow
//! adds light with [`WorldBlend::Additive`], as the original's snow streams do.

use super::{GlacierSnow, SnowAssets};
use crate::{
    frame::{self, WorldUiCamera},
    render::WorldBlend,
    sky::{SkyMaterial, SkyMaterialMode},
    WorldSceneEntity,
};
use bevy::{camera::visibility::RenderLayers, prelude::*};
use lifestream_render::layer::UiPlane;

/// Width and height of the snow images in texels.
const SNOW_TEXTURE_SIZE: f32 = 256.0;

/// Identifies the two snow overlays without relying on sprite order.
enum SnowLayer {
    /// Overlay sourced from the first Glacier snow image.
    First,
    /// Overlay sourced from the second Glacier snow image.
    Second,
}

/// Connects a snow quad to a Glacier overlay channel.
#[derive(Component)]
pub(super) struct SnowBinding {
    /// Channel selected at scene creation.
    layer: SnowLayer,
}

/// Creates inactive Glacier overlay quads from boot image handles.
pub(super) fn spawn(
    commands: &mut Commands,
    snow: &SnowAssets,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<SkyMaterial>,
) {
    let mesh = meshes.add(Rectangle::new(1.0, 1.0));
    for (layer, image) in [
        (SnowLayer::First, &snow.first),
        (SnowLayer::Second, &snow.second),
    ] {
        let depth = match layer {
            SnowLayer::First => 0.0,
            SnowLayer::Second => 1.0,
        };
        commands.spawn((
            WorldSceneEntity::new(),
            SnowBinding { layer },
            Mesh2d(mesh.clone()),
            MeshMaterial2d(materials.add(SkyMaterial {
                tint: Vec4::ZERO,
                uv_rect: Vec4::new(0.0, 0.0, 1.0, 1.0),
                image: image.clone(),
                mode: SkyMaterialMode::Artwork,
            })),
            Transform::from_xyz(160.0, 120.0, UiPlane::HELPER_Z + depth)
                .with_scale(Vec3::new(320.0, 240.0, 1.0)),
            RenderLayers::layer(UiPlane::World.id()),
            Visibility::Hidden,
        ));
    }
}

/// Displays the latest fixed snow sample above terrain and below world fades.
pub(super) fn present(
    snow: Res<GlacierSnow>,
    cameras: Query<&Camera, With<WorldUiCamera>>,
    mut quads: Query<(
        &SnowBinding,
        &MeshMaterial2d<SkyMaterial>,
        &mut Transform,
        &mut Visibility,
    )>,
    mut materials: ResMut<Assets<SkyMaterial>>,
) {
    // The visible area spans frame X `left..left + width` and, with Y up,
    // UI Y `bottom_shift..bottom_shift + height`.
    let frame = frame::current(&cameras);
    let center = Vec2::new(frame.left(), frame.bottom_shift()) + frame.size / 2.0;
    for (binding, material, mut transform, mut visibility) in &mut quads {
        let channel = match binding.layer {
            SnowLayer::First => &snow.first,
            SnowLayer::Second => &snow.second,
        };
        *visibility = if channel.intensity > 0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        transform.translation.x = center.x;
        transform.translation.y = center.y;
        transform.scale = frame.size.extend(1.0);
        let Some(mut material) = materials.get_mut(&material.0) else {
            continue;
        };
        // Source texels map 1:1 to logical pixels and repeat across the visible area.
        let offset = channel.offset.rem_euclid(Vec2::splat(SNOW_TEXTURE_SIZE));
        let window = Vec4::new(offset.x, offset.y, frame.size.x, frame.size.y);
        material.uv_rect = window / SNOW_TEXTURE_SIZE;
        // The intensity scales the snow RGB; the stream adds it at alpha `0x80`.
        let gray = channel.intensity as f32 / 255.0;
        material.tint = Vec4::new(gray, gray, gray, WorldBlend::SOURCE_ALPHA);
    }
}
