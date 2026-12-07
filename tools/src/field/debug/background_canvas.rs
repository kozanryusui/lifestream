//! Stores RGBA output pixels for field background exports.

/// Owns an export canvas centered in logical field pixels.
pub(super) struct Canvas {
    /// Canvas width in pixels.
    pub(super) width: usize,
    /// Canvas height in pixels.
    pub(super) height: usize,
    /// Row-major RGBA bytes owned by this canvas.
    pub(super) data: Vec<u8>,
}

impl Canvas {
    /// Allocates an opaque-black canvas with the requested pixel dimensions.
    pub(super) fn new(width: usize, height: usize) -> Self {
        let mut blank = vec![0; width * height * 4];
        for i in 0..blank.len() / 4 {
            blank[4 * i + 3] = 255;
        }

        Canvas {
            width,
            height,
            data: blank,
        }
    }

    /// Returns the horizontal center in pixels.
    pub(super) fn center_x(&self) -> usize {
        self.width / 2
    }

    /// Returns the vertical center in pixels.
    pub(super) fn center_y(&self) -> usize {
        self.height / 2
    }
}
