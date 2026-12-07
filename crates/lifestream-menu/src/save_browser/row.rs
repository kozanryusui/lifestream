//! Populated save rows draw saved portraits, text, and numeric fields.

use super::render::{label_width, window};
use bevy::prelude::*;
use lifestream_formats::CharacterId;
use lifestream_state::PcSavePreview;
use lifestream_ui::{
    canvas::UiCanvas,
    handles::UiScreenHandle,
    resources::{FontColor, NumberColor, UiPortraitSize},
    LifestreamUi, NumberFormat, UiPointHighRes, UiRectHighRes,
};

/// Draws saved text, numeric fields, and supported portrait identities in native pixels.
pub(super) fn populated(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    root: &UiScreenHandle,
    canvas: &UiCanvas,
    preview: &PcSavePreview,
    y: i16,
) {
    let saved = &preview.values;
    window(
        commands,
        ui,
        root,
        UiRectHighRes::new(0, y, 640, 137),
        0,
        &preview.colors,
    );
    window(
        commands,
        ui,
        root,
        UiRectHighRes::new(476, y + 9, 164, 77),
        1,
        &preview.colors,
    );
    window(
        commands,
        ui,
        root,
        UiRectHighRes::new(340, y + 86, 300, 51),
        1,
        &preview.colors,
    );
    for (index, character) in [
        &saved.lead_portrait,
        &saved.second_portrait,
        &saved.third_portrait,
    ]
    .into_iter()
    .enumerate()
    {
        if !matches!(character, CharacterId::None | CharacterId::Blocked) {
            ui.portrait(
                commands,
                canvas,
                character,
                &UiPortraitSize::Summary,
                UiPointHighRes::new(37 + 87 * index as i16, y + 13),
                380.0,
            );
        }
    }
    ui.encoded_text(
        commands,
        canvas,
        &saved.lead_name,
        FontColor::White,
        UiPointHighRes::new(344, y + 17),
        380.0,
    );
    ui.encoded_text(
        commands,
        canvas,
        &saved.location_text,
        FontColor::White,
        UiPointHighRes::new(352, y + 99),
        380.0,
    );
    ui.label(
        commands,
        canvas,
        ui.text.game.save.level,
        FontColor::Cyan,
        UiPointHighRes::new(352, y + 56),
        380.0,
        1.0,
    );
    ui.number(
        commands,
        canvas,
        u32::from(saved.lead_level),
        NumberFormat::digits(2).with_maximum(99),
        NumberColor::Normal,
        UiPointHighRes::new(
            360 + label_width(ui, ui.text.game.save.level) as i16,
            y + 60,
        ),
        380.0,
    );
    ui.label(
        commands,
        canvas,
        ui.text.game.menu.time,
        FontColor::White,
        UiPointHighRes::new(486, y + 20),
        380.0,
        1.0,
    );
    let seconds = saved.total_seconds_played.min(359999);
    ui.number(
        commands,
        canvas,
        seconds / 3600,
        NumberFormat::zero_padded(2),
        NumberColor::Normal,
        UiPointHighRes::new(572, y + 24),
        380.0,
    );
    ui.number_time_separator(
        commands,
        canvas,
        UiPointHighRes::new(594, y + 26),
        NumberColor::Normal,
        380.0,
    );
    ui.number(
        commands,
        canvas,
        seconds / 60 % 60,
        NumberFormat::zero_padded(2),
        NumberColor::Normal,
        UiPointHighRes::new(606, y + 24),
        380.0,
    );
    ui.label(
        commands,
        canvas,
        ui.text.game.menu.gil,
        FontColor::White,
        UiPointHighRes::new(486, y + 50),
        380.0,
        1.0,
    );
    ui.number(
        commands,
        canvas,
        saved.gil,
        NumberFormat::digits(10),
        NumberColor::Normal,
        UiPointHighRes::new(509, y + 54),
        380.0,
    );
}
