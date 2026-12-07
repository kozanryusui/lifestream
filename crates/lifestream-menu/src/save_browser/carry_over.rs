//! The New Game+ carry-over window toggles categories above the slot list.
//!
//! Every category starts inactive and draws grey; an active category draws
//! white. `Start` draws in rainbow colors below an empty row that the cursor
//! skips, and begins the fade that hands the choice to the title host. Cancel
//! returns to the slot list.
//!
//! The browser draws the window once when it opens. Cursor moves and toggles
//! update the hand and the label colors in place, so the rainbow `Start`
//! keeps its glyphs.

use super::{
    render::window,
    state::{CarryOver, CarryOverView, Page, Phase, SaveBrowser},
};
use crate::save_browser::layout;
use lifestream_app::player_input::{InputButton, PlayerInput};
use lifestream_media::audio::{PlaySound, SoundEffect};
use lifestream_ui::{
    canvas::UiCanvas, handles::UiScreenHandle, resources::FontColor, text::mutable::UiTextRun,
    LifestreamUi, UiPointHighRes,
};

use bevy::prelude::*;
use lifestream_formats::{
    common::text::{Character, Field as FieldText, Text, TextColor},
    WindowCornerColors,
};
use lifestream_state::CarryOverSelection;
use std::mem;

/// Number of category rows.
const CATEGORY_COUNT: usize = 8;
/// Cursor row of `Start`, after the categories.
const START_ROW: usize = CATEGORY_COUNT;
/// Label X in high-resolution menu pixels.
const LABEL_X: i16 = 245;
/// Y of the first category label in high-resolution menu pixels.
const FIRST_ROW_Y: i16 = 111;
/// Row spacing in high-resolution menu pixels, as in the save confirmation.
const ROW_HEIGHT: i16 = 25;

/// Returns the label Y of cursor row `row`; `Start` sits one empty row below `Limits`.
fn row_y(row: usize) -> i16 {
    let line = if row == START_ROW { row + 1 } else { row };
    FIRST_ROW_Y + ROW_HEIGHT * line as i16
}

/// Z of the hand cursor above the window content.
const HAND_Z: f32 = 480.0;

/// Returns the hand position for cursor row `row`.
///
/// The hand sits 45 pixels left of and 4 pixels below its label, as in the save confirmation.
fn hand_point(row: usize) -> UiPointHighRes {
    UiPointHighRes::new(LABEL_X - 45, row_y(row) + 4)
}

/// Returns the label color of a category: white when active, grey otherwise.
fn category_color(active: bool) -> FontColor {
    if active {
        FontColor::White
    } else {
        FontColor::Normal
    }
}

/// Returns the flag of the category in cursor row `row`.
fn category(selection: &mut CarryOverSelection, row: usize) -> Option<&mut bool> {
    match row {
        0 => Some(&mut selection.equipment),
        1 => Some(&mut selection.accessories),
        2 => Some(&mut selection.materia),
        3 => Some(&mut selection.items),
        4 => Some(&mut selection.gil),
        5 => Some(&mut selection.sources),
        6 => Some(&mut selection.levels),
        7 => Some(&mut selection.limits),
        _ => None,
    }
}

