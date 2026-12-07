//! Final Limit messages animate above Item content and below the transition overlay.

use bevy::prelude::*;
use lifestream_formats::{
    common::text::{Field as FieldText, Text},
    WindowColor, WindowCornerColors,
};
use lifestream_ui::settings::FixedWindowColors;
use lifestream_ui::{
    handles::UiScreenHandle,
    resources::{FontColor, UiArtSet},
    text::{layout::layout_plain_text, TextKerning},
    window::UiWindowId,
    LifestreamUi, UiPointHighRes, UiRectHighRes, WindowMode,
};

/// Draws two-frame opening and closing around a forty-frame message dwell.
pub(super) fn draw(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    root: Entity,
    index: usize,
    seconds: f32,
) {
    let Some(message) = ui.text.game.item.limit_messages.get(index) else {
        return;
    };
    let text = Text::<FieldText>::from_str_lossy(message);
    let frame = seconds * 60.0;
    let scale = if frame < 2.0 {
        (frame.floor() + 1.0) / 3.0
    } else if frame < 42.0 {
        1.0
    } else {
        (44.0 - frame).ceil().max(0.0) / 3.0
    };
    // Text metrics are logical pixels; the window uses twice that native size.
    let text_width = layout_plain_text(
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
    let width = (text_width + 27.0) * scale;
    let height = 51.0 * scale;
    let colors = WindowCornerColors {
        upper_left: WindowColor::new(0x70, 0, 0xb0),
        upper_right: WindowColor::new(0x70, 0, 0x50),
        lower_left: WindowColor::new(0x70, 0, 0x80),
        lower_right: WindowColor::new(0x70, 0, 0x20),
    };
    let window = ui.spawn_screen_window_with_colors(
        commands,
        &UiScreenHandle { root },
        UiWindowId::Party { depth: 7 },
        UiRectHighRes::new(
            (300.0 - width / 2.0) as i16,
            (229.0 - height / 2.0) as i16,
            width as u16,
            height as u16,
        ),
        WindowMode::Normal,
        &colors,
        FixedWindowColors,
    );
    if (2.0..42.0).contains(&frame) {
        ui.characters(
            commands,
            &window.surface,
            &text.text,
            FontColor::White,
            UiPointHighRes::new(13, 13),
            5.0,
            1.0,
        );
    }
}
