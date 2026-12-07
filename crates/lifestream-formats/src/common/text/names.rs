//! Expands character and party names in decoded text.
//!
//! Callers supply saved name bytes and party record indices. Other text controls
//! retain their meaning for the caller's dialog or map-label consumer.

use super::{Character, Field, Text};

use log::warn;

/// Maps name slots to character records; slots 9 and 10 alias records 6 and 7.
const SLOT_TO_RECORD: [usize; 11] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 6, 7];

/// Expands name controls while retaining other characters and controls unchanged.
pub fn resolve_names(
    characters: &[Character],
    names: &[[u8; 12]; 9],
    party: &[Option<usize>; 3],
) -> Vec<Character> {
    let mut result = Vec::with_capacity(characters.len());
    for character in characters {
        if !append_name(&mut result, character, names, party) {
            result.push(character.clone());
        }
    }
    result
}

/// Appends a name expansion and reports whether the character is a name control.
/// Invalid references and malformed names emit no characters and remain handled.
pub fn append_name(
    out: &mut Vec<Character>,
    character: &Character,
    names: &[[u8; 12]; 9],
    party: &[Option<usize>; 3],
) -> bool {
    let record = match character {
        Character::NameCharacter(id) => SLOT_TO_RECORD.get(usize::from(*id)).cloned(),
        Character::PartyCharacterName(slot) => party.get(usize::from(*slot)).cloned().flatten(),
        _ => return false,
    };
    let Some(name) = record.and_then(|record| names.get(record)) else {
        return true;
    };
    match Text::<Field>::parse(name) {
        Ok(text) => out.extend(text.text),
        Err(error) => warn!("Failed to parse character name: {error}"),
    }
    true
}
