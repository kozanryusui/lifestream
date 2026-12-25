//! Edits a text with a character grid, in the style of the name entry screen.
//!
//! The option list opens it for its text rows through [`open`]. While
//! [`TextEntry`] exists, the screen owns menu input. It ends with
//! [`TextEntryFinished`]: the edited text on `Done`, or `None` on Cancel.
//!
//! | Input | Effect |
//! | --- | --- |
//! | Arrows | Move the hand over the grid and the commands under it |
//! | OK | Adds the character, or runs `Delete`, `Clear` or `Done` |
//! | Start | Moves the hand to `Done` |
//! | Cancel | Closes the screen and keeps the old text |
//! | Typed characters | Add the characters of the grid |
//! | Backspace, Enter | Run `Delete` and `Done` |
//!
//! The grid holds printable ASCII characters of a [`TextCharset`]: Text for
//! names, Host for server addresses (letters, digits, `.` and `-`) and Digits
//! for numbers, so texts read the same in every language. While the screen
//! is open, [`KeyboardTextInput`] keeps the keys that type text from acting
//! as game buttons. The character name entry screen does not use this
//! screen and keeps its grid-only input.

use lifestream_app::player_input::{InputButton, KeyboardTextInput};
use lifestream_media::audio::{PlaySound, SoundEffect};
use lifestream_ui::{
    canvas::UiCanvas, draw::UiDrawTarget, handles::UiScreenHandle, resources::FontColor,
    text::mutable::ui_update_mutable_text, window::UiWindowId, LifestreamUi, UiPointHighRes,
    UiRectHighRes, WindowMode,
};

use crate::input::MenuInput;
use crate::option_list::TextCharset;

use bevy::{
    camera::visibility::RenderLayers,
    input::{
        keyboard::{Key, KeyboardInput},
        ButtonState,
    },
    prelude::*,
};
use lifestream_formats::WindowCornerColors;

/// Window depth band of the text entry, above an option list that opened over Options.
const ENTRY_DEPTH: u8 = 4;
/// Rows of the Text grid; a space cell adds a space.
///
/// The Latin and the Japanese font sheets draw every character of the grids;
/// typed characters outside the grid of the entry are refused.
const TEXT_GRID: [&str; 8] = [
    "ABCDEFGHIJ",
    "KLMNOPQRST",
    "UVWXYZabcd",
    "efghijklmn",
    "opqrstuvwx",
    "yz01234567",
    "89.-_:/!?+",
    "&(),* ",
];
/// Rows of the Host grid: letters, digits, `.` and `-`.
const HOST_GRID: [&str; 7] = [
    "ABCDEFGHIJ",
    "KLMNOPQRST",
    "UVWXYZabcd",
    "efghijklmn",
    "opqrstuvwx",
    "yz01234567",
    "89.-",
];
/// Rows of the Digits grid.
const DIGITS_GRID: [&str; 1] = ["0123456789"];
/// Commands under the grid, left to right.
const COMMANDS: [TextEntryCommand; 3] = [
    TextEntryCommand::Delete,
    TextEntryCommand::Clear,
    TextEntryCommand::Done,
];

/// Prompt window, in high-resolution menu pixels.
const PROMPT_WINDOW: UiRectHighRes = UiRectHighRes::new(0, 0, 640, 51);
/// Text window, in high-resolution menu pixels.
const VALUE_WINDOW: UiRectHighRes = UiRectHighRes::new(0, 51, 640, 70);
/// Grid window, in high-resolution menu pixels.
const GRID_WINDOW: UiRectHighRes = UiRectHighRes::new(0, 121, 640, 299);
/// Command window under the grid, in high-resolution menu pixels.
const COMMAND_WINDOW: UiRectHighRes = UiRectHighRes::new(0, 420, 640, 60);
/// Position of the first grid cell in screen pixels.
const GRID_ORIGIN: (i16, i16) = (80, 140);
/// Distance between grid cells in screen pixels; the hand fits between two columns.
const GRID_STEP: (i16, i16) = (56, 34);
/// X of the commands in screen pixels, left to right, and their Y.
const COMMAND_X: [i16; 3] = [110, 300, 490];
/// Y of the commands in screen pixels.
const COMMAND_Y: i16 = 438;
/// Distance from the hand to the cell or command it points at, in screen
/// pixels; the hand is 48 pixels wide, so it ends left of the character.
const HAND_GAP: i16 = 52;

