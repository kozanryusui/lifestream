//! Name-entry rendering helpers.
//!
//! The renderer builds the four chrome windows, attaches static content under
//! their content roots, and exposes focused update helpers for cursor and name
//! buffer changes.

use super::{
    layout::{
        BOTTOM_HEIGHT, BOTTOM_Y, COMMAND_FIRST_Y, COMMAND_STEP_Y, COMMAND_TEXT_X, COMMAND_WIDTH,
        COMMAND_X, GRID_FIRST_Y, GRID_STEP_X, GRID_STEP_Y, GRID_WIDTH, JAPANESE_COMMAND_FIRST_Y,
        JAPANESE_GRID_STEP_Y, NAME_FIRST_X, NAME_HEIGHT, NAME_STEP_X, NAME_Y, PROMPT_HEIGHT,
        SCREEN_WIDTH, UNDERLINE_HEIGHT, UNDERLINE_WIDTH, UNDERLINE_Y,
    },
    state::{NameEntryPanel, NameEntryState, CHARACTER_NAME_BYTES},
};
use lifestream_ui::{
    animation::UiColorBlink,
    handles::{UiColorRectHandle, UiCursorHandle, UiScreenHandle, UiTextHandle},
    resources::{FontColor, UiArtSet, UiPortraitSize},
    text::{mutable::UiGlyphStrip, TextKerning, UiTextStyle},
    window::{UiWindowId, UiWindowSurface},
    LifestreamUi, UiPointLowRes, UiRectLowRes, UiSizeLowRes, WindowMode,
};

use bevy::prelude::*;
use lifestream_formats::common::text::{Field as FieldText, Text};
use log::warn;

/// Z depth for content drawn inside each name-entry window.
const CONTENT_Z: f32 = 1.0;
/// Z depth for cursor sprites drawn inside window content roots.
const CURSOR_Z: f32 = 5.0;
/// X coordinate of the portrait's top-left corner in the name window.
const PORTRAIT_X: f32 = 19.0;
/// Y coordinate of the portrait's top-left corner in the name window.
const PORTRAIT_Y: f32 = 5.0;
/// Prompt label X coordinate in logical UI pixels.
const PROMPT_TEXT_X: f32 = 26.0;
/// Prompt label Y coordinate in logical UI pixels.
const PROMPT_TEXT_Y: f32 = 14.0;
/// Alpha channel used by name underline rectangles.
const UNDERLINE_ALPHA: f32 = 160.0 / 255.0;
/// Low-brightness active underline color used for blink frames `0..=3`.
const ACTIVE_UNDERLINE_LOW: Color =
    Color::srgba(128.0 / 255.0, 128.0 / 255.0, 0.0, UNDERLINE_ALPHA);
/// High-brightness active underline color used for blink frames `4..=7`.
const ACTIVE_UNDERLINE_HIGH: Color = Color::srgba(1.0, 1.0, 0.0, UNDERLINE_ALPHA);
/// Inactive underline color.
const INACTIVE_UNDERLINE: Color = Color::srgba(1.0, 1.0, 1.0, UNDERLINE_ALPHA);

/// Content roots used by focused name-entry UI updates.
#[derive(Resource, Debug, Clone)]
pub(crate) struct NameEntryUiEntities {
    /// Screen root that owns all four name-entry windows.
    pub(crate) screen: UiScreenHandle,
    /// Stable fixed-advance glyph strip for the editable name bytes.
    pub(crate) name_glyphs: UiTextHandle,
    /// Underline quad and material handles in visible name-slot order.
    pub(crate) underlines: Vec<UiColorRectHandle>,
    /// Roots of the character grid glyphs.
    pub(crate) grid_glyphs: Vec<UiTextHandle>,
    /// Draw target for the character-grid cursor.
    pub(crate) grid_surface: UiWindowSurface,
    /// Draw target for the command-panel cursor.
    pub(crate) command_surface: UiWindowSurface,
    /// Hand and shadow entities for the character-grid cursor.
    pub(crate) grid_cursor: UiCursorHandle,
    /// Hand and shadow entities for the command-panel cursor.
    pub(crate) command_cursor: UiCursorHandle,
}

