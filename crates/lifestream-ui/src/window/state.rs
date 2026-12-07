//! Generic UI window state and marker components live here.
//!
//! These types describe window roots, chrome children, content roots,
//! and the visual phase selected during construction.

use crate::animation::WindowPhase;
use lifestream_types::WindowMode;

use bevy::prelude::*;
use lifestream_formats::{ui::BorderPiece, WindowCornerColors};

/// Entity pair created for a UI-internal generic window spawn.
#[derive(Debug, Clone, Copy)]
pub struct SpawnedUiWindow {
    /// Root entity that owns window chrome and animation.
    pub root: Entity,
    /// Child entity where caller-owned content should be attached.
    pub content_root: Entity,
}

/// Selects the visual phase for a newly spawned [`UiWindow`].
#[derive(Debug, Clone, Copy)]
pub enum UiWindowInitialPhase {
    /// Starts the root hidden behind a zero reveal and enters [`WindowPhase::Opening`].
    Opening,
    /// Starts the root fully shown and enters [`WindowPhase::Open`].
    Open,
}

impl UiWindowInitialPhase {
    /// Returns the [`WindowPhase`] component inserted on the window root.
    pub(super) fn window_phase(&self) -> WindowPhase {
        match self {
            Self::Opening => WindowPhase::Opening,
            Self::Open => WindowPhase::Open,
        }
    }
}

/// Generic chrome-bearing UI window root.
///
/// The component owns geometry and display mode for a window in logical UI
/// pixels. Content-specific systems attach children under
/// [`UiWindowContentRoot`] instead of owning the chrome.
#[derive(Component, Debug, Clone)]
pub struct UiWindow {
    /// Width in logical UI pixels.
    pub width: f32,
    /// Height in logical UI pixels.
    pub height: f32,
    /// Current display mode.
    pub mode: WindowMode,
    /// Savemap display-space colors used when rebuilding background geometry.
    pub colors: WindowCornerColors,
}

/// Child anchor for non-chrome content attached to a [`UiWindow`].
#[derive(Component, Debug, Clone, Copy)]
pub struct UiWindowContentRoot;

/// Marker component for the background gradient quad child entity.
#[derive(Component, Debug)]
pub struct UiWindowBackground;

/// Marker component for border-piece child entities.
#[derive(Component, Debug)]
pub struct UiWindowBorderPiece {
    /// Atlas border role that determines size and placement during rectangle animation.
    pub(crate) piece: BorderPiece,
}
