//! Config binding rows display application-owned physical assignments.

use super::state::{ConfigMenuState, Focus};
use crate::art::{MenuDraw, UiGrayBevelStyle};
use bevy::prelude::*;
use lifestream_app::player_input::{InputButton, PhysicalInput};
use lifestream_app::preferences::Preferences;
use lifestream_formats::common::text::{Field, Text};
use lifestream_localization::game::BindingActions;
use lifestream_ui::{
    canvas::UiCanvas,
    resources::{FontColor, UiArtSet},
    text::{layout::layout_plain_text, TextKerning},
    LifestreamUi, UiPointHighRes, UiRectHighRes,
};

/// Binding actions in the displayed row order: the fourteen original ones and the encounter button.
pub(super) const ACTIONS: [InputButton; 15] = [
    InputButton::Ok,
    InputButton::Cancel,
    InputButton::Menu,
    InputButton::Switch,
    InputButton::PagePrevious,
    InputButton::PageNext,
    InputButton::Camera,
    InputButton::Target,
    InputButton::Assist,
    InputButton::Start,
    InputButton::Up,
    InputButton::Right,
    InputButton::Down,
    InputButton::Left,
    InputButton::Encounters,
];

/// Top edge of the first action row in high-resolution pixels.
const FIRST_ROW: usize = 100;

/// Returns the row label of a binding action.
fn action_label(
    text: &BindingActions,
    encounters: &'static str,
    action: &InputButton,
) -> &'static str {
    match action {
        InputButton::Ok => text.ok,
        InputButton::Cancel => text.cancel,
        InputButton::Menu => text.menu,
        InputButton::Switch => text.switch,
        InputButton::PagePrevious => text.page_up,
        InputButton::PageNext => text.page_down,
        InputButton::Camera => text.camera,
        InputButton::Target => text.target,
        InputButton::Assist => text.assist,
        InputButton::Start => text.start,
        InputButton::Up => text.up,
        InputButton::Right => text.right,
        InputButton::Down => text.down,
        InputButton::Left => text.left,
        InputButton::Encounters => encounters,
    }
}

/// Draws physical assignments and capture feedback without mutating input state.
pub(super) fn draw(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    canvas: &UiCanvas,
    state: &ConfigMenuState,
    preferences: &Preferences,
    z: f32,
) {
    let text = &ui.text.game.config.bindings;
    let encounters = ui.text.lifestream.config.encounters;
    let help = if state.focus == Focus::Capture {
        text.capture
    } else {
        ui.text.lifestream.config.binding_help
    };
    // The first value column moves right of the widest action label.
    let first_column = ACTIONS
        .iter()
        .map(|action| ui.label_width(canvas, action_label(&text.actions, encounters, action)) * 2.0)
        .fold(0.0_f32, f32::max);
    let first_column = 200.max(50 + first_column as i16 + 12);
    ui.label(
        commands,
        canvas,
        help,
        FontColor::White,
        UiPointHighRes::new(16, 13),
        z,
        1.0,
    );
    let devices = &ui.text.lifestream.config;
    for (column, label) in [devices.keyboard, devices.gamepad].iter().enumerate() {
        ui.label(
            commands,
            canvas,
            label,
            FontColor::White,
            UiPointHighRes::new(first_column + 200 * column as i16, 70),
            z,
            1.0,
        );
    }
    for (row, action) in ACTIONS.iter().enumerate() {
        let y = FIRST_ROW + 24 * row;
        ui.label(
            commands,
            canvas,
            action_label(&text.actions, encounters, action),
            FontColor::White,
            UiPointHighRes::new(50, y),
            z,
            1.0,
        );
        for column in 0..2 {
            let binding = preferences.bindings.iter().find(|binding| {
                &binding.target == action
                    && match binding.source {
                        PhysicalInput::Key { .. } => column == 0,
                        PhysicalInput::GamepadButton { .. } => column == 1,
                        _ => false,
                    }
            });
            let label = match binding.map(|binding| &binding.source) {
                Some(PhysicalInput::Key { key_code }) => format!("{key_code:?}"),
                Some(PhysicalInput::GamepadButton { button }) => format!("{button:?}"),
                _ => "---".to_string(),
            };
            let color = if (state.focus == Focus::Capture)
                && row == state.binding
                && column == state.column.index()
            {
                let text = Text::<Field>::from_str_lossy(&label);
                let width = layout_plain_text(
                    &text.text,
                    &ui.gui,
                    &FontColor::White,
                    TextKerning::Normal,
                    &UiArtSet::High,
                )
                .iter()
                .map(|glyph| glyph.x + glyph.width)
                .fold(0.0_f32, f32::max)
                    * 2.0;
                ui.gray_beveled_rect(
                    commands,
                    canvas,
                    UiRectHighRes::new(
                        first_column - 3 + 200 * column as i16,
                        y as i16 - 2,
                        (width + 6.0).min(240.0) as u16,
                        26,
                    ),
                    &UiGrayBevelStyle::ScrollbarTrack,
                    z - 0.5,
                );
                FontColor::Yellow
            } else {
                FontColor::White
            };
            ui.label(
                commands,
                canvas,
                &label,
                color,
                UiPointHighRes::new(first_column + 200 * column as i16, y as i16),
                z,
                1.0,
            );
        }
    }
    ui.hand_cursor(
        commands,
        canvas,
        (),
        UiPointHighRes::new(
            first_column - 45 + 200 * state.column.index() as i16,
            (FIRST_ROW + 5 + 24 * state.binding) as i16,
        ),
        z + 0.5,
    );
}
