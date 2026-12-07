//! Sprite helper functions for UI resources.
//!
//! This module contains texture-cropping, material creation, and quad mesh
//! helpers used by menu atlas resource loaders. Coordinates are source
//! texture pixels. Display sizes are logical UI pixels in the 320x240 UI
//! coordinate space.

use crate::color::UiColorMaterial;
use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use lifestream_formats::ui::AtlasRect;

/// Extracts a source texture rectangle from RGBA pixel data.
///
/// `rect` uses source texture pixels with a top-left origin. Returns [`None`]
/// when the rectangle exceeds the decoded texture data.
pub(super) fn extract_subrect(rgba: &[u8], tex_width: usize, rect: &AtlasRect) -> Option<Vec<u8>> {
    let expected_len = tex_width * (rect.y + rect.h) * 4;
    if rgba.len() < expected_len {
        return None;
    }

    let mut out = Vec::with_capacity(rect.w * rect.h * 4);
    for row in rect.y..rect.y + rect.h {
        let start = (row * tex_width + rect.x) * 4;
        let end = start + rect.w * 4;
        out.extend_from_slice(&rgba[start..end]);
    }

    Some(out)
}

/// Creates a [`UiColorMaterial`] handle from raw RGBA sprite data.
///
/// `tex_w` and `tex_h` are source texture pixels. The resulting material uses
/// nearest-neighbor filtering so scaled UI sprites keep sharp edges.
pub(super) fn create_sprite_material(
    tex_w: usize,
    tex_h: usize,
    rgba: Vec<u8>,
    images: &mut Assets<Image>,
    materials: &mut Assets<UiColorMaterial>,
) -> Handle<UiColorMaterial> {
    let mut image = Image::new(
        Extent3d {
            width: tex_w as u32,
            height: tex_h as u32,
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
    materials.add(UiColorMaterial {
        color: Color::WHITE,
        texture: Some(image_handle),
        ..default()
    })
}

/// Builds a textured [`Mesh`] centered at the origin.
///
/// `w` and `h` are logical UI pixels. UV coordinates map the entire texture
/// across the quad.
pub(crate) fn build_textured_quad(w: f32, h: f32) -> Mesh {
    let hw = w / 2.0;
    let hh = h / 2.0;

    let positions = vec![
        [-hw, -hh, 0.0],
        [hw, -hh, 0.0],
        [hw, hh, 0.0],
        [-hw, hh, 0.0],
    ];

    let uvs = vec![[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];

    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]))
}