/// Returns the grid rows of a character set.
fn grid(charset: TextCharset) -> &'static [&'static str] {
    match charset {
        TextCharset::Text => &TEXT_GRID,
        TextCharset::Host => &HOST_GRID,
        TextCharset::Digits => &DIGITS_GRID,
    }
}

/// Returns the number of cells in a grid row.
fn row_length(charset: TextCharset, row: usize) -> usize {
    grid(charset).get(row).map_or(0, |row| row.chars().count())
}

/// Lists the commands of the command window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TextEntryCommand {
    /// Removes the last character.
    Delete,
    /// Removes every character.
    Clear,
    /// Ends the entry with the text.
    Done,
}

impl TextEntryCommand {
    /// Returns the label of the command.
    fn label(&self) -> &'static str {
        match self {
            Self::Delete => "Delete",
            Self::Clear => "Clear",
            Self::Done => "Done",
        }
    }
}

/// Identifies the position of the hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TextEntryCursor {
    /// A grid cell by row and column.
    Grid(usize, usize),
    /// A command by index in [`COMMANDS`], left to right.
    Command(usize),
}

/// Holds the open text entry screen.
///
/// [`open`] inserts it; its input removes it when the entry ends.
#[derive(Resource, Debug)]
pub(crate) struct TextEntry {
    /// Text of the prompt window.
    prompt: String,
    /// Edited text.
    value: String,
    /// Maximum number of characters.
    max_len: usize,
    /// Characters that the grid offers and that typing accepts.
    charset: TextCharset,
    /// Position of the hand.
    cursor: TextEntryCursor,
    /// Screen root that owns the windows and the content.
    screen: UiScreenHandle,
    /// Root of the text, grid and hand; replaced on every redraw.
    content: Option<Entity>,
    /// Render layers of the windows.
    layers: RenderLayers,
    /// Whether the content must be drawn again.
    dirty: bool,
    /// Whether the screen opened in this update; its key messages belong to
    /// the press that opened it.
    fresh: bool,
}

/// Reports the end of a text entry: the text on `Done`, `None` on Cancel.
///
/// The text entry input writes it; the option list reads it in the same or
/// the next update.
#[derive(Message, Debug, Clone)]
pub(crate) struct TextEntryFinished(pub Option<String>);

/// Orders the text entry after the menu input sample and before the option list.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct TextEntrySystems;

/// Registers the text entry systems.
pub(super) fn register(app: &mut App) {
    app.add_message::<TextEntryFinished>()
        .configure_sets(
            Update,
            TextEntrySystems
                .after(crate::input::sample)
                .before(ui_update_mutable_text),
        )
        .add_systems(
            Update,
            (input, render)
                .chain()
                .in_set(TextEntrySystems)
                .run_if(resource_exists::<TextEntry>),
        );
}

/// Opens the text entry above the option list with the text and its limit.
pub(crate) fn open(
    commands: &mut Commands,
    ui: &mut LifestreamUi,
    colors: &WindowCornerColors,
    prompt: &str,
    value: &str,
    max_len: usize,
    charset: TextCharset,
) {
    let screen = ui.spawn_screen(commands, ());
    let mut layers = RenderLayers::default();
    for rect in [PROMPT_WINDOW, VALUE_WINDOW, GRID_WINDOW, COMMAND_WINDOW] {
        let window = ui.spawn_screen_window_with_colors(
            commands,
            &screen,
            UiWindowId::Options { depth: ENTRY_DEPTH },
            rect,
            WindowMode::Normal,
            colors,
            (),
        );
        layers = window.surface.render_layers().clone();
    }
    commands.insert_resource(TextEntry {
        prompt: prompt.to_string(),
        value: value.chars().take(max_len).collect(),
        max_len,
        charset,
        cursor: TextEntryCursor::Grid(0, 0),
        screen,
        content: None,
        layers,
        dirty: true,
        fresh: true,
    });
    commands.insert_resource(KeyboardTextInput);
}