/// Spawns the current name-entry UI.
pub(crate) fn spawn_name_entry_ui(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    state: &NameEntryState,
) {
    let screen = ui.spawn_screen(commands, ());
    let prompt = ui.spawn_screen_window(
        commands,
        &screen,
        UiWindowId::NameEntryPrompt,
        UiRectLowRes::new(0, 0, SCREEN_WIDTH, PROMPT_HEIGHT),
        WindowMode::Normal,
        (),
    );
    ui.label(
        commands,
        &prompt.surface,
        ui.text.lifestream.name_entry.prompt,
        FontColor::White,
        UiPointLowRes::new(PROMPT_TEXT_X, PROMPT_TEXT_Y),
        CONTENT_Z,
        1.0,
    );

    let name = ui.spawn_screen_window(
        commands,
        &screen,
        UiWindowId::NameEntryName,
        UiRectLowRes::new(0, PROMPT_HEIGHT, SCREEN_WIDTH, NAME_HEIGHT),
        WindowMode::Normal,
        (),
    );
    spawn_portrait(commands, ui, &name.surface, state);
    let (name_glyphs, underlines) = spawn_name_buffer(commands, ui, &name.surface, state);

    let grid = ui.spawn_screen_window(
        commands,
        &screen,
        UiWindowId::NameEntryGrid,
        UiRectLowRes::new(0, BOTTOM_Y, GRID_WIDTH, BOTTOM_HEIGHT),
        WindowMode::Normal,
        (),
    );
    let grid_glyphs = spawn_grid(commands, ui, &grid.surface, state);
    let grid_cursor = spawn_cursor(commands, ui, &grid.surface, state, &NameEntryPanel::Grid);

    let commands_window = ui.spawn_screen_window(
        commands,
        &screen,
        UiWindowId::NameEntryCommands,
        UiRectLowRes::new(COMMAND_X, BOTTOM_Y, COMMAND_WIDTH, BOTTOM_HEIGHT),
        WindowMode::Normal,
        (),
    );
    spawn_commands(commands, ui, &commands_window.surface, state);
    let command_cursor = spawn_cursor(
        commands,
        ui,
        &commands_window.surface,
        state,
        &NameEntryPanel::Commands,
    );
    commands.insert_resource(NameEntryUiEntities {
        screen,
        name_glyphs,
        underlines,
        grid_glyphs,
        grid_surface: grid.surface,
        command_surface: commands_window.surface,
        grid_cursor,
        command_cursor,
    });
}

/// Despawns the name-entry screen hierarchy and removes its handle resource.
pub(crate) fn remove_name_entry_screen(commands: &mut Commands, ui_entities: &NameEntryUiEntities) {
    commands.entity(ui_entities.screen.root).despawn();
    commands.remove_resource::<NameEntryUiEntities>();
}

/// Spawns the portrait of the edited character or Chocobo.
fn spawn_portrait(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    surface: &UiWindowSurface,
    state: &NameEntryState,
) {
    ui.portrait(
        commands,
        surface,
        &state.portrait(),
        &UiPortraitSize::Summary,
        UiPointLowRes::new(PORTRAIT_X, PORTRAIT_Y),
        CONTENT_Z,
    );
}

