//! Config root rows draw saved choices and speed tracks.

use super::{choices, render::slider, selection::ConfigRow};
use bevy::prelude::*;
use lifestream_state::FF7Memory;
use lifestream_ui::{canvas::UiCanvas, resources::FontColor, LifestreamUi, UiPointHighRes};
use lifestream_vfs::Language;

/// Draws root labels and values in native menu pixels below nested windows.
pub(super) fn draw(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    canvas: &UiCanvas,
    row: &ConfigRow,
    memory: &FF7Memory,
    z: f32,
) {
    let text = &ui.text.game.config;
    let (_, selected) = choices::selected(&memory.config().settings, row);
    let labels = choices::labels(text, row);
    let row = row.index();
    let Some(label) = text.rows.get(row) else {
        return;
    };
    let y = if row == 0 {
        79
    } else {
        117 + 40 * (row as i16 - 1)
    };
    ui.label(
        commands,
        canvas,
        label,
        FontColor::Cyan,
        UiPointHighRes::new(62, y),
        z,
        1.0,
    );
    if row == 9 {
        ui.label(
            commands,
            canvas,
            &format!("{} {}", text.number, selected + 1),
            FontColor::White,
            UiPointHighRes::new(264, y),
            z,
            1.0,
        );
        let categories = choices::MAGIC.get(selected).into_iter().flatten();
        for (index, category) in categories.enumerate() {
            ui.label(
                commands,
                canvas,
                category.label(&text.magic),
                FontColor::White,
                // The Japanese executable gives these labels other columns.
                match ui.text.language {
                    Language::Ja => UiPointHighRes::new(352 + 84 * index, y),
                    _ => UiPointHighRes::new(341 + 88 * index, y),
                },
                z,
                1.0,
            );
        }
    } else {
        for (index, choice) in labels.iter().enumerate() {
            // Row 4 places its three choices at fixed columns; the others
            // use a 104-pixel stride.
            let x = match (row, [264, 352, 530].get(index)) {
                (4, Some(x)) => *x,
                _ => 264 + 104 * index as i16,
            };
            ui.label(
                commands,
                canvas,
                choice,
                if index == selected {
                    FontColor::White
                } else {
                    FontColor::Normal
                },
                UiPointHighRes::new(x, y),
                z,
                1.0,
            );
        }
    }
    for (index, value) in [
        memory.config().settings.battle_speed,
        memory.config().settings.battle_message_speed,
        memory.config().settings.message_speed,
    ]
    .into_iter()
    .enumerate()
    {
        if row != index + 5 {
            continue;
        }
        let y = 277 + index as i16 * 40;
        let track = speed_track(ui, canvas);
        // The value spans the English travel of 255 pixels; a narrower track scales it.
        let offset = i32::from(value) * i32::from(track.width - 13) / 255;
        slider(
            commands,
            ui,
            canvas,
            track.x,
            y,
            track.width,
            offset as i16,
            z,
        );
        ui.label(
            commands,
            canvas,
            text.fast,
            FontColor::White,
            UiPointHighRes::new(track.fast_x, y + 4),
            z,
            1.0,
        );
        ui.label(
            commands,
            canvas,
            text.slow,
            FontColor::White,
            UiPointHighRes::new(track.slow_x, y + 4),
            z,
            1.0,
        );
    }
}

/// Positions of a speed row in native menu pixels.
struct SpeedTrack {
    /// X of the fast label.
    fast_x: i16,
    /// X of the track.
    x: i16,
    /// Width of the track.
    width: u16,
    /// X of the slow label.
    slow_x: i16,
}

/// Returns the speed row layout that fits the labels of the selected language.
///
/// English keeps the original positions. Wider row captions move the fast label
/// and the track to the right, and a wider slow label moves it to the left. The
/// track takes the remaining width.
fn speed_track(ui: &LifestreamUi, canvas: &UiCanvas) -> SpeedTrack {
    let text = &ui.text.game.config;
    let width = |label: &str| (ui.label_width(canvas, label) * 2.0) as i16;
    let caption = text
        .rows
        .get(5..8)
        .into_iter()
        .flatten()
        .map(|row| width(row))
        .max()
        .unwrap_or(0);
    let fast_x = 243.max(62 + caption + 8);
    let x = 294.max(fast_x + width(text.fast) + 4);
    let slow_x = 568.min(632 - width(text.slow));
    SpeedTrack {
        fast_x,
        x,
        width: (slow_x - 6 - x).max(13) as u16,
        slow_x,
    }
}
