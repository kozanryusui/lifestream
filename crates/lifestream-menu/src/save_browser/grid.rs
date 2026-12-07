//! File-grid drawing distinguishes readable, missing, and unavailable containers.

use super::{render::window, state::SaveBrowser};
use bevy::prelude::*;
use lifestream_app::game::save::NativeFileStatus;
use lifestream_ui::{
    canvas::UiCanvas, handles::UiScreenHandle, resources::FontColor, LifestreamUi, UiPointHighRes,
    UiRectHighRes,
};

/// Draws ten file positions using the active browser mode's geometry and colors.
pub(super) fn draw(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    screen: &UiScreenHandle,
    canvas: &UiCanvas,
    browser: &SaveBrowser,
) {
    ui.label(
        commands,
        canvas,
        ui.text.game.save.select_file,
        FontColor::White,
        UiPointHighRes::new(10, 13),
        410.0,
        1.0,
    );
    // English keeps its 92-pixel columns. Wider file names widen the columns up
    // to the screen width and all shrink together when they still do not fit.
    let widest = ui
        .text
        .game
        .save
        .files
        .iter()
        .map(|file| ui.label_native_width(file.trim_end()))
        .fold(0.0_f32, f32::max);
    let stride = ((widest + 12.0) as i16).clamp(92, 116);
    let scale = (f32::from(stride - 8) / widest.max(1.0)).min(1.0);
    // A shrunken label stays vertically centered on its 24-pixel line.
    let scale_y = (1.0 - scale) * 12.0;
    let width = stride * 5 + 20;
    let left = (640 - width) / 2;
    window(
        commands,
        ui,
        screen,
        if browser.mode.is_save() {
            UiRectHighRes::new(left, 207, width as u16, 67)
        } else {
            UiRectHighRes::new(left, 206, width as u16, 69)
        },
        0,
        &browser.mode.colors(),
    );
    for row in 0..2 {
        for column in 0..5 {
            let index = row * 5 + column;
            let label = ui
                .text
                .game
                .save
                .files
                .get(index)
                .copied()
                .unwrap_or_default();
            let color = match browser.available.get(index) {
                Some(NativeFileStatus::Readable) => FontColor::White,
                Some(NativeFileStatus::Missing) if browser.mode.is_save() => FontColor::Blue,
                _ => FontColor::Normal,
            };
            ui.label(
                commands,
                canvas,
                label,
                color,
                UiPointHighRes::new(
                    f32::from(left + 20 + stride * column as i16),
                    f32::from(217 + row as i16 * 26) + scale_y,
                ),
                380.0,
                scale,
            );
        }
    }
    ui.hand_cursor(
        commands,
        canvas,
        (),
        UiPointHighRes::new(
            // The hand stays on the screen when the window reaches its left edge.
            (left - 25
                + (if browser.mode.is_save() && stride == 92 {
                    91
                } else {
                    stride
                }) * i16::from(browser.column))
            .max(0),
            219 + 26 * i16::from(browser.row),
        ),
        if browser.mode.is_save() { 410.0 } else { 460.0 },
    );
}
