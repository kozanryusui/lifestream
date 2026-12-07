//! Named script variables that engine systems read and write.
//!
//! Field scripts keep these values in the persistent banks. Engine code uses
//! the typed accessors here instead of bank addresses; only the VM operand
//! path addresses banks directly.

use crate::{BankId, FF7Memory};
use lifestream_formats::CharacterId;

/// Bank 1 byte address of the 16-bit game moment.
const GAME_MOMENT: u16 = 0x00;
/// Bank 1 byte address of the 32-bit Battle Square points.
const BATTLE_SQUARE_POINTS: u8 = 0x70;
/// Bank 1 byte address of the Battle Square battles won.
const BATTLE_SQUARE_WINS: u8 = 0x74;
/// Bank 1 byte address of the global join level.
const GLOBAL_JOIN_LEVEL: u8 = 0x02;
/// Bank 2 byte address of the Yuffie encounter flag in bit 0.
const YUFFIE_ENCOUNTERS: u8 = 0x85;
/// Bank 5 byte address of the rain line flag in bit 7.
const RAIN_LINES: u8 = 0x83;
/// Bank 4 byte address of the field helper display setting.
const FIELD_HELPER_DISPLAY: u8 = 0x1E;
/// Bank 4 byte address of the 16-bit field step counter.
///
/// Savemap offset `0x0EAA` lies in bank 4, which starts at `0x0EA4`:
/// `0x0EAA - 0x0EA4 = 0x06`.
const FIELD_STEP_COUNTER: u8 = 0x06;
/// Bank 2 byte address of the first of eight cached party levels.
///
/// Savemap offset `0x0D68` lies in bank 2, which starts at `0x0CA4`:
/// `0x0D68 - 0x0CA4 = 0xC4`.
const PARTY_LEVEL_CACHE: u8 = 0xC4;
/// Character records whose levels the party level cache holds, in cache order.
///
/// Aeris has no cache byte.
const PARTY_LEVEL_CACHE_RECORDS: [usize; 8] = [0, 1, 2, 4, 5, 6, 7, 8];
/// Bank 5 byte address of the materia set check result.
///
/// Savemap offset `0x1013` lies in bank 5, which starts at `0x0FA4`:
/// `0x1013 - 0x0FA4 = 0x6F`.
const MATERIA_SET_OWNED: u8 = 0x6F;

/// Selects when the field helper overlays draw.
///
/// The player toggles bit 0 with the Assist button. Scripts write the value
/// directly: field `mds7_w2`, entity 0, blinks the overlays during the
/// position cursor lesson by writing 2 and 0 on alternate frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldHelperDisplay {
    /// Value 1: the overlays draw while the player has control.
    PlayerEnabled,
    /// Value 2: the overlays draw without regard to player control.
    ScriptForced,
    /// Every other value: the overlays do not draw.
    Hidden,
}

impl FF7Memory {
    /// Returns the game moment, the story progress value that scripts advance.
    pub fn game_moment(&self) -> u16 {
        self.read_u16(&BankId::Bank1U16, GAME_MOMENT)
    }

    /// Returns the level that name entry gives a character whose join rule
    /// selects the global level.
    pub fn global_join_level(&self) -> u8 {
        self.read_u8(&BankId::Bank1U8, GLOBAL_JOIN_LEVEL)
    }

    /// Sets the level that name entry gives a character whose join rule
    /// selects the global level.
    pub fn set_global_join_level(&mut self, level: u8) {
        self.write_u8(&BankId::Bank1U8, GLOBAL_JOIN_LEVEL, level);
    }

    /// Returns the Battle Square points.
    pub fn battle_square_points(&self) -> u32 {
        let low = self.read_u16(&BankId::Bank1U16, u16::from(BATTLE_SQUARE_POINTS));
        let high = self.read_u16(&BankId::Bank1U16, u16::from(BATTLE_SQUARE_POINTS + 2));
        u32::from(high) << 16 | u32::from(low)
    }