/// Returns the character of a grid cell.
fn cell(charset: TextCharset, row: usize, column: usize) -> Option<char> {
    grid(charset).get(row)?.chars().nth(column)
}

/// Moves the hand, edits the text and ends the entry.
fn input(
    mut commands: Commands,
    input: Res<MenuInput>,
    mut entry: ResMut<TextEntry>,
    mut finished: MessageWriter<TextEntryFinished>,
    mut sounds: MessageWriter<PlaySound>,
    mut keys: MessageReader<KeyboardInput>,
) {
    let mut end = |entry: &TextEntry, value: Option<String>| {
        commands.entity(entry.screen.root).despawn();
        commands.remove_resource::<TextEntry>();
        commands.remove_resource::<KeyboardTextInput>();
        finished.write(TextEntryFinished(value));
    };
    if entry.fresh {
        entry.fresh = false;
        keys.clear();
        return;
    }
    if input.was_pressed(InputButton::Cancel) {
        sounds.write(PlaySound::menu(SoundEffect::Back));
        end(&entry, None);
        return;
    }
    for key in keys.read() {
        if key.state != ButtonState::Pressed {
            continue;
        }
        let sound = match &key.logical_key {
            Key::Enter => {
                sounds.write(PlaySound::menu(SoundEffect::Confirm));
                let value = entry.value.clone();
                end(&entry, Some(value));
                return;
            }
            Key::Backspace => {
                entry.value.pop();
                SoundEffect::Cursor
            }
            Key::Space | Key::Character(_) => {
                let text = match &key.logical_key {
                    Key::Character(text) => text.to_string(),
                    _ => " ".to_string(),
                };
                let charset = entry.charset;
                let printable = text
                    .chars()
                    .all(|c| grid(charset).iter().any(|row| row.contains(c)));
                if printable && entry.value.chars().count() + text.chars().count() <= entry.max_len
                {
                    entry.value.push_str(&text);
                    SoundEffect::Cursor
                } else {
                    SoundEffect::Error
                }
            }
            _ => continue,
        };
        entry.dirty = true;
        sounds.write(PlaySound::menu(sound));
    }
    if input.was_pressed(InputButton::Start) {
        entry.cursor = TextEntryCursor::Command(COMMANDS.len() - 1);
        entry.dirty = true;
        sounds.write(PlaySound::menu(SoundEffect::Cursor));
        return;
    }
    if input.was_pressed(InputButton::Ok) {
        let sound = match entry.cursor {
            TextEntryCursor::Grid(row, column) => match cell(entry.charset, row, column) {
                Some(character) if entry.value.chars().count() < entry.max_len => {
                    entry.value.push(character);
                    SoundEffect::Confirm
                }
                _ => SoundEffect::Error,
            },
            TextEntryCursor::Command(index) => match COMMANDS.get(index) {
                Some(TextEntryCommand::Delete) => {
                    entry.value.pop();
                    SoundEffect::Confirm
                }
                Some(TextEntryCommand::Clear) => {
                    entry.value.clear();
                    SoundEffect::Confirm
                }
                Some(TextEntryCommand::Done) => {
                    sounds.write(PlaySound::menu(SoundEffect::Confirm));
                    let value = entry.value.clone();
                    end(&entry, Some(value));
                    return;
                }
                None => SoundEffect::Error,
            },
        };
        entry.dirty = true;
        sounds.write(PlaySound::menu(sound));
        return;
    }
    let charset = entry.charset;
    let rows = grid(charset).len();
    let last = rows.saturating_sub(1);
    let commands = COMMANDS.len();
    // A column moves to the command under it and back.
    let command_of = |column: usize| (column * commands / 10).min(commands - 1);
    let column_of = |row: usize, index: usize| {
        (index * 10 / commands).min(row_length(charset, row).saturating_sub(1))
    };
    let moved = match entry.cursor {
        TextEntryCursor::Grid(row, column) => {
            let length = row_length(charset, row).max(1);
            if input.was_pressed_or_repeated(InputButton::Up) {
                Some(match row.checked_sub(1) {
                    Some(row) => TextEntryCursor::Grid(
                        row,
                        column.min(row_length(charset, row).saturating_sub(1)),
                    ),
                    None => TextEntryCursor::Command(command_of(column)),
                })
            } else if input.was_pressed_or_repeated(InputButton::Down) {
                Some(if row < last {
                    TextEntryCursor::Grid(
                        row + 1,
                        column.min(row_length(charset, row + 1).saturating_sub(1)),
                    )
                } else {
                    TextEntryCursor::Command(command_of(column))
                })
            } else if input.was_pressed_or_repeated(InputButton::Left) {
                Some(TextEntryCursor::Grid(row, (column + length - 1) % length))
            } else if input.was_pressed_or_repeated(InputButton::Right) {
                Some(TextEntryCursor::Grid(row, (column + 1) % length))
            } else {
                None
            }
        }
        TextEntryCursor::Command(index) => {
            if input.was_pressed_or_repeated(InputButton::Up) {
                Some(TextEntryCursor::Grid(last, column_of(last, index)))
            } else if input.was_pressed_or_repeated(InputButton::Down) {
                Some(TextEntryCursor::Grid(0, column_of(0, index)))
            } else if input.was_pressed_or_repeated(InputButton::Left) {
                Some(TextEntryCursor::Command((index + commands - 1) % commands))
            } else if input.was_pressed_or_repeated(InputButton::Right) {
                Some(TextEntryCursor::Command((index + 1) % commands))
            } else {
                None
            }
        }
    };
    if let Some(cursor) = moved {
        entry.cursor = cursor;
        entry.dirty = true;
        sounds.write(PlaySound::menu(SoundEffect::Cursor));
    }
}