/// Spawns the editable name bytes and underlines.
fn spawn_name_buffer(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    surface: &UiWindowSurface,
    state: &NameEntryState,
) -> (UiTextHandle, Vec<UiColorRectHandle>) {
    let glyphs = ui.glyph_strip(
        commands,
        surface,
        state
            .buffer
            .iter()
            .take(state.max_bytes())
            .copied()
            .collect(),
        NAME_STEP_X,
        FontColor::White,
        UiPointLowRes::new(NAME_FIRST_X, NAME_Y),
        CONTENT_Z,
    );

    // A Chocobo name shows six underlines, a character name nine.
    let active_slot = state.active_slot();
    let mut underlines = Vec::with_capacity(state.max_bytes());
    for index in 0..state.max_bytes() {
        let color = if index == active_slot {
            ACTIVE_UNDERLINE_LOW
        } else {
            INACTIVE_UNDERLINE
        };
        let x = NAME_FIRST_X + index as f32 * NAME_STEP_X + UNDERLINE_WIDTH / 2.0;
        let handle = ui.solid_rect_handle(
            commands,
            surface,
            UiSizeLowRes::new(UNDERLINE_WIDTH, UNDERLINE_HEIGHT),
            color,
            UiPointLowRes::new(x, UNDERLINE_Y),
            CONTENT_Z,
        );
        if index == active_slot {
            commands.entity(handle.entity).insert(UiColorBlink::new(
                [ACTIVE_UNDERLINE_LOW, ACTIVE_UNDERLINE_HIGH],
                4,
            ));
        }
        underlines.push(handle);
    }
    (glyphs, underlines)
}

/// Updates the editable name glyphs and active underline slot.
pub(crate) fn update_name_entry_buffer(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    ui_entities: &mut NameEntryUiEntities,
    state: &NameEntryState,
) {
    commands
        .entity(ui_entities.name_glyphs.root)
        .insert(UiGlyphStrip {
            bytes: state
                .buffer
                .iter()
                .take(state.max_bytes())
                .copied()
                .collect(),
            advance: NAME_STEP_X,
            color: FontColor::White,
            art: UiArtSet::High,
        });

    let active_slot = state.active_slot();
    for (index, underline) in ui_entities.underlines.iter().enumerate() {
        let should_be_active = index == active_slot;
        if should_be_active {
            commands.entity(underline.entity).insert(UiColorBlink::new(
                [ACTIVE_UNDERLINE_LOW, ACTIVE_UNDERLINE_HIGH],
                4,
            ));
        } else {
            commands.entity(underline.entity).remove::<UiColorBlink>();
        }
        if let Some(mut material) = ui.materials.get_mut(&underline.material) {
            material.color = if should_be_active {
                ACTIVE_UNDERLINE_LOW
            } else {
                INACTIVE_UNDERLINE
            };
        }
    }
}

/// Spawns the printable character grid and returns its glyph roots.
fn spawn_grid(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    surface: &UiWindowSurface,
    state: &NameEntryState,
) -> Vec<UiTextHandle> {
    let game = ui.text.game;
    let text = &game.name_entry;
    let mut glyphs = Vec::new();
    for (row, bytes) in text.grid.chunks(text.grid_columns).enumerate() {
        for (column, byte) in bytes.iter().enumerate() {
            // Zero is the space of the other languages and a glyph in Japanese.
            if *byte == 0x00 && row != 5 && !state.japanese {
                continue;
            }
            glyphs.extend(spawn_encoded_byte(
                commands,
                ui,
                surface,
                state.shown_byte(*byte),
                text.grid_first_x + column as f32 * GRID_STEP_X,
                GRID_FIRST_Y + row as f32 * grid_step_y(state),
            ));
        }
    }
    glyphs
}

/// Replaces the character grid glyphs after the kana set changed.
pub(crate) fn refresh_name_entry_grid(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    ui_entities: &mut NameEntryUiEntities,
    state: &NameEntryState,
) {
    for glyph in ui_entities.grid_glyphs.drain(..) {
        commands.entity(glyph.root).despawn();
    }
    let surface = ui_entities.grid_surface.clone();
    ui_entities.grid_glyphs = spawn_grid(commands, ui, &surface, state);
}

/// Returns the vertical distance of the grid rows in logical window pixels.
fn grid_step_y(state: &NameEntryState) -> f32 {
    match state.japanese {
        true => JAPANESE_GRID_STEP_Y,
        false => GRID_STEP_Y,
    }
}

/// Returns the Y of the first command in logical window pixels.
fn command_first_y(state: &NameEntryState) -> f32 {
    match state.japanese {
        true => JAPANESE_COMMAND_FIRST_Y,
        false => COMMAND_FIRST_Y,
    }
}

