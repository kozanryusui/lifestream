//! Window rectangle interpolation geometry lives here.
//!
//! The elapsed-time system delegates pure rectangle, border-size, border-
//! position, and chrome-depth calculations to this module.

use crate::{geometry::LogicalUiRect, resources::GuiResources, window::UiWindowLayer};

use lifestream_formats::ui::BorderPiece;

/// Interpolates logical rectangle fields independently.
pub(super) fn interpolate_rect(
    from: &LogicalUiRect,
    to: &LogicalUiRect,
    progress: f32,
) -> LogicalUiRect {
    LogicalUiRect {
        x: from.x + (to.x - from.x) * progress,
        y: from.y + (to.y - from.y) * progress,
        width: from.width + (to.width - from.width) * progress,
        height: from.height + (to.height - from.height) * progress,
    }
}

/// Returns border size and center in window-local logical pixels.
pub(super) fn border_geometry(
    gui: &GuiResources,
    piece: &BorderPiece,
    window_width: f32,
    window_height: f32,
) -> (f32, f32, f32, f32) {
    let (piece_width, piece_height) = gui.window_bin.size(piece);
    let (left_width, _) = gui.window_bin.size(&BorderPiece::TopLeft);
    let (right_width, _) = gui.window_bin.size(&BorderPiece::TopRight);
    let (_, top_height) = gui.window_bin.size(&BorderPiece::TopLeft);
    let (_, bottom_height) = gui.window_bin.size(&BorderPiece::BottomLeft);
    let horizontal = (window_width - left_width - right_width).max(0.0);
    let vertical = (window_height - top_height - bottom_height).max(0.0);
    let left = -window_width / 2.0;
    let bottom = -window_height / 2.0;
    match piece {
        BorderPiece::TopLeft => (
            piece_width,
            piece_height,
            left + piece_width / 2.0,
            window_height / 2.0 - piece_height / 2.0,
        ),
        BorderPiece::TopRight => (
            piece_width,
            piece_height,
            window_width / 2.0 - piece_width / 2.0,
            window_height / 2.0 - piece_height / 2.0,
        ),
        BorderPiece::BottomLeft => (
            piece_width,
            piece_height,
            left + piece_width / 2.0,
            bottom + piece_height / 2.0,
        ),
        BorderPiece::BottomRight => (
            piece_width,
            piece_height,
            window_width / 2.0 - piece_width / 2.0,
            bottom + piece_height / 2.0,
        ),
        BorderPiece::TopEdge => (
            horizontal,
            piece_height,
            left + left_width + horizontal / 2.0,
            window_height / 2.0 - piece_height / 2.0,
        ),
        BorderPiece::BottomEdge => (
            horizontal,
            piece_height,
            left + left_width + horizontal / 2.0,
            bottom + piece_height / 2.0,
        ),
        BorderPiece::LeftEdge => (
            piece_width,
            vertical,
            left + piece_width / 2.0,
            bottom + bottom_height + vertical / 2.0,
        ),
        BorderPiece::RightEdge => (
            piece_width,
            vertical,
            window_width / 2.0 - piece_width / 2.0,
            bottom + bottom_height + vertical / 2.0,
        ),
    }
}

/// Returns the chrome-local depth for a border role.
pub(super) fn border_z(piece: &BorderPiece) -> f32 {
    match piece {
        BorderPiece::TopLeft
        | BorderPiece::TopRight
        | BorderPiece::BottomLeft
        | BorderPiece::BottomRight => UiWindowLayer::BorderCorner.z(),
        BorderPiece::TopEdge
        | BorderPiece::BottomEdge
        | BorderPiece::LeftEdge
        | BorderPiece::RightEdge => UiWindowLayer::BorderEdge.z(),
    }
}
