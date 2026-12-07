//! Resolution-aware UI geometry lives here.
//!
//! Client modules provide coordinates in their authored resolution. The UI
//! boundary converts them to the `320x240` logical coordinate space before
//! constructing transforms, meshes, or components.

/// Canonical rectangle in logical UI pixels.
#[derive(Debug, Clone, Copy)]
pub struct LogicalUiRect {
    /// X coordinate from the top-left logical viewport origin.
    pub(crate) x: f32,
    /// Y coordinate from the top-left logical viewport origin.
    pub(crate) y: f32,
    /// Width in logical UI pixels.
    pub(crate) width: f32,
    /// Height in logical UI pixels.
    pub(crate) height: f32,
}

/// Canonical point in logical UI pixels.
#[derive(Debug, Clone, Copy)]
pub struct LogicalUiPoint {
    /// X coordinate from the active top-left origin.
    pub(crate) x: f32,
    /// Y coordinate from the active top-left origin.
    pub(crate) y: f32,
}

/// Canonical size in logical UI pixels.
#[derive(Debug, Clone, Copy)]
pub struct LogicalUiSize {
    /// Width in logical UI pixels.
    pub(crate) width: f32,
    /// Height in logical UI pixels.
    pub(crate) height: f32,
}

/// Converts a point from its authored resolution into logical UI pixels.
pub trait UiPointCoordinates {
    /// Returns the point in the `320x240` logical coordinate space.
    fn logical_point(&self) -> LogicalUiPoint;
}

/// Converts ergonomic integer and fractional coordinate inputs into `f32`.
pub trait UiScalar {
    /// Returns the coordinate as `f32` without applying resolution scaling.
    fn ui_scalar(self) -> f32;
}

impl UiScalar for i16 {
    fn ui_scalar(self) -> f32 {
        f32::from(self)
    }
}

impl UiScalar for u16 {
    fn ui_scalar(self) -> f32 {
        f32::from(self)
    }
}

impl UiScalar for i32 {
    fn ui_scalar(self) -> f32 {
        self as f32
    }
}

impl UiScalar for u32 {
    fn ui_scalar(self) -> f32 {
        self as f32
    }
}

impl UiScalar for usize {
    fn ui_scalar(self) -> f32 {
        self as f32
    }
}

impl UiScalar for f32 {
    fn ui_scalar(self) -> f32 {
        self
    }
}

/// Converts a size from its authored resolution into logical UI pixels.
pub trait UiSizeDimensions {
    /// Returns the size in the `320x240` logical coordinate space.
    fn logical_size(&self) -> LogicalUiSize;
}

/// Converts a displacement from its authored resolution into logical UI pixels.
pub trait UiDeltaCoordinates {
    /// Returns the displacement in logical UI pixels.
    fn logical_delta(&self) -> (f32, f32);
}

mod point;
mod rect;
mod size;

pub use point::{UiDeltaHighRes, UiPointHighRes, UiPointLowRes};
pub use rect::{UiRectCoordinates, UiRectHighRes, UiRectLowRes};
pub use size::{UiSizeHighRes, UiSizeLowRes};
