//! Constructs gil and scrolling drop result panels.
//!
//! The result screen owns retained offered and selected columns, capacity
//! feedback, the cursor and transition fade. Rendering supplies their values.

use super::super::{ResultCursor, ResultFade, ResultLabel, ResultNumber, ResultWindow, UnitMark};
use bevy::prelude::*;
use lifestream_app::game::GameMemory;
use lifestream_render::layer::UiPlane;
use lifestream_ui::{
    camera::{UI_HEIGHT, UI_WIDTH},
    canvas::UiCanvas,
    UiSizeLowRes,
};
use lifestream_ui::{
    geometry::UiRectLowRes, handles::UiScreenHandle, resources::FontColor,
    text::mutable::UiTextFit, window::UiWindowId, LifestreamUi, UiPointLowRes, WindowMode,
};

/// Builds loot windows and transition graphics beneath the result screen.
pub(super) fn spawn(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    screen: &UiScreenHandle,
    game: &GameMemory,
    canvas: &UiCanvas,
    drops: bool,
) {
    let header = ui.spawn_screen_window_with_colors(
        commands,
        screen,
        UiWindowId::Reward { depth: 10 },
        UiRectLowRes::new(0.0, 0.0, 320.0, 35.0),
        WindowMode::Normal,
        game.memory.window_corner_colors(),
        ResultWindow::Loot,
    );
    let label = ui.mutable_label(
        commands,
        &header.surface,
        "",
        FontColor::White,
        UiPointLowRes::new(14.0, 13.0),
        1.0,
        1.0,
    );
    commands
        .entity(label.root)
        .insert(ResultLabel::Heading { loot: true });
    for owned in [false, true] {
        let pane = ui.spawn_screen_window_with_colors(
            commands,
            screen,
            UiWindowId::Reward {
                depth: if owned { 10 } else { 11 },
            },
            UiRectLowRes::new(
                if owned { 141.0 } else { 0.0 },
                35.0,
                if owned { 179.0 } else { 176.0 },
                26.0,
            ),
            WindowMode::Normal,
            game.memory.window_corner_colors(),
            ResultWindow::Loot,
        );
        let label = ui.mutable_label(
            commands,
            &pane.surface,
            "",
            FontColor::White,
            UiPointLowRes::new(if owned { 48.0 } else { 27.0 }, 7.0),
            1.0,
            1.0,
        );
        commands.entity(label.root).insert(ResultLabel::Kernel {
            entry: if owned { 0x19 } else { 0x18 },
        });
        super::digit_root(
            commands,
            &pane.surface,
            UiPointLowRes::new(if owned { 94.0 } else { 98.0 }, 8.0),
            if owned {
                ResultNumber::GilOwned
            } else {
                ResultNumber::GilRemaining
            },
            // The "G" sits at native x 141 after remaining gil and 296 after owned gil.
            Some((
                UnitMark::Gil,
                Vec2::new(if owned { 61.0 } else { 43.0 }, 0.0),
            )),
        );
    }
    for selected in [false, true] {
        if !drops && selected {
            continue;
        }
        let pane = ui.spawn_screen_window_with_colors(
            commands,
            screen,
            UiWindowId::Reward {
                depth: if selected { 10 } else { 11 },
            },
            UiRectLowRes::new(
                if selected { 141.0 } else { 0.0 },
                60.0,
                if !drops {
                    320.0
                } else if selected {
                    179.0
                } else {
                    176.0
                },
                180.0,
            ),
            WindowMode::Normal,
            game.memory.window_corner_colors(),
            ResultWindow::Loot,
        );
        let label = ui.mutable_label(
            commands,
            &pane.surface,
            "",
            FontColor::White,
            UiPointLowRes::new(if selected { 42.0 } else { 25.0 }, 7.0),
            1.0,
            1.0,
        );
        commands.entity(label.root).insert(ResultLabel::Kernel {
            entry: if !drops {
                0x1d
            } else if selected {
                0x1c
            } else {
                0x1a
            },
        });
        if !selected && drops {
            let label = ui.mutable_label(
                commands,
                &pane.surface,
                "",
                FontColor::White,
                UiPointLowRes::new(25.0, 157.0),
                1.0,
                1.0,
            );
            commands
                .entity(label.root)
                .insert(ResultLabel::Kernel { entry: 0x1b });
        }
        for row in 0..if drops { 4 } else { 0 } {
            let y = 29.0 + row as f32 * 34.0;
            let label = ui.mutable_label(
                commands,
                &pane.surface,
                "",
                FontColor::White,
                UiPointLowRes::new(if selected { 68.0 } else { 48.0 }, y),
                1.0,
                1.0,
            );
            // Names end 4 pixels before their count, so long names of
            // extension items narrow instead of running into it.
            let max_width = if selected { 159.0 - 68.0 } else { 153.0 - 48.0 } - 4.0;
            commands.entity(label.root).insert((
                ResultLabel::DropName { row, selected },
                UiTextFit { max_width },
            ));
            super::digit_root(
                commands,
                &pane.surface,
                UiPointLowRes::new(if selected { 159.0 } else { 153.0 }, y),
                ResultNumber::Drop { row, selected },
                None,
            );
        }
    }
    ui.hand_cursor(
        commands,
        canvas,
        ResultCursor,
        UiPointLowRes::new(0.0, 67.0),
        UiPlane::CONTENT_Z + 165.0,
    );
    let capacity = ui.spawn_screen_window_with_colors(
        commands,
        screen,
        UiWindowId::Reward { depth: 12 },
        UiRectLowRes::new(8.0, 0.0, 304.0, 35.0),
        WindowMode::Normal,
        game.memory.window_corner_colors(),
        ResultWindow::Capacity,
    );
    let label = ui.mutable_label(
        commands,
        &capacity.surface,
        "",
        FontColor::White,
        UiPointLowRes::new(10.0, 10.0),
        1.0,
        1.0,
    );
    commands.entity(label.root).insert(ResultLabel::Capacity);
    let fade = ui.solid_rect_centered(
        commands,
        canvas,
        UiSizeLowRes::new(UI_WIDTH, UI_HEIGHT),
        Color::srgba(0.0, 0.0, 0.0, 0.0),
        UiPointLowRes::new(160.0, 120.0),
        UiPlane::CONTENT_Z + 180.0,
    );
    commands.entity(fade).insert(ResultFade);
}
