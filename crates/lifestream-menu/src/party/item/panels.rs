//! Item tabs and the Arrange popup draw below the party fade.

use crate::party::item::layout;
use bevy::prelude::*;
use lifestream_formats::common::text::{Field, Text};
use lifestream_state::FF7Memory;
use lifestream_ui::{
    canvas::UiCanvas,
    handles::{UiCursorHandle, UiScreenHandle},
    resources::{FontColor, UiArtSet},
    text::{layout::layout_plain_text, TextKerning},
    window::UiWindowId,
    LifestreamUi, UiPointHighRes, WindowMode,
};

/// Draws equally spaced label gaps and an aligned hand in native menu pixels.
pub(super) fn tabs(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    canvas: &UiCanvas,
    selected: usize,
    z: f32,
) -> UiCursorHandle {
    let item = &ui.text.game.item;
    let labels = [item.use_item, item.arrange, item.key_items].map(|caption| {
        let text = Text::<Field>::from_str_lossy(caption);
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
        (text, width)
    });
    // Font widths convert from logical to native pixels above. The labels span
    // x=57..464, leaving 12 pixels before the command window at x=476.
    let gap = (407.0 - labels.iter().map(|(_, width)| width).sum::<f32>()) / 2.0;
    let mut x = 57.0;
    let mut cursor_x = 13.0;
    for (index, (text, width)) in labels.iter().enumerate() {
        ui.characters(
            commands,
            canvas,
            &text.text,
            FontColor::White,
            UiPointHighRes::new(x, 17),
            z,
            1.0,
        );
        if index == selected {
            cursor_x = x - 44.0;
        }
        x += width + gap;
    }
    ui.hand_cursor(
        commands,
        canvas,
        (),
        UiPointHighRes::new(cursor_x, 17),
        z + 0.5,
    )
}

/// Draws the eight arrangement choices and their selected hand in native menu pixels.
pub(super) fn arrange(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    canvas: &UiCanvas,
    root: Entity,
    selected: usize,
    memory: &FF7Memory,
) {
    let window = ui.spawn_screen_window_with_colors(
        commands,
        &UiScreenHandle { root },
        UiWindowId::Party { depth: 6 },
        layout::ARRANGE_WINDOW,
        WindowMode::Normal,
        memory.window_corner_colors(),
        (),
    );
    let game = ui.text.game;
    for (row, caption) in game.item.sort.into_iter().enumerate() {
        ui.label(
            commands,
            &window.surface,
            caption,
            FontColor::White,
            UiPointHighRes::new(13, 13 + row * 26),
            5.0,
            1.0,
        );
    }
    ui.hand_cursor(
        commands,
        canvas,
        (),
        UiPointHighRes::new(190, 43 + selected * 26),
        window.z + 6.0,
    );
}
