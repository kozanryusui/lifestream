//! Reveals opening and closing windows as a centered, clipped frame.
//!
//! Window animations write [`UiWindowReveal`] on a window root. The frame and
//! background shrink to the revealed size around the root, while the content
//! keeps its full-size layout and is clipped to the same rectangle through
//! [`UiClipRect`]. This follows the field dialog renderer, which draws the
//! border at the animated size and clips text to it.

use super::rect::{rebuild_chrome, ChromeBackgrounds, ChromeBorders};
use crate::{clip::UiClipRect, resources::GuiResources, window::UiWindow};

use bevy::prelude::*;

/// Smallest revealed width and height in logical UI pixels while a window shows.
///
/// The field dialog animation clamps its animated size to at least 8 pixels.
const MINIMUM_REVEAL: f32 = 8.0;

/// Reveals a window root at a fraction of its full size.
///
/// Window animations insert and update it; [`ui_apply_window_reveal`] presents it
/// and removes it at full size. Progress zero hides the window.
#[derive(Component, Debug, Clone, Copy)]
pub struct UiWindowReveal {
    /// Revealed fraction of the full width and height, from zero through one.
    pub progress: f32,
}

/// Presents window reveals in [`PostUpdate`] before clip tagging.
///
/// A reveal below one resizes the chrome to the revealed size and clips the
/// window to it. A full reveal restores the full chrome, removes the clip and
/// removes the reveal.
pub fn ui_apply_window_reveal(
    mut commands: Commands,
    gui: Res<GuiResources>,
    mut meshes: ResMut<Assets<Mesh>>,
    windows: Query<(Entity, &UiWindow, &UiWindowReveal, &Children), Changed<UiWindowReveal>>,
    backgrounds: ChromeBackgrounds,
    mut borders: ChromeBorders,
) {
    for (entity, window, reveal, children) in &windows {
        let progress = if reveal.progress.is_finite() {
            reveal.progress.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let full = Vec2::new(window.width, window.height).max(Vec2::ZERO);
        let size = if progress >= 1.0 {
            full
        } else if progress <= 0.0 {
            Vec2::ZERO
        } else {
            (full * progress).max(Vec2::splat(MINIMUM_REVEAL)).min(full)
        };
        rebuild_chrome(
            &gui,
            &mut meshes,
            window,
            children,
            size.x,
            size.y,
            &backgrounds,
            &mut borders,
        );
        if progress >= 1.0 {
            commands
                .entity(entity)
                .remove::<(UiClipRect, UiWindowReveal)>();
        } else {
            commands.entity(entity).insert(UiClipRect {
                size,
                offset: Vec2::ZERO,
            });
        }
    }
}
