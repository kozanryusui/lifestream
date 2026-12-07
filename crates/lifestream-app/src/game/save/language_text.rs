//! Adapts saves from a language with another text encoding to the active language.
//!
//! Save loaders and save previews call [`localize_loaded_save`] on decoded memory.

use lifestream_formats::{
    common::text::{Field, Text},
    CharacterId,
};
use lifestream_localization::Localization;
use lifestream_state::{FF7Memory, LanguageTextReset};
use lifestream_vfs::Language;

/// Encodes a string into the raw bytes of the active language without a terminator.
pub fn encode_text(localization: &Localization, text: &str) -> Vec<u8> {
    match localization.language {
        Language::Ja => Text::<Field>::encode_japanese(text),
        _ => {
            let mut raw = Text::<Field>::from_str_lossy(text).to_raw_bytes();
            raw.pop();
            raw
        }
    }
}

/// Resets the names and location of a save from a language with another encoding.
///
/// Names become the default names of the active language, and the location
/// becomes the unknown location text. `initial` is the memory of a new game.
/// Returns whether the save needed the reset. Saves of the same encoding stay
/// unchanged.
pub fn localize_loaded_save(
    memory: &mut FF7Memory,
    initial: &FF7Memory,
    localization: &Localization,
) -> bool {
    let japanese = localization.language == Language::Ja;
    if memory.holds_japanese_text() == japanese {
        return false;
    }
    let names = &localization.game.name_entry.default_names;
    let default_name = |character: &CharacterId| {
        let name = match character {
            // The name entry gives Young Cloud the name of Cloud.
            CharacterId::Cloud | CharacterId::YoungCloud => names.cloud,
            CharacterId::Barret => names.barret,
            CharacterId::Tifa => names.tifa,
            CharacterId::Aeris => names.aeris,
            CharacterId::RedXIII => names.red_xiii,
            CharacterId::Yuffie => names.yuffie,
            CharacterId::CaitSith => names.cait_sith,
            CharacterId::Vincent => names.vincent,
            CharacterId::Cid => names.cid,
            CharacterId::Chocobo => names.chocobo,
            _ => return None,
        };
        Some(encode_text(localization, name))
    };
    let location = encode_text(localization, localization.lifestream.save.unknown_location);
    memory.reset_language_text(
        initial,
        &LanguageTextReset {
            default_name: &default_name,
            location: &location,
        },
    );
    true
}
