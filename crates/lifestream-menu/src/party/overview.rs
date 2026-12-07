//! Party command, time, gil, and location rendering lives here.

use lifestream_app::game::GameMemory;
use lifestream_ui::{
    draw::UiDrawTarget,
    handles::UiTextHandle,
    resources::{FontColor, NumberColor},
    window::UiWindowSurface,
    LifestreamUi, NumberFormat, UiPointHighRes,
};

use bevy::prelude::*;
use lifestream_state::{FF7Memory, PartyMenuStatus};

use super::{
    command::{self, PARTY_MENU_COMMANDS},
    context::PartyMenuContext,
};

/// Content depth within party overview windows.
const CONTENT_Z: f32 = 1.0;
/// Draws command labels with memory-owned visibility and enabled state.
pub(super) fn draw_commands(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    surface: &UiWindowSurface,
    memory: &FF7Memory,
) {
    for command in &PARTY_MENU_COMMANDS {
        let color = match memory.menu_status(command) {
            PartyMenuStatus::Hidden => continue,
            PartyMenuStatus::Disabled => FontColor::Normal,
            PartyMenuStatus::Enabled => FontColor::White,
        };
        ui.label(
            commands,
            surface,
            command::label(&ui.text.game.menu.commands, command),
            color,
            UiPointHighRes::new(32, command::label_y(command)),
            CONTENT_Z,
            1.0,
        );
    }
}

/// Draws the selected command at a transition-owned native Y coordinate.
pub(super) fn draw_transition_command<Target>(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    target: &Target,
    memory: &FF7Memory,
    command: &lifestream_state::PartyMenuCommand,
    point: UiPointHighRes,
    z: f32,
) -> Option<UiTextHandle>
where
    Target: UiDrawTarget,
{
    let color = match memory.menu_status(command) {
        PartyMenuStatus::Hidden => return None,
        PartyMenuStatus::Disabled => FontColor::Normal,
        PartyMenuStatus::Enabled => FontColor::White,
    };
    Some(ui.label(
        commands,
        target,
        command::label(&ui.text.game.menu.commands, command),
        color,
        point,
        z,
        1.0,
    ))
}

/// Redraws play time and gil of a shown Main screen when the clock display changes.
///
/// Runs each frame in the party menu schedule. The redraw replaces the content below
/// the time window, so it follows the window during panel animations.
pub(super) fn refresh_time(
    mut commands: Commands,
    mut menu: PartyMenuContext,
    memory: Res<GameMemory>,
    mut ui: LifestreamUi,
) {
    let Some(main) = menu.main() else {
        return;
    };
    let shown = time_display(&memory.memory);
    if main.ui.time_shown == shown {
        return;
    }
    main.ui.time_shown = shown;
    commands.entity(main.ui.time_content.content_root).despawn();
    main.ui.time_content = ui.spawn_content(&mut commands, &main.ui.time.surface);
    draw_time_and_gil(
        &mut commands,
        &mut ui,
        &main.ui.time_content,
        &memory.memory,
    );
}

/// Returns the shown seconds and whether the hours colon is lit.
pub(super) fn time_display(memory: &FF7Memory) -> (u32, bool) {
    (
        memory.total_seconds_played(),
        memory.play_time_in_first_half(),
    )
}

/// Draws play time and gil from savemap fields.
pub(super) fn draw_time_and_gil(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    surface: &UiWindowSurface,
    memory: &FF7Memory,
) {
    let total_seconds = memory.total_seconds_played().min(359_999);
    let hours = total_seconds / 3600;
    let minutes = total_seconds / 60 % 60;
    let seconds = total_seconds % 60;
    ui.label(
        commands,
        surface,
        ui.text.game.menu.time,
        FontColor::White,
        UiPointHighRes::new(6, 12),
        CONTENT_Z,
        1.0,
    );
    ui.number(
        commands,
        surface,
        hours,
        NumberFormat::zero_padded(2),
        NumberColor::Normal,
        UiPointHighRes::new(70, 16),
        CONTENT_Z,
    );
    ui.number_time_separator(
        commands,
        surface,
        UiPointHighRes::new(91, 18),
        if memory.play_time_in_first_half() {
            NumberColor::Normal
        } else {
            NumberColor::Dark
        },
        CONTENT_Z,
    );
    ui.number(
        commands,
        surface,
        minutes,
        NumberFormat::zero_padded(2),
        NumberColor::Normal,
        UiPointHighRes::new(101, 16),
        CONTENT_Z,
    );
    ui.number_time_separator(
        commands,
        surface,
        UiPointHighRes::new(122, 18),
        NumberColor::Normal,
        CONTENT_Z,
    );
    ui.number(
        commands,
        surface,
        seconds,
        NumberFormat::zero_padded(2),
        NumberColor::Normal,
        UiPointHighRes::new(132, 16),
        CONTENT_Z,
    );
    ui.label(
        commands,
        surface,
        ui.text.game.menu.gil,
        FontColor::White,
        UiPointHighRes::new(10, 42),
        CONTENT_Z,
        1.0,
    );
    ui.number(
        commands,
        surface,
        memory.gil(),
        NumberFormat::digits(10),
        NumberColor::Normal,
        UiPointHighRes::new(36, 46),
        CONTENT_Z,
    );
}

/// Draws the current savemap preview location text.
pub(super) fn draw_location(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    surface: &UiWindowSurface,
    memory: &FF7Memory,
) {
    ui.encoded_text(
        commands,
        surface,
        memory.current_location_name(),
        FontColor::White,
        UiPointHighRes::new(16, 18),
        CONTENT_Z,
    );
}
