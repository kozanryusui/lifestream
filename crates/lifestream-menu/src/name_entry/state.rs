//! Name-entry edit state.
//!
//! The state stores the raw menu-text bytes being edited, the selected grid or
//! command position, and the edited character or Chocobo. It is authoritative
//! only while the menu transition phase is interactive.

use bevy::prelude::*;
use lifestream_formats::common::text::{
    japanese::{katakana_cell, JapaneseGlyph},
    Field, Text,
};
use lifestream_formats::CharacterId;
use lifestream_localization::game::{DefaultNames, NameEntryText};
use lifestream_state::CHOCOBO_NAME_BYTES;
use lifestream_types::NameEntryTarget;
use lifestream_vfs::Language;

/// Maximum visible name bytes of a character name.
const MAX_NAME_BYTES: usize = 9;
/// Number of bytes stored by a savemap character name.
pub(super) const CHARACTER_NAME_BYTES: usize = 12;
/// Menu-text terminator byte used in savemap character names.
const NAME_TERMINATOR: u8 = 0xFF;
/// Space character byte in menu text encoding.
const SPACE_BYTE: u8 = 0x00;
/// Space character byte in Japanese menu text encoding.
const JAPANESE_SPACE_BYTE: u8 = 0x3F;

/// Mutable state for the active name-entry screen.
#[derive(Resource, Debug, Clone)]
pub(crate) struct NameEntryState {
    /// Character record or Chocobo whose name the screen edits.
    pub(super) target: NameEntryTarget,
    /// Edited name bytes in menu text encoding.
    pub(super) buffer: Vec<u8>,
    /// Default name bytes restored by the `Default` command.
    default_buffer: Vec<u8>,
    /// Selected input panel.
    pub(super) panel: NameEntryPanel,
    /// Selected row inside the character grid.
    pub(super) grid_row: usize,
    /// Selected column inside the character grid.
    pub(super) grid_column: usize,
    /// Selected command inside the command window.
    pub(super) command: NameEntryCommand,
    /// Glyph bytes of the character grid of the language that opened the screen.
    grid: &'static [u8],
    /// Column count of the character grid.
    grid_columns: usize,
    /// X of the first grid column in logical window pixels.
    pub(super) grid_first_x: f32,
    /// Whether the screen edits Japanese text, which adds the kana command.
    pub(super) japanese: bool,
    /// Whether the Japanese grid shows katakana instead of hiragana.
    pub(super) katakana: bool,
    /// Whether the screen renames a character from the Status screen.
    ///
    /// Selecting a name returns to Status and keeps the join rules out.
    pub(super) renaming: bool,
}

/// Marks a character rename that the Status screen opened above itself.
///
/// [`crate::party::status`] inserts it together with [`NameEntryState`]. The
/// rename ends when name entry input removes [`NameEntryState`]. Status then
/// removes the marker and shows itself again. A menu abort removes both.
#[derive(Resource, Debug)]
pub(crate) struct StatusRename;

/// Returns the default name of a character or a Chocobo, or an empty name for other characters.
fn default_name(names: &DefaultNames, character: &CharacterId) -> &'static str {
    match character {
        CharacterId::Cloud => names.cloud,
        CharacterId::Barret => names.barret,
        CharacterId::Tifa => names.tifa,
        CharacterId::Aeris => names.aeris,
        CharacterId::RedXIII => names.red_xiii,
        CharacterId::Yuffie => names.yuffie,
        CharacterId::CaitSith => names.cait_sith,
        CharacterId::Vincent => names.vincent,
        CharacterId::Cid => names.cid,
        CharacterId::Chocobo => names.chocobo,
        _ => "",
    }
}

impl NameEntryState {
    /// Creates edit state for a playable character or a Chocobo from its default-name bytes.
    pub(crate) fn new(
        target: NameEntryTarget,
        text: &'static NameEntryText,
        language: &Language,
    ) -> Self {
        let default = default_name(&text.default_names, &portrait_character(&target));
        let mut default_buffer = match language {
            Language::Ja => Text::<Field>::encode_japanese(default),
            _ => {
                let mut raw = Text::<Field>::from_str_lossy(default).to_raw_bytes();
                // Removes the terminator that the raw encoding appends.
                raw.pop();
                raw
            }
        };
        default_buffer.truncate(max_name_bytes(&target));
        let buffer = default_buffer.clone();

        Self {
            target,
            buffer,
            default_buffer,
            panel: NameEntryPanel::Grid,
            grid_row: 0,
            grid_column: 0,
            command: NameEntryCommand::Space,
            grid: text.grid,
            grid_columns: text.grid_columns,
            grid_first_x: text.grid_first_x,
            japanese: *language == Language::Ja,
            katakana: false,
            renaming: false,
        }
    }