/// Draws the prompt, the text, the grid, the commands and the hand again after a change.
fn render(mut commands: Commands, mut ui: LifestreamUi, entry: Option<ResMut<TextEntry>>) {
    // The input of the same update may have ended the entry.
    let Some(mut entry) = entry else {
        return;
    };
    if !entry.dirty {
        return;
    }
    entry.dirty = false;
    if let Some(content) = entry.content.take() {
        commands.entity(content).despawn();
    }
    let root = commands
        .spawn((Transform::default(), Visibility::Inherited))
        .id();
    commands.entity(entry.screen.root).add_child(root);
    entry.content = Some(root);
    let canvas = UiCanvas::new_child(entry.layers.clone(), 240.0, root);
    let z = UiWindowId::Options { depth: ENTRY_DEPTH }.z_position() + 4.0;
    let mut label = |text: &str, color: FontColor, x: i16, y: i16| {
        ui.label(
            &mut commands,
            &canvas,
            text,
            color,
            UiPointHighRes::new(x, y),
            z,
            1.0,
        );
    };
    label(&entry.prompt, FontColor::White, 16, 13);
    // The underscore marks where the next character goes while the text has room.
    let shown = if entry.value.chars().count() < entry.max_len {
        format!("{}_", entry.value)
    } else {
        entry.value.clone()
    };
    label(&shown, FontColor::White, 32, 74);
    for (row, characters) in grid(entry.charset).iter().enumerate() {
        for (column, character) in characters.chars().enumerate() {
            label(
                &character.to_string(),
                FontColor::Normal,
                GRID_ORIGIN.0 + GRID_STEP.0 * column as i16,
                GRID_ORIGIN.1 + GRID_STEP.1 * row as i16,
            );
        }
    }
    for (command, x) in COMMANDS.iter().zip(COMMAND_X) {
        label(command.label(), FontColor::Normal, x, COMMAND_Y);
    }
    let (x, y) = match entry.cursor {
        TextEntryCursor::Grid(row, column) => (
            GRID_ORIGIN.0 + GRID_STEP.0 * column as i16,
            GRID_ORIGIN.1 + GRID_STEP.1 * row as i16,
        ),
        TextEntryCursor::Command(index) => (
            COMMAND_X.get(index).copied().unwrap_or(COMMAND_X[0]),
            COMMAND_Y,
        ),
    };
    ui.hand_cursor(
        &mut commands,
        &canvas,
        (),
        UiPointHighRes::new(x - HAND_GAP, y + 4),
        z + 0.5,
    );
}
