//! UI consumers derive presentation settings from persistent game memory.
//!
//! The text stream receives its speed before advancing. This also applies
//! settings restored by loading a save without visiting the Config screen.

use crate::{
    gradient::{build_gradient_quad, UiGradientCorners},
    text::stream::TextSpeed,
    window::{UiWindow, UiWindowBackground},
};
use lifestream_app::game::GameMemory;

use bevy::prelude::*;

/// Keeps caller-owned preview colors authoritative until the window is removed.
#[derive(Component)]
pub struct FixedWindowColors;

/// Refreshes ordinary window backgrounds from memory before rendering.
pub(super) fn apply_window_colors(
    memory: Res<GameMemory>,
    mut windows: Query<(&mut UiWindow, &Children), Without<FixedWindowColors>>,
    backgrounds: Query<&Mesh2d, With<UiWindowBackground>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let colors = memory.memory.window_corner_colors();
    for (mut window, children) in &mut windows {
        if &window.colors == colors {
            continue;
        }
        window.colors = colors.clone();
        for child in children {
            if let Ok(handle) = backgrounds.get(*child) {
                if let Some(mut mesh) = meshes.get_mut(&handle.0) {
                    *mesh = build_gradient_quad(
                        window.width - 4.0,
                        window.height - 4.0,
                        &UiGradientCorners::from_window_colors(colors),
                    );
                }
            }
        }
    }
}

/// Resolves saved text speed after dialog messages and before glyph streaming.
pub fn apply_text_speed(memory: Res<GameMemory>, mut speed: ResMut<TextSpeed>) {
    let raw = memory.memory.config().settings.message_speed;
    let (credits, cost) = if raw < 0x80 {
        ((u16::from(0x80u8) - u16::from(raw)) / 32 + 2, 1)
    } else {
        (2, (u16::from(raw) - 0x80) / 32 + 1)
    };
    speed.chars_per_tick = f32::from(credits);
    speed.cost_per_char = f32::from(cost);
}
