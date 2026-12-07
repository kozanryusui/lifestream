//! Authored UI point types live here.

use super::*;

impl UiPointCoordinates for LogicalUiPoint {
    fn logical_point(&self) -> LogicalUiPoint {
        *self
    }
}

/// Displacement authored in `640x480` high-resolution UI pixels.
#[derive(Debug, Clone, Copy)]
pub struct UiDeltaHighRes {
    /// Horizontal displacement in high-resolution pixels.
    pub x: f32,
    /// Vertical displacement in high-resolution pixels.
    pub y: f32,
}

impl UiDeltaHighRes {
    /// Creates a high-resolution displacement from integer or fractional values.
    pub fn new<X: UiScalar, Y: UiScalar>(x: X, y: Y) -> Self {
        Self {
            x: x.ui_scalar(),
            y: y.ui_scalar(),
        }
    }
}

impl UiDeltaCoordinates for UiDeltaHighRes {
    fn logical_delta(&self) -> (f32, f32) {
        (self.x / 2.0, self.y / 2.0)
    }
}

/// Point authored in `640x480` high-resolution UI pixels.
#[derive(Debug, Clone, Copy)]
pub struct UiPointHighRes {
    /// X coordinate in high-resolution pixels.
    pub x: f32,
    /// Y coordinate in high-resolution pixels.
    pub y: f32,
}

impl UiPointHighRes {
    /// Creates a high-resolution point from integer or fractional values.
    pub fn new<X: UiScalar, Y: UiScalar>(x: X, y: Y) -> Self {
        Self {
            x: x.ui_scalar(),
            y: y.ui_scalar(),
        }
    }
}

impl UiPointCoordinates for UiPointHighRes {
    fn logical_point(&self) -> LogicalUiPoint {
        LogicalUiPoint {
            x: self.x / 2.0,
            y: self.y / 2.0,
        }
    }
}

/// Point authored in `320x240` low-resolution UI pixels.
#[derive(Debug, Clone, Copy)]
pub struct UiPointLowRes {
    /// X coordinate in low-resolution pixels.
    pub x: f32,
    /// Y coordinate in low-resolution pixels.
    pub y: f32,
}

impl UiPointLowRes {
    /// Creates a low-resolution point from integer or fractional values.
    pub fn new<X: UiScalar, Y: UiScalar>(x: X, y: Y) -> Self {
        Self {
            x: x.ui_scalar(),
            y: y.ui_scalar(),
        }
    }
}

impl UiPointCoordinates for UiPointLowRes {
    fn logical_point(&self) -> LogicalUiPoint {
        LogicalUiPoint {
            x: self.x,
            y: self.y,
        }
    }
}