/// Consumes window input while the carry-over window is open.
///
/// Returns `false` without consuming input in every other phase.
pub(super) fn handle(
    input: &PlayerInput,
    browser: &mut SaveBrowser,
    sounds: &mut MessageWriter<PlaySound>,
) -> bool {
    if !matches!(browser.phase, Phase::CarryOver(_)) {
        return false;
    }
    let Phase::CarryOver(mut carry) = mem::replace(&mut browser.phase, Phase::Hosted) else {
        return false;
    };
    let previous = carry.cursor;
    if input.was_pressed_or_repeated(InputButton::Up) {
        carry.cursor = carry.cursor.saturating_sub(1);
    }
    if input.was_pressed_or_repeated(InputButton::Down) {
        carry.cursor = (carry.cursor + 1).min(START_ROW);
    }
    if carry.cursor != previous {
        sounds.write(PlaySound::menu(SoundEffect::Cursor));
    }
    browser.phase = if input.was_pressed(InputButton::Cancel) {
        sounds.write(PlaySound::menu(SoundEffect::Back));
        browser.dirty = true;
        Phase::Browsing(Page::Slots(carry.list))
    } else if input.was_pressed(InputButton::Ok) {
        let cursor = carry.cursor;
        match category(&mut carry.selection, cursor) {
            Some(active) => {
                *active = !*active;
                sounds.write(PlaySound::menu(SoundEffect::Cursor));
                Phase::CarryOver(carry)
            }
            None => {
                browser.dirty = true;
                sounds.write(PlaySound::menu(SoundEffect::Confirm));
                Phase::Starting {
                    carry,
                    seconds: 0.0,
                }
            }
        }
    } else {
        Phase::CarryOver(carry)
    };
    true
}

/// Draws the window above the slot list with the browser's panel colors.
///
/// Returns the entities that [`sync`] updates until the next redraw.
pub(super) fn draw(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    screen: &UiScreenHandle,
    canvas: &UiCanvas,
    carry: &CarryOver,
    colors: &WindowCornerColors,
) -> CarryOverView {
    window(commands, ui, screen, layout::CARRY_OVER_WINDOW, 13, colors);
    ui.label(
        commands,
        canvas,
        ui.text.lifestream.carry_over.title,
        FontColor::White,
        UiPointHighRes::new(197, 83),
        478.0,
        1.0,
    );
    let mut selection = carry.selection;
    let game = ui.text.game;
    let text = &ui.text.lifestream.carry_over;
    // The rows follow the order of the categories in `category`.
    let categories: [&str; CATEGORY_COUNT] = [
        text.equipment,
        text.accessories,
        game.menu.commands.materia,
        text.items,
        game.menu.gil,
        text.sources,
        text.levels,
        text.limits,
    ];
    let start_label = text.start;
    let labels = categories
        .iter()
        .enumerate()
        .map(|(row, label)| {
            let active = category(&mut selection, row).is_some_and(|active| *active);
            ui.mutable_label(
                commands,
                canvas,
                label,
                category_color(active),
                UiPointHighRes::new(LABEL_X, row_y(row)),
                478.0,
                1.0,
            )
        })
        .collect();
    // Mutable text animates the rainbow control code that plain labels draw in a fixed color.
    let mut start = Text::<FieldText>::from_str_lossy(start_label);
    start
        .text
        .insert(0, Character::TextColor(TextColor::Rainbow));
    ui.mutable_text(
        commands,
        canvas,
        start,
        FontColor::White,
        UiPointHighRes::new(LABEL_X, row_y(START_ROW)),
        478.0,
        1.0,
    );
    let hand = ui.hand_cursor(commands, canvas, (), hand_point(carry.cursor), HAND_Z);
    CarryOverView {
        labels,
        hand,
        shown_cursor: carry.cursor,
    }
}

/// Moves the hand and recolors the category labels to match the window state.
///
/// Runs every browser render while the window is open and no redraw is
/// pending. It writes only values that changed, so unchanged labels keep
/// their glyphs.
pub(super) fn sync(
    commands: &mut Commands,
    ui: &LifestreamUi,
    canvas: &UiCanvas,
    carry: &mut CarryOver,
    runs: &mut Query<&mut UiTextRun>,
) {
    let Some(view) = &mut carry.view else {
        return;
    };
    if view.shown_cursor != carry.cursor {
        ui.set_cursor_position(
            commands,
            canvas,
            &view.hand,
            hand_point(carry.cursor),
            HAND_Z,
        );
        view.shown_cursor = carry.cursor;
    }
    for (row, label) in view.labels.iter().enumerate() {
        let active = category(&mut carry.selection, row).is_some_and(|active| *active);
        let color = category_color(active);
        let Ok(mut run) = runs.get_mut(label.root) else {
            continue;
        };
        if run.style.color != color {
            run.style.color = color;
        }
    }
}
