//! Atlas sprite geometry helpers.
//!
//! This module owns UV rectangles, quad mesh construction, and palette-material
//! binding for indexed UI atlas sprites. Font glyphs, clock digits, cursors,
//! numbers, and shop icons use the same atlas coordinate space and render as
//! centered quads in logical UI pixels.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use super::UiGlyphMaterial;

/// UV rectangle for a sprite within the unified UI atlas.
#[derive(Debug, Clone, Copy)]
pub struct UiAtlasUv {
    /// Left edge in normalized atlas texture coordinates.
    pub u_min: f32,
    /// Top edge in normalized atlas texture coordinates.
    pub v_min: f32,
    /// Right edge in normalized atlas texture coordinates.
    pub u_max: f32,
    /// Bottom edge in normalized atlas texture coordinates.
    pub v_max: f32,
}

impl UiAtlasUv {
    /// Computes UV coordinates for a source rectangle in atlas texture pixels.
    pub fn from_rect(x: f32, y: f32, w: f32, h: f32, atlas_w: f32, atlas_h: f32) -> Self {
        Self {
            u_min: x / atlas_w,
            v_min: y / atlas_h,
            u_max: (x + w) / atlas_w,
            v_max: (y + h) / atlas_h,
        }
    }

    /// Computes UV coordinates between the center texels of a source rectangle.
    ///
    /// All parameters use source texture pixels. `width` and `height` must be
    /// positive so their final texel centers remain at or after the first
    /// texel centers.
    pub(crate) fn from_texel_center_rect(
        x: usize,
        y: usize,
        width: usize,
        height: usize,
        texture_width: usize,
        texture_height: usize,
    ) -> Self {
        let last_x = x.saturating_add(width.saturating_sub(1));
        let last_y = y.saturating_add(height.saturating_sub(1));
        Self {
            u_min: (x as f32 + 0.5) / texture_width as f32,
            v_min: (y as f32 + 0.5) / texture_height as f32,
            u_max: (last_x as f32 + 0.5) / texture_width as f32,
            v_max: (last_y as f32 + 0.5) / texture_height as f32,
        }
    }

    /// Computes UV coordinates cropped to `width` texture pixels from a grid cell.
    pub(crate) fn from_cell_crop(
        col: u32,
        row: u32,
        cell: f32,
        width: f32,
        atlas_w: f32,
        atlas_h: f32,
    ) -> Self {
        let u_min = col as f32 * cell / atlas_w;
        let v_min = row as f32 * cell / atlas_h;
        // Inset the bottom edge by half a texel to prevent bilinear
        // filtering from sampling into the next glyph row.
        let half_texel = 0.5 / atlas_h;
        Self {
            u_min,
            v_min,
            u_max: u_min + width / atlas_w,
            v_max: v_min + cell / atlas_h - half_texel,
        }
    }

    /// Builds a centered quad [`Mesh`] with this UV rectangle.
    ///
    /// `width` and `height` are logical UI pixels. Use this for cropped glyphs
    /// whose display size comes from text layout rather than [`UiAtlasSprite`].
    pub fn build_quad_mesh(&self, width: f32, height: f32) -> Mesh {
        let hw = width / 2.0;
        let hh = height / 2.0;

        let positions = vec![
            [-hw, -hh, 0.0],
            [hw, -hh, 0.0],
            [hw, hh, 0.0],
            [-hw, hh, 0.0],
        ];

        let uvs = vec![
            [self.u_min, self.v_max],
            [self.u_max, self.v_max],
            [self.u_max, self.v_min],
            [self.u_min, self.v_min],
        ];

        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]))
    }
}

/// Atlas UVs and logical display size for an indexed UI atlas sprite.
#[derive(Debug, Clone)]
pub struct UiAtlasSprite {
    /// UV rectangle in the unified UI atlas.
    pub uv: UiAtlasUv,
    /// Display width in logical UI pixels.
    pub width: f32,
    /// Display height in logical UI pixels.
    pub height: f32,
}

impl UiAtlasSprite {
    /// Builds a centered quad [`Mesh`] for this sprite.
    pub fn build_quad_mesh(&self) -> Mesh {
        self.uv.build_quad_mesh(self.width, self.height)
    }

    /// Returns this sprite with its source narrowed so the art stretches horizontally by `stretch`.
    ///
    /// The left source edge and the display size stay unchanged. The source
    /// width becomes `1 / stretch` of the original width. `stretch` must be
    /// positive.
    pub fn stretched(&self, stretch: f32) -> Self {
        let span = self.uv.u_max - self.uv.u_min;
        Self {
            uv: UiAtlasUv {
                u_min: self.uv.u_min,
                v_min: self.uv.v_min,
                u_max: self.uv.u_min + span / stretch,
                v_max: self.uv.v_max,
            },
            width: self.width,
            height: self.height,
        }
    }
}

/// Indexed atlas sprite paired with the palette material required to draw it.
#[derive(Debug, Clone)]
pub struct UiPaletteSprite {
    /// Sprite UVs in atlas texture pixels and size in logical UI pixels.
    pub sprite: UiAtlasSprite,
    /// Material that selects the sprite's palette row during drawing.
    pub material: Handle<UiGlyphMaterial>,
}
