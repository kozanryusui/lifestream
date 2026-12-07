//! Savemap block layout and table sizes live here.
//!
//! [`Savemap`] is the binrw layout of the canonical savemap block that native
//! saves store per slot. The game state crate owns the typed operations on it.
//! The table counts keep the parsers and the game state aligned.

use crate::kernel::kernel1::init::{CharacterRecord, CHARACTER_RECORD_SIZE};
use crate::{
    read_packed_materia_array, write_packed_materia_array, CharacterId, ItemSlot, Kernel1,
    MateriaInstance,
};

use binrw::{BinRead, BinReaderExt, BinResult, BinWrite, BinWriterExt, Error};
use serde::{Deserialize, Serialize};
use std::{array, io::Cursor};

/// Number of playable character records.
pub const CHARACTER_RECORD_COUNT: usize = 9;
/// Number of active party positions.
pub const PARTY_SLOT_COUNT: usize = 3;
/// Number of party item positions.
pub const ITEM_SLOT_COUNT: usize = 320;
/// Number of party materia positions.
pub const PARTY_MATERIA_SLOT_COUNT: usize = 200;
/// Number of Yuffie-stolen materia positions.
pub const STOLEN_MATERIA_SLOT_COUNT: usize = 48;

/// Stores an RGB window-gradient color in channel units `0..=255`.
#[derive(BinRead, BinWrite, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowColor {
    /// Red channel in `0..=255` color units.
    pub r: u8,
    /// Green channel in `0..=255` color units.
    pub g: u8,
    /// Blue channel in `0..=255` color units.
    pub b: u8,
}

impl WindowColor {
    /// Creates a window color from channel values.
    pub fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
}

/// Stores the four savemap window-gradient corner colors.
#[derive(BinRead, BinWrite, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowCornerColors {
    /// Upper-left corner color in channel units `0..=255`.
    pub upper_left: WindowColor,
    /// Upper-right corner color in channel units `0..=255`.
    pub upper_right: WindowColor,
    /// Lower-left corner color in channel units `0..=255`.
    pub lower_left: WindowColor,
    /// Lower-right corner color in channel units `0..=255`.
    pub lower_right: WindowColor,
}

impl Default for WindowCornerColors {
    /// Creates the executable-defined blue window gradient.
    fn default() -> Self {
        Self {
            upper_left: WindowColor::new(0, 88, 176),
            upper_right: WindowColor::new(0, 0, 128),
            lower_left: WindowColor::new(0, 0, 80),
            lower_right: WindowColor::new(0, 0, 32),
        }
    }
}

impl WindowCornerColors {
    /// Returns a corner by index `0..=3`, falling back to upper-left.
    pub fn get(&self, index: usize) -> &WindowColor {
        match index {
            0 => &self.upper_left,
            1 => &self.upper_right,
            2 => &self.lower_left,
            3 => &self.lower_right,
            _ => &self.upper_left,
        }
    }

    /// Replaces a corner by index `0..=3` and ignores other indices.
    pub fn set(&mut self, index: usize, color: WindowColor) {
        let target = match index {
            0 => &mut self.upper_left,
            1 => &mut self.upper_right,
            2 => &mut self.lower_left,
            3 => &mut self.lower_right,
            _ => return,
        };
        *target = color;
    }
}

/// Stores the values displayed in a save preview.
#[derive(BinRead, BinWrite, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavePreview {
    /// Lead character level in level units.
    pub lead_level: u8,
    /// Lead character portrait identity.
    pub lead_portrait: CharacterId,
    /// Second character portrait identity.
    pub second_portrait: CharacterId,
    /// Third character portrait identity.
    pub third_portrait: CharacterId,
    /// Lead character name in 16 bytes of menu text encoding.
    pub lead_name: [u8; 16],
    /// Lead character current HP in hit points.
    pub lead_current_hp: u16,
    /// Lead character maximum HP in hit points.
    pub lead_max_hp: u16,
    /// Lead character current MP in magic points.
    pub lead_current_mp: u16,
    /// Lead character maximum MP in magic points.
    pub lead_max_mp: u16,
    /// Preview gil amount in gil units.
    pub gil: u32,
    /// Preview play time in seconds.
    pub total_seconds_played: u32,
    /// Save-location text in 32 bytes of menu text encoding.
    pub location_text: [u8; 32],
}

impl Default for SavePreview {
    /// Creates an empty save-preview block.
    fn default() -> Self {
        Self {
            lead_level: 0,
            lead_portrait: CharacterId::None,
            second_portrait: CharacterId::None,
            third_portrait: CharacterId::None,
            lead_name: [0; 16],
            lead_current_hp: 0,
            lead_max_hp: 0,
            lead_current_mp: 0,
            lead_max_mp: 0,
            gil: 0,
            total_seconds_played: 0,
            location_text: [0; 32],
        }
    }
}

/// Number of bytes in a savemap block.
pub const SAVEMAP_SIZE: usize = 0x0BA4;
/// Size of a character record in bytes.
pub const SAVEMAP_CHARACTER_RECORD_SIZE: usize = CHARACTER_RECORD_SIZE;

const SAVEMAP_PARTY_ALIGNMENT_DEFAULT: u8 = 0xFF;

