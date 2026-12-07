//! Authored UI size types live here.

use super::*;

/// Size authored in `640x480` high-resolution UI pixels.
#[derive(Debug, Clone, Copy)]
pub struct UiSizeHighRes {
    /// Width in high-resolution pixels.
    pub width: f32,
    /// Height in high-resolution pixels.
    pub height: f32,
}

impl UiSizeHighRes {
    /// Creates a high-resolution size from integer or fractional values.
    pub fn new<W: UiScalar, H: UiScalar>(width: W, height: H) -> Self {
        Self {
            width: width.ui_scalar(),
            height: height.ui_scalar(),
        }
    }
}

impl UiSizeDimensions for UiSizeHighRes {
    fn logical_size(&self) -> LogicalUiSize {
        LogicalUiSize {
            width: self.width / 2.0,
            height: self.height / 2.0,
        }
    }
}

/// Size authored in `320x240` low-resolution UI pixels.
#[derive(Debug, Clone, Copy)]
pub struct UiSizeLowRes {
    /// Width in low-resolution pixels.
    pub width: f32,
    /// Height in low-resolution pixels.
    pub height: f32,
}

impl UiSizeLowRes {
    /// Creates a low-resolution size from integer or fractional values.
    pub fn new<W: UiScalar, H: UiScalar>(width: W, height: H) -> Self {
        Self {
            width: width.ui_scalar(),
            height: height.ui_scalar(),
        }
    }
}

impl UiSizeDimensions for UiSizeLowRes {
    fn logical_size(&self) -> LogicalUiSize {
        LogicalUiSize {
            width: self.width,
            height: self.height,
        }
    }
}