/// Spawns the right-hand command labels.
fn spawn_commands(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    surface: &UiWindowSurface,
    state: &NameEntryState,
) {
    let game = ui.text.game;
    let kana = state
        .japanese
        .then_some(ui.text.lifestream.name_entry.kana_switch);
    for (index, label) in game
        .name_entry
        .commands
        .iter()
        .copied()
        .chain(kana)
        .enumerate()
    {
        ui.label(
            commands,
            surface,
            label,
            FontColor::White,
            UiPointLowRes::new(
                COMMAND_TEXT_X,
                command_first_y(state) + index as f32 * COMMAND_STEP_Y,
            ),
            CONTENT_Z,
            1.0,
        );
    }
}

/// Spawns a one-byte menu-text glyph.
fn spawn_encoded_byte(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    surface: &UiWindowSurface,
    byte: u8,
    x: f32,
    y: f32,
) -> Option<UiTextHandle> {
    let mut bytes = [0xFF; CHARACTER_NAME_BYTES];
    bytes[0] = byte;
    let Ok(text) = Text::<FieldText>::parse(&bytes) else {
        warn!("Name-entry glyph skipped because byte {byte:#04x} did not parse");
        return None;
    };
    Some(ui.text(
        commands,
        surface,
        &text,
        &UiTextStyle {
            color: FontColor::White,
            kerning: TextKerning::Normal,
        },
        UiPointLowRes::new(x, y),
        CONTENT_Z,
        1.0,
    ))
}

/// Spawns the hand cursor and shadow for a name-entry panel.
fn spawn_cursor(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    surface: &UiWindowSurface,
    state: &NameEntryState,
    panel: &NameEntryPanel,
) -> UiCursorHandle {
    let (x, y) = cursor_position_for(state, panel);
    let visibility = if &state.panel == panel {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    ui.hand_cursor(
        commands,
        surface,
        visibility,
        UiPointLowRes::new(x, y),
        CURSOR_Z,
    )
}

/// Repositions both hand cursor instances and shows the active panel cursor.
pub(crate) fn position_name_entry_cursor(
    commands: &mut Commands,
    ui: &LifestreamUi,
    state: &NameEntryState,
    ui_entities: &NameEntryUiEntities,
) {
    position_cursor(
        commands,
        ui,
        state,
        &ui_entities.grid_surface,
        &ui_entities.grid_cursor,
        &NameEntryPanel::Grid,
    );
    position_cursor(
        commands,
        ui,
        state,
        &ui_entities.command_surface,
        &ui_entities.command_cursor,
        &NameEntryPanel::Commands,
    );
}

/// Repositions a cursor and updates its panel visibility.
fn position_cursor(
    commands: &mut Commands,
    ui: &LifestreamUi,
    state: &NameEntryState,
    surface: &UiWindowSurface,
    cursor: &UiCursorHandle,
    panel: &NameEntryPanel,
) {
    let (x, y) = cursor_position_for(state, panel);
    ui.set_cursor_position(
        commands,
        surface,
        cursor,
        UiPointLowRes::new(x, y),
        CURSOR_Z,
    );
    commands
        .entity(cursor.hand)
        .insert(cursor_visibility(state, panel));
}

/// Returns the cursor's top-left window position.
fn cursor_position_for(state: &NameEntryState, panel: &NameEntryPanel) -> (f32, f32) {
    match panel {
        NameEntryPanel::Grid => (
            state.grid_first_x - 23.0 + state.grid_column as f32 * GRID_STEP_X,
            15.0 + state.grid_row as f32 * grid_step_y(state),
        ),
        NameEntryPanel::Commands => (
            -3.0,
            command_first_y(state) + 1.0 + state.command.row_index() as f32 * COMMAND_STEP_Y,
        ),
    }
}

/// Returns whether a cursor entity is visible for the active panel.
fn cursor_visibility(state: &NameEntryState, panel: &NameEntryPanel) -> Visibility {
    if &state.panel == panel {
        Visibility::Visible
    } else {
        Visibility::Hidden
    }
}
