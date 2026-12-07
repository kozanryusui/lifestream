//! Generic chrome-bearing UI windows live here.
//!
//! This module owns window identity, layout policy, entity construction,
//! runtime operations, drawable content surfaces, and toolkit methods.
//! Field-dialog policy remains in the
//! parent [`crate::dialog`] module.

mod depth;
mod entity;
mod layout;
mod operations;
mod state;
mod surface;
mod toolkit;

pub(crate) use depth::ui_apply_window_depth;
pub use depth::UiWindowDepth;
pub use layout::UiWindowId;
pub(crate) use state::UiWindowBackground;
pub use state::{UiWindow, UiWindowBorderPiece, UiWindowContentRoot, UiWindowInitialPhase};
pub use surface::UiWindowSurface;

pub use entity::spawn_window;
pub(super) use layout::{clamp_window_position, window_root_translation, UiWindowLayer};
pub(super) use operations::{force_window_open, move_window, restyle_window};
pub use state::SpawnedUiWindow;
