//! Converts game text to strings.

use lifestream_formats::common::text::japanese::{japanese_character, JapaneseGlyph};
use lifestream_formats::common::text::{Character, Field, Text};
use lifestream_vfs::Language;

/// Returns the text of characters that come from game data or the save.
///
/// The Japanese font uses other bytes than the font of the other languages.
/// Some names of the game data end with spaces, which the result omits.
pub(crate) fn plain(language: &Language, text: &[Character]) -> String {
    let japanese = *language == Language::Ja;
    let text: String = text
        .iter()
        .map(|character| {
            let glyph = match character {
                Character::Text(cell) if japanese => Some(JapaneseGlyph {
                    page: 0,
                    cell: *cell,
                }),
                Character::ExtendedChar(prefix, cell) if japanese => {
                    JapaneseGlyph::extended(*prefix, *cell)
                }
                _ => None,
            };
            match glyph {
                // A cell without a character is a space.
                Some(glyph) => japanese_character(&glyph).unwrap_or(' ').to_string(),
                None => character.to_string(),
            }
        })
        .collect();
    text.trim_end().to_string()
}

/// Returns the text of a `0xFF`-terminated name of the save.
pub(crate) fn saved(language: &Language, bytes: &[u8]) -> String {
    Text::<Field>::parse(bytes)
        .map(|text| plain(language, &text.text))
        .unwrap_or_default()
}
