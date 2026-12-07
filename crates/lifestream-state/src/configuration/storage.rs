//! Runtime configuration storage and binary conversion live here.
//!
//! [`Config`] models the configuration region owned by [`crate::FF7Memory`].
//! Its byte conversion methods enforce the fixed block size used by saves.

use binrw::{BinRead, BinReaderExt, BinResult, BinWrite, BinWriterExt, Error};
use lifestream_formats::CharacterId;
use std::array;
use std::io::Cursor;

/// Number of bytes in the runtime configuration block.
pub const CONFIG_SIZE: usize = 0x50;

/// Represents runtime configuration values.
#[derive(BinRead, BinWrite, Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// PHS locking mask where a set character bit means locked.
    pub phs_locking_mask: u16,
    /// PHS availability mask where a set character bit means selectable.
    pub available_characters_mask: u16,
    /// Unclassified 48-byte configuration block.
    pub unknown_z39: [u8; 48],
    /// Player-editable saved menu and battle settings.
    pub settings: MenuSettings,
    /// Unclassified seven-byte configuration block.
    pub unknown_z40: [u8; 7],
}

/// Contains player-editable saved choices without party policy or reserved data.
#[derive(BinRead, BinWrite, Debug, Clone, PartialEq, Eq)]
pub struct MenuSettings {
    /// Saved battle speed in the raw range `0..=255`.
    pub battle_speed: u8,
    /// Saved battle-message speed in the raw range `0..=255`.
    pub battle_message_speed: u8,
    /// Saved packed battle and menu choices accessed through typed choice methods.
    pub general_configuration_1: u8,
    /// Saved packed magic-order choice and preserved unrelated bits.
    pub general_configuration_2: u8,
    /// Saved legacy controller bindings as raw action indices.
    pub controller_mapping: [u8; 16],
    /// Saved field-message speed in the raw range `0..=255`.
    pub message_speed: u8,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            phs_locking_mask: 0,
            available_characters_mask: 0,
            unknown_z39: [0; 48],
            settings: MenuSettings::default(),
            unknown_z40: [0; 7],
        }
    }
}

impl Default for MenuSettings {
    /// Initializes saved speeds, choices, and legacy bindings to new-game values.
    fn default() -> Self {
        Self {
            battle_speed: 0x80,
            battle_message_speed: 0x80,
            general_configuration_1: 0x41,
            general_configuration_2: 0,
            controller_mapping: array::from_fn(|index| index as u8),
            message_speed: 0x80,
        }
    }
}

impl Config {
    /// Parses a runtime configuration block.
    pub fn from_config_bytes(bytes: &[u8; CONFIG_SIZE]) -> BinResult<Self> {
        let mut cursor = Cursor::new(bytes.as_slice());
        let config = cursor.read_le()?;
        let position = cursor.position();
        if position != CONFIG_SIZE as u64 {
            return Err(Error::AssertFail {
                pos: position,
                message: format!(
                    "configuration parser consumed {position} bytes instead of {CONFIG_SIZE}"
                ),
            });
        }
        Ok(config)
    }

    /// Serializes a runtime configuration block.
    pub fn to_config_bytes(&self) -> BinResult<[u8; CONFIG_SIZE]> {
        let mut bytes = [0; CONFIG_SIZE];
        let position = {
            let mut cursor = Cursor::new(bytes.as_mut_slice());
            cursor.write_le(self)?;
            cursor.position()
        };
        if position != CONFIG_SIZE as u64 {
            return Err(Error::AssertFail {
                pos: position,
                message: format!(
                    "configuration serializer wrote {position} bytes instead of {CONFIG_SIZE}"
                ),
            });
        }
        Ok(bytes)
    }

    /// Returns whether `character` is selectable in PHS.
    pub fn is_character_available(&self, character: &CharacterId) -> bool {
        let Some(mask) = phs_mask_for_character(character) else {
            return false;
        };

        (self.available_characters_mask & mask) != 0
    }

    /// Sets whether `character` is selectable in PHS.
    pub(crate) fn set_character_available(&mut self, character: &CharacterId, available: bool) {
        let Some(mask) = phs_mask_for_character(character) else {
            return;
        };

        if available {
            self.available_characters_mask |= mask;
        } else {
            self.available_characters_mask &= !mask;
        }
    }

    /// Returns whether `character` is locked in PHS.
    pub fn is_character_locked(&self, character: &CharacterId) -> bool {
        let Some(mask) = phs_mask_for_character(character) else {
            return false;
        };

        (self.phs_locking_mask & mask) != 0
    }

    /// Sets whether `character` is locked in PHS.
    pub(crate) fn set_character_locked(&mut self, character: &CharacterId, locked: bool) {
        let Some(mask) = phs_mask_for_character(character) else {
            return;
        };

        if locked {
            self.phs_locking_mask |= mask;
        } else {
            self.phs_locking_mask &= !mask;
        }
    }
}

/// Returns the PHS bitmask for a selectable playable character.
///
/// Sephiroth takes bit 10, after his raw identity `10`.
/// [`FF7Memory::is_character_available`](crate::FF7Memory::is_character_available)
/// also requires his playable record.
fn phs_mask_for_character(character: &CharacterId) -> Option<u16> {
    let bit_index = match character {
        CharacterId::Cloud => 0,
        CharacterId::Barret => 1,
        CharacterId::Tifa => 2,
        CharacterId::Aeris => 3,
        CharacterId::RedXIII => 4,
        CharacterId::Yuffie => 5,
        CharacterId::CaitSith => 6,
        CharacterId::Vincent => 7,
        CharacterId::Cid => 8,
        CharacterId::Sephiroth => 10,
        CharacterId::YoungCloud
        | CharacterId::Chocobo
        | CharacterId::None
        | CharacterId::Blocked => {
            return None;
        }
    };

    Some(1u16 << bit_index)
}
