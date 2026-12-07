//! Fixed-frame UI visual effects live here.
//!
//! Menu renderers attach components that describe visibility or color cadence.
//! The shared fixed-frame system advances each entity independently while the
//! entity exists. Domain state remains outside this module.

use crate::color::UiColorMaterial;
use bevy::prelude::*;

/// Toggles entity visibility at a fixed menu-frame interval.
#[derive(Component, Debug, Clone, Copy)]
pub struct UiVisibilityBlink {
    /// Frames spent in each visibility phase at the fixed menu cadence.
    interval_frames: u32,
    /// Fixed menu frames elapsed since this component was inserted.
    frame: u32,
    /// Whether phase zero uses inherited visibility.
    starts_visible: bool,
}

impl UiVisibilityBlink {
    /// Creates a visibility blink with a nonzero fixed-frame interval.
    pub fn new(interval_frames: u32, starts_visible: bool) -> Self {
        Self {
            interval_frames: interval_frames.max(1),
            frame: 0,
            starts_visible,
        }
    }
}

/// Alternates a color material between two colors at a fixed-frame interval.
#[derive(Component, Debug, Clone)]
pub struct UiColorBlink {
    /// Colors used by phase zero and phase one.
    colors: [Color; 2],
    /// Frames spent on each color at the fixed menu cadence.
    interval_frames: u32,
    /// Fixed menu frames elapsed since this component was inserted.
    frame: u32,
}

impl UiColorBlink {
    /// Creates a material-color blink with a nonzero fixed-frame interval.
    pub fn new(colors: [Color; 2], interval_frames: u32) -> Self {
        Self {
            colors,
            interval_frames: interval_frames.max(1),
            frame: 0,
        }
    }
}

/// Advances visibility and material-color effects during runtime [`FixedUpdate`].
pub(crate) fn ui_update_frame_effects(
    mut visibility_effects: Query<(&mut UiVisibilityBlink, &mut Visibility)>,
    mut color_effects: Query<(&mut UiColorBlink, &MeshMaterial2d<UiColorMaterial>)>,
    mut materials: ResMut<Assets<UiColorMaterial>>,
) {
    for (mut effect, mut visibility) in &mut visibility_effects {
        let phase_zero = (effect.frame / effect.interval_frames).is_multiple_of(2);
        let visible = phase_zero == effect.starts_visible;
        visibility.set_if_neq(if visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        effect.frame = effect.frame.wrapping_add(1);
    }

    for (mut effect, material_handle) in &mut color_effects {
        let phase = usize::from(!(effect.frame / effect.interval_frames).is_multiple_of(2));
        if let Some(color) = effect.colors.get(phase) {
            if let Some(mut material) = materials.get_mut(&material_handle.0) {
                // Writes re-prepare the material, so only phase changes write.
                if material.color != *color {
                    material.color = *color;
                }
            }
        }
        effect.frame = effect.frame.wrapping_add(1);
    }
}
