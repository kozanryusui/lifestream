//! Field-model entity debug windows are rendered here.
//!
//! The module builds the right-side model list and the left-side runtime
//! information windows from frame-local snapshots.

use crate::FieldSceneEntity;

use lifestream_ui::{
    resources::FontColor, window::UiWindowId, LifestreamUi, UiPointLowRes, UiRectLowRes,
};

use lifestream_types::WindowMode;

use bevy::prelude::*;

use super::{
    snapshot::ModelEntityDebugSnapshot, state::ModelEntityDebugDisplayState, ModelEntityDebugUiRoot,
};

/// Scale applied to model-entity debug text glyphs.
const TEXT_SCALE: f32 = 0.5;
/// X coordinate of the model list in logical UI pixels.
const LIST_X: i16 = 216;
/// Y coordinate of the model list in logical UI pixels.
const LIST_Y: i16 = 8;
/// Width of the model list in logical UI pixels.
const LIST_WIDTH: u16 = 96;
/// Horizontal cursor inset in logical UI pixels.
const LIST_CURSOR_X: f32 = 3.0;
/// Horizontal list-text inset in logical UI pixels.
const LIST_TEXT_X: f32 = 25.0;
/// First list row Y coordinate in logical UI pixels.
const LIST_FIRST_ROW_Y: f32 = 7.0;
/// Distance between list rows in logical UI pixels.
const ROW_HEIGHT: f32 = 6.5;
/// X coordinate of model information windows in logical UI pixels.
const INFO_X: i16 = 8;
/// Y coordinate of the first model information window in logical UI pixels.
const INFO_START_Y: i16 = 8;
/// Width of model information windows in logical UI pixels.
const INFO_WIDTH: u16 = 150;
/// Gap between stacked model information windows in logical UI pixels.
const INFO_GAP: i16 = 4;
/// Horizontal information-text inset in logical UI pixels.
const INFO_TEXT_X: f32 = 2.0;
/// First information line Y coordinate in logical UI pixels.
const INFO_FIRST_LINE_Y: f32 = 2.0;
/// Distance between information lines in logical UI pixels.
const INFO_LINE_HEIGHT: f32 = 6.5;

/// Renders model list and visible model information windows.
pub(super) fn render(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    snapshots: &[ModelEntityDebugSnapshot],
    state: &ModelEntityDebugDisplayState,
) {
    if state.is_open() {
        spawn_list(commands, ui, snapshots, state);
    }
    let visible = visible_snapshots(snapshots, state);
    spawn_info(commands, ui, &visible);
}

/// Spawns the right-side assigned-model list.
fn spawn_list(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    snapshots: &[ModelEntityDebugSnapshot],
    state: &ModelEntityDebugDisplayState,
) {
    let height = list_height(snapshots.len());
    let surface = ui.spawn_window(
        commands,
        UiWindowId::ModelEntityDebugList,
        UiRectLowRes::new(LIST_X, LIST_Y, LIST_WIDTH, height),
        WindowMode::Transparent,
        (ModelEntityDebugUiRoot, FieldSceneEntity::new()),
    );
    for (row, snapshot) in snapshots.iter().enumerate() {
        let color = if state.is_pinned(snapshot.model_id) {
            FontColor::White
        } else {
            FontColor::Normal
        };
        ui.label(
            commands,
            &surface,
            &format!("{} {}", snapshot.model_id, snapshot.entity.name()),
            color,
            UiPointLowRes::new(LIST_TEXT_X, LIST_FIRST_ROW_Y + row as f32 * ROW_HEIGHT),
            1.0,
            TEXT_SCALE,
        );
    }
    ui.hand_cursor(
        commands,
        &surface,
        (),
        UiPointLowRes::new(
            LIST_CURSOR_X,
            LIST_FIRST_ROW_Y + state.selected() as f32 * ROW_HEIGHT,
        ),
        5.0,
    );
}

/// Returns snapshots selected for visible information windows.
fn visible_snapshots<'a>(
    snapshots: &'a [ModelEntityDebugSnapshot],
    state: &ModelEntityDebugDisplayState,
) -> Vec<&'a ModelEntityDebugSnapshot> {
    let mut visible = Vec::new();
    let selected = state
        .is_open()
        .then(|| snapshots.get(state.selected()))
        .flatten();
    if let Some(snapshot) = selected {
        visible.push(snapshot);
    }
    for model_id in state.pinned() {
        if selected.is_some_and(|snapshot| snapshot.model_id == *model_id) {
            continue;
        }
        if let Some(snapshot) = snapshots
            .iter()
            .find(|snapshot| snapshot.model_id == *model_id)
        {
            visible.push(snapshot);
        }
    }
    visible
}

/// Spawns stacked left-side model information windows.
fn spawn_info(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    snapshots: &[&ModelEntityDebugSnapshot],
) {
    let mut y = INFO_START_Y;
    for snapshot in snapshots {
        let height = info_height(snapshot.lines.len());
        let surface = ui.spawn_window(
            commands,
            UiWindowId::ModelEntityDebugInfo {
                slot: snapshot.model_id,
            },
            UiRectLowRes::new(INFO_X, y, INFO_WIDTH, height),
            WindowMode::NoBorder,
            (ModelEntityDebugUiRoot, FieldSceneEntity::new()),
        );
        for (row, line) in snapshot.lines.iter().enumerate() {
            ui.label(
                commands,
                &surface,
                line,
                FontColor::White,
                UiPointLowRes::new(
                    INFO_TEXT_X,
                    INFO_FIRST_LINE_Y + row as f32 * INFO_LINE_HEIGHT,
                ),
                1.0,
                TEXT_SCALE,
            );
        }
        let next = i32::from(y) + i32::from(height) + i32::from(INFO_GAP);
        y = i16::try_from(next).unwrap_or(i16::MAX);
    }
}

/// Returns model-list height in logical UI pixels.
fn list_height(count: usize) -> u16 {
    u16::try_from(count.saturating_mul(7).saturating_add(14).max(20)).unwrap_or(u16::MAX)
}

/// Returns information-window height in logical UI pixels.
fn info_height(count: usize) -> u16 {
    u16::try_from(count.saturating_mul(7).saturating_add(6))
        .unwrap_or(u16::MAX)
        .max(36)
}
