//! UI data parsers.
//!
//! - [`WindowBin`] — reads and writes `window.bin`, the glyph width table
//!   of field dialogs, menus, and battle messages.
//! - [`BorderPiece`] — window border rectangles in the `btl_win` atlases.
mod border;
mod window;

pub use border::{AtlasRect, BorderPiece};
pub use window::{GlyphMetrics, WindowBin};