    /// Replaces the Battle Square points.
    pub fn set_battle_square_points(&mut self, points: u32) {
        self.write_u16(&BankId::Bank1U16, BATTLE_SQUARE_POINTS, points as u16);
        self.write_u16(
            &BankId::Bank1U16,
            BATTLE_SQUARE_POINTS + 2,
            (points >> 16) as u16,
        );
    }

    /// Records the battles won in the current Battle Square run.
    pub fn set_battle_square_wins(&mut self, wins: u8) {
        self.write_u8(&BankId::Bank1U8, BATTLE_SQUARE_WINS, wins);
    }

    /// Returns whether Yuffie can appear in world map encounters.
    pub fn yuffie_encounters_enabled(&self) -> bool {
        self.read_u8(&BankId::Bank2U8, YUFFIE_ENCOUNTERS) & 1 != 0
    }

    /// Returns when the field helper overlays draw.
    pub fn field_helper_display(&self) -> FieldHelperDisplay {
        match self.read_u8(&BankId::Bank4U8, FIELD_HELPER_DISPLAY) {
            1 => FieldHelperDisplay::PlayerEnabled,
            2 => FieldHelperDisplay::ScriptForced,
            _ => FieldHelperDisplay::Hidden,
        }
    }

    /// Toggles the player's field helper display bit.
    pub fn toggle_field_helper_display(&mut self) {
        let value = self.read_u8(&BankId::Bank4U8, FIELD_HELPER_DISPLAY);
        self.write_u8(&BankId::Bank4U8, FIELD_HELPER_DISPLAY, value ^ 1);
    }

    /// Advances the field step counter by one.
    ///
    /// The field engine calls this on every eighth frame in which the player
    /// moves, with or without random encounters. The low byte wraps and
    /// carries into the high byte, which stops at `0xFF`. Scripts reset and
    /// read the counter: the Great Glacier fields (`hyou1` and others,
    /// entity 0) start the party's collapse when it reaches 544.
    pub fn advance_field_step_counter(&mut self) {
        let low = self
            .read_u8(&BankId::Bank4U8, FIELD_STEP_COUNTER)
            .wrapping_add(1);
        self.write_u8(&BankId::Bank4U8, FIELD_STEP_COUNTER, low);
        let high = self.read_u8(&BankId::Bank4U8, FIELD_STEP_COUNTER + 1);
        if low == 0 && high != 0xFF {
            self.write_u8(&BankId::Bank4U8, FIELD_STEP_COUNTER + 1, high + 1);
        }
    }

    /// Returns whether scripts enable the field rain lines.
    pub fn rain_lines_enabled(&self) -> bool {
        self.read_u8(&BankId::Bank5U8, RAIN_LINES) & 0x80 != 0
    }

    /// Copies the levels of the PHS-available characters into the party level cache.
    ///
    /// The cache holds eight bytes for Cloud, Barret, Tifa, Red XIII, Yuffie,
    /// Cait Sith, Vincent and Cid. Bytes of unavailable characters keep their
    /// value. The AI of the final battle against Sephiroth (scene collection
    /// 227) reads the cache to scale the battle to the party levels.
    pub fn cache_party_levels(&mut self) {
        for (offset, record_index) in (0u8..).zip(PARTY_LEVEL_CACHE_RECORDS) {
            // The availability bit follows the record index; records 6 and 7
            // also hold Young Cloud and Sephiroth.
            let Some(character) = u8::try_from(record_index)
                .ok()
                .and_then(CharacterId::from_raw)
            else {
                continue;
            };
            if !self.is_character_available(&character) {
                continue;
            }
            let Some(level) = self
                .savemap
                .character_records
                .get(record_index)
                .map(|record| record.level)
            else {
                continue;
            };
            self.write_u8(&BankId::Bank2U8, PARTY_LEVEL_CACHE + offset, level);
        }
    }

    /// Stores whether the party owns the materia of the last checked materia set.
    pub fn set_materia_set_owned(&mut self, owned: bool) {
        self.write_u8(&BankId::Bank5U8, MATERIA_SET_OWNED, u8::from(owned));
    }
}
