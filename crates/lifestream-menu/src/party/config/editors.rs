//! Nested Config color previews and volume sliders live here.

use super::{
    render::slider,
    state::{ConfigMenuState, Focus},
};
use crate::art::MenuContext;
use crate::party::config::layout;
use lifestream_app::preferences::Preferences;
use lifestream_ui::{
    animation::UiVisibilityAnimation,
    canvas::UiCanvas,
    handles::UiScreenHandle,
    resources::{FontColor, NumberColor},
    settings::FixedWindowColors,
    window::UiWindowId,
    NumberFormat, UiPointHighRes, WindowMode,
};

use bevy::prelude::*;
use lifestream_formats::WindowCornerColors;
use lifestream_state::FF7Memory;
use std::time::Duration;

/// Draws color previews and the active sound or component popup.
pub(super) fn draw(
    ctx: &mut MenuContext,
    canvas: &UiCanvas,
    root: Entity,
    state: &ConfigMenuState,
    memory: &FF7Memory,
    preferences: &Preferences,
    z: f32,
) {
    let screen = UiScreenHandle { root };
    ctx.ui.spawn_screen_window_with_colors(
        ctx.commands,
        &screen,
        UiWindowId::Party { depth: 5 },
        layout::COLOR_PREVIEW_WINDOW,
        WindowMode::Normal,
        &state.colors,
        FixedWindowColors,
    );
    match state.focus {
        Focus::Corner | Focus::Component => {
            let color = *state.colors.get(state.corner.index());
            let swatch = WindowCornerColors {
                upper_left: color,
                upper_right: color,
                lower_left: color,
                lower_right: color,
            };
            if state.focus == Focus::Component {
                ctx.ui.spawn_screen_window_with_colors(
                    ctx.commands,
                    &screen,
                    UiWindowId::Party { depth: 5 },
                    layout::CORNER_SWATCH_WINDOW,
                    WindowMode::Normal,
                    &swatch,
                    FixedWindowColors,
                );
            }
            let cursor = ctx.ui.hand_cursor(
                ctx.commands,
                canvas,
                (),
                UiPointHighRes::new(
                    216 + 102 * (state.corner.index() % 2),
                    59 + 42 * (state.corner.index() / 2),
                ),
                z + 2.0,
            );
            if state.focus == Focus::Component {
                ctx.commands
                    .entity(cursor.hand)
                    .insert(UiVisibilityAnimation::blinking(Duration::from_secs_f32(
                        2.0 / 60.0,
                    )));
                ctx.ui.spawn_screen_window_with_colors(
                    ctx.commands,
                    &screen,
                    UiWindowId::Party { depth: 5 },
                    layout::COLOR_COMPONENT_WINDOW,
                    WindowMode::Normal,
                    memory.window_corner_colors(),
                    (),
                );
                for (row, (name, value)) in [("R", color.r), ("G", color.g), ("B", color.b)]
                    .into_iter()
                    .enumerate()
                {
                    let y = 122 + 26 * row as i16;
                    ctx.ui.label(
                        ctx.commands,
                        canvas,
                        name,
                        match row {
                            0 => FontColor::Red,
                            1 => FontColor::Green,
                            _ => FontColor::Blue,
                        },
                        UiPointHighRes::new(277, y + 4),
                        z + 2.0,
                        1.0,
                    );
                    ctx.ui.number(
                        ctx.commands,
                        canvas,
                        u32::from(value),
                        NumberFormat::digits(3),
                        NumberColor::Normal,
                        UiPointHighRes::new(309, y + 4),
                        z + 2.0,
                    );
                    slider(
                        ctx.commands,
                        ctx.ui,
                        canvas,
                        354,
                        y,
                        268,
                        i16::from(value),
                        z + 2.0,
                    );
                }
                ctx.ui.hand_cursor(
                    ctx.commands,
                    canvas,
                    (),
                    UiPointHighRes::new(226, 123 + 26 * state.component.index()),
                    z + 3.0,
                );
            }
        }
        Focus::Sound => {
            ctx.ui.spawn_screen_window_with_colors(
                ctx.commands,
                &screen,
                UiWindowId::Party { depth: 5 },
                layout::SOUND_VOLUME_WINDOW,
                WindowMode::Normal,
                memory.window_corner_colors(),
                (),
            );
            for (row, value) in [preferences.music_volume, preferences.effects_volume]
                .into_iter()
                .enumerate()
            {
                let y = 126 + row as i16 * 38;
                let sprite = ctx.art.config_sound_icons[row].clone();
                ctx.ui.atlas_sprite(
                    ctx.commands,
                    canvas,
                    &sprite,
                    UiPointHighRes::new(272, if row == 0 { 116 } else { 152 }),
                    z + 2.0,
                );
                slider(
                    ctx.commands,
                    ctx.ui,
                    canvas,
                    354,
                    y,
                    214,
                    2 * i16::from(value),
                    z + 2.0,
                );
                ctx.ui.number(
                    ctx.commands,
                    canvas,
                    u32::from(value),
                    NumberFormat::digits(3),
                    NumberColor::Normal,
                    UiPointHighRes::new(313, y + 4),
                    z + 3.0,
                );
            }
            ctx.ui.hand_cursor(
                ctx.commands,
                canvas,
                (),
                UiPointHighRes::new(224, 126 + 38 * state.sound.index()),
                z + 3.0,
            );
        }
        _ => {}
    }
}
