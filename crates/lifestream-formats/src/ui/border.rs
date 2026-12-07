//! Pixel rectangles of the window border pieces in the `btl_win` atlases.
//!
//! The PC game draws window borders from `btl_win_l.tex` and
//! `btl_win_h.tex`, or from `btl_win_c_l.tex` and `btl_win_c_h.tex` in
//! graphics mode 2. The border renderers
//! hold the rectangles as fixed UV values; [`BorderPiece`] lists them.

/// A pixel rectangle within an atlas image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AtlasRect {
    /// X offset in pixels.
    pub x: usize,
    /// Y offset in pixels.
    pub y: usize,
    /// Width in pixels.
    pub w: usize,
    /// Height in pixels.
    pub h: usize,
}

/// Identifies one piece of the 9-slice window border.
///
/// Each variant maps to a fixed rectangle in the border atlas
/// (rows 224 to 255). Use [`BorderPiece::atlas_rect`] to get the
/// pixel coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BorderPiece {
    /// Top horizontal edge tile (tiled to fill width).
    TopEdge,
    /// Bottom horizontal edge tile (tiled to fill width).
    BottomEdge,
    /// Left vertical edge tile (tiled to fill height).
    LeftEdge,
    /// Right vertical edge tile (tiled to fill height).
    RightEdge,
    /// Top-left corner.
    TopLeft,
    /// Top-right corner.
    TopRight,
    /// Bottom-left corner.
    BottomLeft,
    /// Bottom-right corner.
    BottomRight,
}

impl BorderPiece {
    /// Returns the lo-res atlas pixel rectangle for this border piece.
    ///
    /// Coordinates are derived from the hardcoded UV values in the
    /// original `field_window_render_border_lores` renderer at `006ef54a`.
    /// These map into rows 224 to 255 of the unsplit `btl_win` atlas.
    pub fn atlas_rect(&self) -> AtlasRect {
        match self {
            Self::TopEdge => AtlasRect {
                x: 0,
                y: 224,
                w: 8,
                h: 4,
            },
            Self::BottomEdge => AtlasRect {
                x: 16,
                y: 236,
                w: 8,
                h: 4,
            },
            Self::LeftEdge => AtlasRect {
                x: 0,
                y: 236,
                w: 4,
                h: 8,
            },
            Self::RightEdge => AtlasRect {
                x: 28,
                y: 240,
                w: 4,
                h: 8,
            },
            Self::TopLeft => AtlasRect {
                x: 0,
                y: 232,
                w: 4,
                h: 4,
            },
            Self::TopRight => AtlasRect {
                x: 12,
                y: 232,
                w: 4,
                h: 4,
            },
            Self::BottomLeft => AtlasRect {
                x: 16,
                y: 228,
                w: 4,
                h: 4,
            },
            Self::BottomRight => AtlasRect {
                x: 28,
                y: 228,
                w: 4,
                h: 4,
            },
        }
    }

    /// Returns the hi-res atlas pixel rectangle for this border piece.
    ///
    /// Coordinates are derived from the UV values in the DotEmu
    /// `field_window_render_border_hires` renderer at `006e97e0`.
    /// These map into `btl_win_c_h.tex` (rows 192-255). Piece sizes
    /// are 2x the lo-res variants.
    pub fn hires_atlas_rect(&self) -> AtlasRect {
        match self {
            Self::TopEdge => AtlasRect {
                x: 0,
                y: 192,
                w: 16,
                h: 8,
            },
            Self::BottomEdge => AtlasRect {
                x: 32,
                y: 216,
                w: 16,
                h: 8,
            },
            Self::LeftEdge => AtlasRect {
                x: 0,
                y: 224,
                w: 8,
                h: 16,
            },
            Self::RightEdge => AtlasRect {
                x: 56,
                y: 224,
                w: 8,
                h: 16,
            },
            Self::TopLeft => AtlasRect {
                x: 0,
                y: 208,
                w: 8,
                h: 8,
            },
            Self::TopRight => AtlasRect {
                x: 24,
                y: 208,
                w: 8,
                h: 8,
            },
            Self::BottomLeft => AtlasRect {
                x: 32,
                y: 200,
                w: 8,
                h: 8,
            },
            Self::BottomRight => AtlasRect {
                x: 56,
                y: 200,
                w: 8,
                h: 8,
            },
        }
    }
}
