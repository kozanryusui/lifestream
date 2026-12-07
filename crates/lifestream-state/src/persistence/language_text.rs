//! Detects and replaces save text of another text encoding.
//!
//! Names and the location of a save are raw glyph bytes without a language tag.
//! Japanese and the other languages select different glyphs with the same bytes,
//! so a save from the other group would show wrong characters.

use crate::character::record_index;
use crate::{BankId, FF7Memory};
use lifestream_formats::{common::text::japanese::looks_japanese, CharacterId};

/// Bank 4 byte address of the first stable Chocobo name.
///
/// Text parameter `0x0320` minus the bank 4 base `0x0300`.
const STABLE_NAMES: u8 = 0x20;
/// Stable Chocobo names.
const STABLE_NAME_COUNT: u8 = 6;
/// Bytes per stable Chocobo name.
const STABLE_NAME_BYTES: u8 = 6;
/// Terminator and padding byte of names.
const TERMINATOR: u8 = 0xFF;

/// Replacement text of a save in the encoding of the active language.
pub struct LanguageTextReset<'a> {
    /// Default name of a playable character or the Chocobo identity.
    pub default_name: &'a dyn Fn(&CharacterId) -> Option<Vec<u8>>,
    /// Location shown until a field names the current location.
    pub location: &'a [u8],
}

impl FF7Memory {
    /// Reports whether the character names and the location hold Japanese text.
    pub fn holds_japanese_text(&self) -> bool {
        looks_japanese(
            self.savemap
                .character_records
                .iter()
                .map(|record| record.name.as_slice())
                .chain([self.savemap.preview.location_text.as_slice()]),
        )
    }

    /// Replaces every name and the location with the text of the active language.
    ///
    /// Records without a default name, such as Sephiroth, take their names from
    /// `initial`, the memory of a new game in the active language.
    pub fn reset_language_text(&mut self, initial: &FF7Memory, reset: &LanguageTextReset) {
        for (record, start) in self
            .savemap
            .character_records
            .iter_mut()
            .zip(&initial.savemap.character_records)
        {
            match (reset.default_name)(&record.character_id) {
                Some(name) => {
                    let count = name.len().min(9);
                    record.name.fill(TERMINATOR);
                    record.name[..count].copy_from_slice(&name[..count]);
                }
                None => record.name = start.name,
            }
        }
        // The playable Sephiroth takes the name of his flashback record of a new game.
        let start = record_index(&CharacterId::Sephiroth)
            .and_then(|index| initial.savemap.character_records.get(index));
        if let (Some(guest), Some(start)) = (&mut self.extension.sephiroth, start) {
            guest.record.name = start.name;
        }
        let location = &mut self.savemap.preview.location_text;
        location.fill(TERMINATOR);
        let count = reset.location.len().min(location.len() - 1);
        location[..count].copy_from_slice(&reset.location[..count]);

        let chocobo = (reset.default_name)(&CharacterId::Chocobo).unwrap_or_default();
        self.set_entered_chocobo_name(&chocobo);
        for index in 0..STABLE_NAME_COUNT {
            let start = STABLE_NAMES + index * STABLE_NAME_BYTES;
            // Empty stable slots stay empty.
            if self.read_u8(&BankId::Bank4U8, start) == TERMINATOR {
                continue;
            }
            for offset in 0..STABLE_NAME_BYTES {
                let byte = chocobo
                    .get(usize::from(offset))
                    .copied()
                    .unwrap_or(TERMINATOR);
                self.write_u8(&BankId::Bank4U8, start + offset, byte);
            }
        }
    }
}