/// Represents persistent game state with domain types.
#[derive(BinRead, BinWrite, Debug, Clone, PartialEq, Eq)]
pub struct Savemap {
    /// Save checksum value.
    pub checksum: u32,
    /// Save-preview values.
    pub preview: SavePreview,
    /// Window corner gradient colors.
    pub window_corner_colors: WindowCornerColors,
    /// Playable character records.
    pub character_records: [CharacterRecord; CHARACTER_RECORD_COUNT],
    /// Menu and battle party character IDs in displayed slot order.
    pub party_slots: [CharacterId; PARTY_SLOT_COUNT],
    /// Padding byte after the party slots; `0xFF` by default.
    pub party_alignment: u8,
    /// Party item stock.
    pub party_items: [ItemSlot; ITEM_SLOT_COUNT],
    /// Party materia stock.
    #[br(parse_with = read_packed_materia_array)]
    #[bw(write_with = write_packed_materia_array)]
    pub party_materia: [Option<MateriaInstance>; PARTY_MATERIA_SLOT_COUNT],
    /// Materia stolen by Yuffie.
    #[br(parse_with = read_packed_materia_array)]
    #[bw(write_with = write_packed_materia_array)]
    pub yuffie_stolen_materia: [Option<MateriaInstance>; STOLEN_MATERIA_SLOT_COUNT],
    /// Reserved bytes following the stolen materia positions.
    pub reserved_after_stolen_materia: [u8; 32],
    /// Party gil amount.
    pub gil: u32,
    /// Total play time in seconds.
    pub total_seconds_played: u32,
    /// Countdown time in seconds.
    pub countdown_seconds: u32,
    /// Fractional play-time accumulator in raw low-16 timer units.
    pub play_time_fraction_accumulator: u32,
    /// Fractional countdown-time accumulator in raw low-16 timer units.
    pub countdown_time_fraction_accumulator: u32,
    /// Prior module context retained for native resume; field saves use zero.
    pub prior_module_context: u32,
    /// Current game module value.
    pub current_module: u16,
    /// Maplist identity of the current field; field resume capture writes it.
    pub current_location: u16,
    /// Padding word after the current location; `0` by default.
    pub map_alignment: u16,
    /// Field X position in field units.
    pub field_position_x: i16,
    /// Field Y position in field units.
    pub field_position_y: i16,
    /// Field walkmesh triangle id.
    pub field_walkmesh_id: u16,
    /// Field facing direction in raw byte-scale turn units.
    pub field_direction: u8,
    /// Unclassified three-byte block.
    pub unknown_z6: [u8; 3],
}

impl Default for Savemap {
    fn default() -> Self {
        Self {
            checksum: 0,
            preview: SavePreview::default(),
            window_corner_colors: WindowCornerColors::default(),
            character_records: array::from_fn(|_| CharacterRecord::default()),
            party_slots: [CharacterId::Cloud, CharacterId::None, CharacterId::None],
            party_alignment: SAVEMAP_PARTY_ALIGNMENT_DEFAULT,
            party_items: array::from_fn(|_| ItemSlot::default()),
            party_materia: array::from_fn(|_| None),
            yuffie_stolen_materia: array::from_fn(|_| None),
            reserved_after_stolen_materia: [0; 32],
            gil: 0,
            total_seconds_played: 0,
            countdown_seconds: 0,
            play_time_fraction_accumulator: 0,
            countdown_time_fraction_accumulator: 0,
            prior_module_context: 0,
            current_module: 0,
            current_location: 0,
            map_alignment: 0,
            field_position_x: 0,
            field_position_y: 0,
            field_walkmesh_id: 0,
            field_direction: 0,
            unknown_z6: [0; 3],
        }
    }
}

impl Savemap {
    /// Parses the canonical savemap block.
    pub fn from_savemap_bytes(bytes: &[u8; SAVEMAP_SIZE]) -> BinResult<Self> {
        let mut cursor = Cursor::new(bytes.as_slice());
        let savemap = cursor.read_le()?;
        let position = cursor.position();
        if position != SAVEMAP_SIZE as u64 {
            return Err(Error::AssertFail {
                pos: position,
                message: format!(
                    "savemap parser consumed {position} bytes instead of {SAVEMAP_SIZE}"
                ),
            });
        }
        Ok(savemap)
    }

    /// Serializes the canonical savemap block.
    pub fn to_savemap_bytes(&self) -> BinResult<[u8; SAVEMAP_SIZE]> {
        let mut bytes = [0; SAVEMAP_SIZE];
        let position = {
            let mut cursor = Cursor::new(bytes.as_mut_slice());
            cursor.write_le(self)?;
            cursor.position()
        };
        if position != SAVEMAP_SIZE as u64 {
            return Err(Error::AssertFail {
                pos: position,
                message: format!(
                    "savemap serializer wrote {position} bytes instead of {SAVEMAP_SIZE}"
                ),
            });
        }
        Ok(bytes)
    }

    /// Creates a savemap populated from [`Kernel1`] initial-state fields.
    ///
    /// Character records, inventory, and gil come from kernel init data. Field
    /// scripts establish the active party after initialization.
    pub fn from_kernel(kernel: &Kernel1) -> Self {
        let mut savemap = Self::default();

        savemap.character_records = kernel.initial_character_records.clone();

        // The kernel party template does not match the new-game party. Startup
        // field scripts establish the active party.

        savemap.party_items = kernel.initial_items;
        savemap.party_materia = kernel.initial_materia.clone();
        savemap.yuffie_stolen_materia = kernel.initial_stolen_materia.clone();

        savemap.reserved_after_stolen_materia = kernel.initial_reserved_after_stolen_materia;
        savemap.gil = kernel.initial_gil;

        savemap
    }
}
