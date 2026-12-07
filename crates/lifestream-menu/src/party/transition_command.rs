//! Party command-label transition rendering lives here.
//!
//! Main replaces its command-label content with the selected label while the
//! panel collapses or expands. The cursor remains hidden until every label is
//! restored at the inbound endpoint.

use super::{
    command, overview,
    render::PartyMainUi,
    transition_overlay::{title_z, COMMAND_TOKEN, HALF_DURATION},
};
use lifestream_ui::{
    animation::{UiTranslationAnimation, UiVisibilityAnimation},
    canvas::UiCanvas,
    draw::UiDrawTarget,
    geometry::UiPointCoordinates,
    LifestreamUi, UiPointHighRes,
};

use bevy::prelude::*;

/// Screen-local native X coordinate of command labels.
const LABEL_X: i16 = 508;
/// Screen-local native Y coordinate of the collapsed command row.
const FIRST_ROW_Y: f32 = 13.0;
/// Command-label depth above command chrome in Bevy UI Z units.
const LABEL_Z_OFFSET: f32 = 4.0;

/// Replaces Main labels with the selected row and moves it to the first row.
pub(super) fn prepare_outbound(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    mounted: &mut PartyMainUi,
    memory: &lifestream_state::FF7Memory,
    selected: &lifestream_state::PartyMenuCommand,
) {
    mount_transition_label(
        commands,
        ui,
        mounted,
        memory,
        selected,
        command::label_y(selected),
        FIRST_ROW_Y,
    );
    hide_cursors(commands, mounted);
}

/// Replaces Main labels with the first-row label and moves it to its settled row.
pub(super) fn prepare_inbound(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    mounted: &mut PartyMainUi,
    memory: &lifestream_state::FF7Memory,
    selected: &lifestream_state::PartyMenuCommand,
) {
    mount_transition_label(
        commands,
        ui,
        mounted,
        memory,
        selected,
        FIRST_ROW_Y,
        command::label_y(selected),
    );
    hide_cursors(commands, mounted);
}

/// Restores every visible command label after the inbound transition completes.
pub(super) fn settle(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    mounted: &mut PartyMainUi,
    memory: &lifestream_state::FF7Memory,
) {
    if let Some(label) = mounted.transition_command.take() {
        commands.entity(label.root).despawn();
    }
    commands
        .entity(mounted.command_content.content_root)
        .despawn();
    mounted.command_content = ui.spawn_content(commands, &mounted.commands.surface);
    overview::draw_commands(commands, ui, &mounted.command_content, memory);
    commands
        .entity(mounted.command_cursor.hand)
        .insert(Visibility::Inherited);
}

/// Spawns the selected label in screen space and animates between native Y coordinates.
fn mount_transition_label(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    mounted: &mut PartyMainUi,
    memory: &lifestream_state::FF7Memory,
    selected: &lifestream_state::PartyMenuCommand,
    from_y: f32,
    to_y: f32,
) {
    commands
        .entity(mounted.command_content.content_root)
        .despawn();
    mounted.command_content = ui.spawn_content(commands, &mounted.commands.surface);
    if let Some(label) = mounted.transition_command.take() {
        commands.entity(label.root).despawn();
    }
    let canvas = UiCanvas::new_child(
        mounted.commands.surface.render_layers().clone(),
        240.0,
        mounted.screen.root,
    );
    let from = UiPointHighRes::new(LABEL_X, from_y);
    let to = UiPointHighRes::new(LABEL_X, to_y);
    // The label moves with the command window, which the transition raises above its overlay.
    let z = title_z() + LABEL_Z_OFFSET;
    let Some(label) =
        overview::draw_transition_command(commands, ui, &canvas, memory, selected, from, z)
    else {
        return;
    };
    commands
        .entity(label.root)
        .insert(UiTranslationAnimation::linear(
            canvas.top_left_position(from.logical_point(), z),
            canvas.top_left_position(to.logical_point(), z),
            HALF_DURATION,
            COMMAND_TOKEN,
        ));
    mounted.transition_command = Some(label);
}

/// Hides every Main cursor and stops blink effects during internal transitions.
fn hide_cursors(commands: &mut Commands, mounted: &PartyMainUi) {
    commands
        .entity(mounted.command_cursor.hand)
        .remove::<UiVisibilityAnimation>()
        .insert(Visibility::Hidden);
    commands
        .entity(mounted.party_cursor.hand)
        .insert(Visibility::Hidden);
    commands
        .entity(mounted.order_source_cursor.hand)
        .remove::<UiVisibilityAnimation>()
        .insert(Visibility::Hidden);
}
