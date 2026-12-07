//! Limit feedback uses elapsed-time native message phases.
//!
//! Input stays blocked through opening, dwell, and closing. The message owns
//! its purple window colors without changing the player's saved gradient.

use super::{render::LimitMenuUi, state::LimitMenuState};
use crate::feedback::{self, FeedbackFrame};
use lifestream_app::player_input::InputButton;
use lifestream_app::player_input::PlayerInput;
use lifestream_ui::settings::FixedWindowColors;
use lifestream_ui::{
    resources::{FontColor, UiArtSet},
    window::UiWindowId,
    LifestreamUi, UiPointHighRes, UiRectHighRes, WindowMode,
};

use bevy::prelude::*;
use lifestream_formats::{WindowColor, WindowCornerColors};

/// Advances feedback, consumes dismissal input, and replaces phase geometry.
pub(super) fn advance(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    mounted: &mut LimitMenuUi,
    state: &mut LimitMenuState,
    input: &PlayerInput,
    delta_seconds: f32,
) {
    let Some(elapsed) = &mut state.message_seconds else {
        return;
    };
    let dismiss = [
        InputButton::Ok,
        InputButton::Cancel,
        InputButton::Menu,
        InputButton::Switch,
        InputButton::Start,
        InputButton::Up,
        InputButton::Down,
        InputButton::Left,
        InputButton::Right,
        InputButton::PagePrevious,
        InputButton::PageNext,
    ]
    .into_iter()
    .any(|button| input.was_pressed_or_repeated(button));
    feedback::advance(elapsed, delta_seconds, dismiss);
    let stage = feedback::frame(*elapsed);
    if stage.is_some() && mounted.message_frame == stage {
        return;
    }
    if let Some(window) = mounted.message.take() {
        commands.entity(window.root).despawn();
    }
    let Some(stage) = stage else {
        state.message_seconds = None;
        mounted.message_frame = None;
        return;
    };
    mounted.message_frame = Some(stage.clone());
    let notice = ui.text.game.limit.limit_set;
    // Glyph advances use logical pixels, half the native window dimensions.
    let width = ui.label_advance(notice, &UiArtSet::High) * 2.0;
    let rect = if stage == FeedbackFrame::Dwell {
        UiRectHighRes::new((287.0 - width / 2.0) as i16, 202, (width + 27.0) as u16, 51)
    } else {
        // The outer opening and closing frames draw at the small size.
        let scale = match stage {
            FeedbackFrame::Opening { first: true } | FeedbackFrame::Closing { first: false } => 1.0,
            _ => 2.0,
        };
        let w = (width / 3.0).floor() * scale;
        let h = 17.0 * scale;
        UiRectHighRes::new(
            (300.0 - w / 2.0) as i16,
            (229.0 - h / 2.0) as i16,
            w as u16,
            h as u16,
        )
    };
    let colors = WindowCornerColors {
        upper_left: WindowColor::new(0x70, 0, 0xb0),
        upper_right: WindowColor::new(0x70, 0, 0x50),
        lower_left: WindowColor::new(0x70, 0, 0x80),
        lower_right: WindowColor::new(0x70, 0, 0x20),
    };
    let window = ui.spawn_screen_window_with_colors(
        commands,
        &mounted.screen,
        UiWindowId::Party { depth: 8 },
        rect,
        WindowMode::Normal,
        &colors,
        FixedWindowColors,
    );
    if stage == FeedbackFrame::Dwell {
        ui.label(
            commands,
            &window.surface,
            notice,
            FontColor::White,
            UiPointHighRes::new(13, 13),
            5.0,
            1.0,
        );
    }
    mounted.message = Some(window);
}
