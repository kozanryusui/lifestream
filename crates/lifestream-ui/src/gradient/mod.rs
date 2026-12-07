//! Display-space UI gradient rectangles live here.
//!
//! [`LifestreamUi`] owns the mesh and material assets used to draw gradients.
//! Callers provide logical UI geometry and ARGB corner colors without owning
//! renderer state. Window backgrounds and ordered menu underbars use the same
//! byte-space interpolation path.

mod material;

pub use material::UiGradientMaterialPlugin;
pub use material::{UiGradientBlendMode, UiGradientMaterial};

use super::{draw::UiDrawTarget, geometry::UiPointCoordinates, LifestreamUi};

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use lifestream_formats::WindowCornerColors;

/// Stores the display-space colors at the corners of a UI gradient rectangle.
#[derive(Debug, Clone)]
pub struct UiGradientCorners {
    /// Upper-left color as normalized display-space RGBA channels.
    upper_left: [f32; 4],
    /// Upper-right color as normalized display-space RGBA channels.
    upper_right: [f32; 4],
    /// Lower-left color as normalized display-space RGBA channels.
    lower_left: [f32; 4],
    /// Lower-right color as normalized display-space RGBA channels.
    lower_right: [f32; 4],
}

/// Describes a gradient rectangle relative to a top-left logical UI origin.
#[derive(Debug, Clone)]
pub struct UiGradientRect {
    /// Horizontal offset from the draw origin in logical UI pixels.
    x: f32,
    /// Vertical offset from the draw origin in logical UI pixels, positive downward.
    y: f32,
    /// Rectangle width in logical UI pixels.
    width: f32,
    /// Rectangle height in logical UI pixels.
    height: f32,
    /// Display-space colors interpolated across the rectangle.
    colors: UiGradientCorners,
}

impl UiGradientRect {
    /// Creates a gradient rectangle relative to a top-left logical UI origin.
    pub fn new(x: f32, y: f32, width: f32, height: f32, colors: UiGradientCorners) -> Self {
        Self {
            x,
            y,
            width,
            height,
            colors,
        }
    }
}

impl UiGradientCorners {
    /// Creates corner colors from four `0xAARRGGBB` values.
    pub fn from_argb(upper_left: u32, upper_right: u32, lower_left: u32, lower_right: u32) -> Self {
        Self {
            upper_left: argb_channels(upper_left),
            upper_right: argb_channels(upper_right),
            lower_left: argb_channels(lower_left),
            lower_right: argb_channels(lower_right),
        }
    }

    /// Creates opaque corner colors from savemap window color bytes.
    pub(crate) fn from_window_colors(colors: &WindowCornerColors) -> Self {
        Self {
            upper_left: rgb_channels(
                colors.upper_left.r,
                colors.upper_left.g,
                colors.upper_left.b,
            ),
            upper_right: rgb_channels(
                colors.upper_right.r,
                colors.upper_right.g,
                colors.upper_right.b,
            ),
            lower_left: rgb_channels(
                colors.lower_left.r,
                colors.lower_left.g,
                colors.lower_left.b,
            ),
            lower_right: rgb_channels(
                colors.lower_right.r,
                colors.lower_right.g,
                colors.lower_right.b,
            ),
        }
    }
}

/// Converts `0xAARRGGBB` into normalized display-space RGBA channels.
pub(super) fn argb_channels(argb: u32) -> [f32; 4] {
    let alpha = ((argb >> 24) & 0xff) as f32 / 255.0;
    let red = ((argb >> 16) & 0xff) as f32 / 255.0;
    let green = ((argb >> 8) & 0xff) as f32 / 255.0;
    let blue = (argb & 0xff) as f32 / 255.0;
    [red, green, blue, alpha]
}

/// Converts display-space RGB bytes into normalized opaque RGBA channels.
fn rgb_channels(red: u8, green: u8, blue: u8) -> [f32; 4] {
    [
        f32::from(red) / 255.0,
        f32::from(green) / 255.0,
        f32::from(blue) / 255.0,
        1.0,
    ]
}

/// Builds a centered quad mesh with display-space corner colors.
pub(crate) fn build_gradient_quad(width: f32, height: f32, colors: &UiGradientCorners) -> Mesh {
    let half_width = width / 2.0;
    let half_height = height / 2.0;
    let positions = vec![
        [-half_width, -half_height, 0.0],
        [half_width, -half_height, 0.0],
        [half_width, half_height, 0.0],
        [-half_width, half_height, 0.0],
    ];
    let vertex_colors = vec![
        colors.lower_left,
        colors.lower_right,
        colors.upper_right,
        colors.upper_left,
    ];

    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vertex_colors)
    .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]))
}

/// Builds gradient rectangles in submission order in top-left logical UI coordinates.
pub fn build_gradient_rects(rects: &[UiGradientRect]) -> Mesh {
    let mut positions = Vec::new();
    let mut vertex_colors = Vec::new();
    let mut indices = Vec::new();

    for rect in rects {
        if positions.len() > u32::MAX as usize - 3 {
            break;
        }
        let Ok(base) = u32::try_from(positions.len()) else {
            break;
        };
        let bottom = -(rect.y + rect.height);
        let top = -rect.y;
        positions.extend_from_slice(&[
            [rect.x, bottom, 0.0],
            [rect.x + rect.width, bottom, 0.0],
            [rect.x + rect.width, top, 0.0],
            [rect.x, top, 0.0],
        ]);
        vertex_colors.extend_from_slice(&[
            rect.colors.lower_left,
            rect.colors.lower_right,
            rect.colors.upper_right,
            rect.colors.upper_left,
        ]);
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vertex_colors)
    .with_inserted_indices(Indices::U32(indices))
}

mod draw;
