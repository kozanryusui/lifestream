//! Authored UI rect types live here.

use super::*;

/// Converts a rectangle from its authored resolution into logical UI pixels.
pub trait UiRectCoordinates {
    /// Returns the rectangle in the `320x240` logical coordinate space.
    fn logical_rect(&self) -> LogicalUiRect;
}

/// Rectangle authored in `640x480` high-resolution UI pixels.
#[derive(Debug, Clone, Copy)]
pub struct UiRectHighRes {
    /// Signed X coordinate in high-resolution pixels from a top-left origin.
    pub x: i16,
    /// Signed Y coordinate in high-resolution pixels from a top-left origin.
    pub y: i16,
    /// Width in high-resolution pixels.
    pub width: u16,
    /// Height in high-resolution pixels.
    pub height: u16,
}

impl UiRectHighRes {
    /// Creates a high-resolution rectangle from integer values.
    pub const fn new(x: i16, y: i16, width: u16, height: u16) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
}

impl UiRectCoordinates for UiRectHighRes {
    fn logical_rect(&self) -> LogicalUiRect {
        LogicalUiRect {
            x: f32::from(self.x) / 2.0,
            y: f32::from(self.y) / 2.0,
            width: f32::from(self.width) / 2.0,
            height: f32::from(self.height) / 2.0,
        }
    }
}

/// Rectangle authored in `320x240` low-resolution UI pixels.
#[derive(Debug, Clone, Copy)]
pub struct UiRectLowRes {
    /// X coordinate in low-resolution pixels from a top-left origin.
    pub x: f32,
    /// Y coordinate in low-resolution pixels from a top-left origin.
    pub y: f32,
    /// Width in low-resolution pixels.
    pub width: f32,
    /// Height in low-resolution pixels.
    pub height: f32,
}

impl UiRectLowRes {
    /// Creates a low-resolution rectangle from integer or fractional values.
    pub fn new<X: UiScalar, Y: UiScalar, W: UiScalar, H: UiScalar>(
        x: X,
        y: Y,
        width: W,
        height: H,
    ) -> Self {
        Self {
            x: x.ui_scalar(),
            y: y.ui_scalar(),
            width: width.ui_scalar(),
            height: height.ui_scalar(),
        }
    }
}

impl UiRectCoordinates for UiRectLowRes {
    fn logical_rect(&self) -> LogicalUiRect {
        LogicalUiRect {
            x: self.x,
            y: self.y,
            width: self.width,
            height: self.height,
        }
    }
}