    /// Creates edit state that starts with the current name of a character.
    pub(crate) fn for_rename(
        character: CharacterId,
        name: &[u8],
        text: &'static NameEntryText,
        language: &Language,
    ) -> Self {
        let mut state = Self::new(NameEntryTarget::Character(character), text, language);
        state.buffer = name
            .iter()
            .copied()
            .take_while(|byte| *byte != NAME_TERMINATOR)
            .take(MAX_NAME_BYTES)
            .collect();
        state.renaming = true;
        state
    }

    /// Returns the visible name bytes that the target accepts: 9 for a
    /// character, 6 for a Chocobo.
    pub(super) fn max_bytes(&self) -> usize {
        max_name_bytes(&self.target)
    }

    /// Returns the character whose portrait the screen shows.
    pub(super) fn portrait(&self) -> CharacterId {
        portrait_character(&self.target)
    }

    /// Returns the selected grid character byte.
    pub(super) fn selected_grid_byte(&self) -> u8 {
        let byte = self
            .grid
            .get(self.grid_row * self.grid_columns + self.grid_column)
            .copied()
            .unwrap_or(self.space_byte());
        self.shown_byte(byte)
    }

    /// Returns the byte that a grid cell shows in the active kana set.
    pub(super) fn shown_byte(&self, byte: u8) -> u8 {
        match self.katakana {
            true => katakana_cell(byte),
            false => byte,
        }
    }

    /// Returns the byte of a space in the language of the screen.
    fn space_byte(&self) -> u8 {
        match self.japanese {
            true => JAPANESE_SPACE_BYTE,
            false => SPACE_BYTE,
        }
    }

    /// Returns the row count of the character grid; the last row can be shorter.
    fn grid_rows(&self) -> usize {
        self.grid.len().div_ceil(self.grid_columns.max(1))
    }

    /// Appends the selected grid character when space remains.
    pub(super) fn append_selected_grid_byte(&mut self) -> bool {
        self.append_byte(self.selected_grid_byte())
    }

    /// Appends a space when space remains.
    pub(super) fn append_space(&mut self) -> bool {
        self.append_byte(self.space_byte())
    }

    /// Removes the last visible name character.
    pub(super) fn delete_last(&mut self) -> bool {
        match self.character_starts().last() {
            Some(start) => {
                self.buffer.truncate(*start);
                true
            }
            None => false,
        }
    }

    /// Returns the byte offset of each name character.
    ///
    /// A kanji of the later Japanese font sheets spans a prefix and a cell byte,
    /// such as the `FB D6` of 元 in the name that Cloud starts the game with.
    fn character_starts(&self) -> Vec<usize> {
        let mut starts = Vec::with_capacity(self.buffer.len());
        let mut offset = 0;
        while let Some(byte) = self.buffer.get(offset) {
            starts.push(offset);
            offset += match JapaneseGlyph::extended(*byte, 0) {
                Some(_) => 2,
                None => 1,
            };
        }
        starts
    }

    /// Returns the underline slot of the next character.
    pub(super) fn active_slot(&self) -> usize {
        self.character_starts().len().min(self.max_bytes() - 1)
    }

    /// Restores the character's default name.
    pub(super) fn restore_default(&mut self) -> bool {
        if self.buffer == self.default_buffer {
            return false;
        }
        self.buffer = self.default_buffer.clone();
        true
    }

    /// Returns the savemap name field represented by the edit buffer.
    pub(super) fn committed_name(&self) -> [u8; CHARACTER_NAME_BYTES] {
        let mut name = [NAME_TERMINATOR; CHARACTER_NAME_BYTES];
        for (index, byte) in self.buffer.iter().take(self.max_bytes()).enumerate() {
            name[index] = *byte;
        }

        name
    }

    /// Moves the grid cursor left or returns from the command panel.
    pub(super) fn move_left(&mut self) -> bool {
        match self.panel {
            NameEntryPanel::Grid if self.grid_column > 0 => {
                self.grid_column -= 1;
                true
            }
            NameEntryPanel::Commands => {
                self.panel = NameEntryPanel::Grid;
                self.grid_column = self.grid_columns - 1;
                true
            }
            NameEntryPanel::Grid => false,
        }
    }

    /// Moves the cursor right or enters the command panel.
    pub(super) fn move_right(&mut self) -> bool {
        match self.panel {
            NameEntryPanel::Grid if self.grid_column + 1 < self.grid_columns => {
                self.grid_column += 1;
                true
            }
            NameEntryPanel::Grid => {
                self.panel = NameEntryPanel::Commands;
                true
            }
            NameEntryPanel::Commands => false,
        }
    }

    /// Moves the active selection up.
    pub(super) fn move_up(&mut self) -> bool {
        match self.panel {
            NameEntryPanel::Grid if self.grid_row > 0 => {
                self.grid_row -= 1;
                true
            }
            NameEntryPanel::Commands => self.command.move_up(),
            NameEntryPanel::Grid => false,
        }
    }

    /// Moves the active selection down.
    pub(super) fn move_down(&mut self) -> bool {
        match self.panel {
            NameEntryPanel::Grid if self.grid_row + 1 < self.grid_rows() => {
                self.grid_row += 1;
                true
            }
            NameEntryPanel::Commands => self.command.move_down(self.japanese),
            NameEntryPanel::Grid => false,
        }
    }

    /// Appends `byte`; a full buffer replaces its last character instead.
    fn append_byte(&mut self, byte: u8) -> bool {
        if self.buffer.len() >= self.max_bytes() {
            let Some(start) = self.character_starts().last().copied() else {
                return false;
            };
            if self.buffer.get(start..) == Some([byte].as_slice()) {
                return false;
            }
            self.buffer.truncate(start);
        }
        self.buffer.push(byte);
        true
    }
}

/// Returns the visible name bytes that `target` accepts.
fn max_name_bytes(target: &NameEntryTarget) -> usize {
    match target {
        NameEntryTarget::Character(_) => MAX_NAME_BYTES,
        NameEntryTarget::Chocobo => CHOCOBO_NAME_BYTES,
    }
}

/// Returns the character whose portrait and default name `target` uses.
fn portrait_character(target: &NameEntryTarget) -> CharacterId {
    match target {
        NameEntryTarget::Character(character) => *character,
        NameEntryTarget::Chocobo => CharacterId::Chocobo,
    }
}

/// Active name-entry input panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NameEntryPanel {
    /// Character grid panel.
    Grid,
    /// Command panel.
    Commands,
}

/// Command entries shown in the right-hand window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NameEntryCommand {
    /// Inserts a space byte.
    Space,
    /// Deletes the last byte.
    Delete,
    /// Confirms the edited name.
    Select,
    /// Restores the character's default name.
    Default,
    /// Switches the Japanese grid between hiragana and katakana.
    Kana,
}

impl NameEntryCommand {
    /// Returns the command's row index in the command window.
    pub(super) fn row_index(&self) -> usize {
        match self {
            Self::Space => 0,
            Self::Delete => 1,
            Self::Select => 2,
            Self::Default => 3,
            Self::Kana => 4,
        }
    }

    /// Moves the command cursor up when possible.
    fn move_up(&mut self) -> bool {
        let next = match self {
            Self::Space => return false,
            Self::Delete => Self::Space,
            Self::Select => Self::Delete,
            Self::Default => Self::Select,
            Self::Kana => Self::Default,
        };
        *self = next;
        true
    }

    /// Moves the command cursor down when possible; only Japanese has the kana command.
    fn move_down(&mut self, japanese: bool) -> bool {
        let next = match self {
            Self::Space => Self::Delete,
            Self::Delete => Self::Select,
            Self::Select => Self::Default,
            Self::Default if japanese => Self::Kana,
            Self::Default | Self::Kana => return false,
        };
        *self = next;
        true
    }
}
