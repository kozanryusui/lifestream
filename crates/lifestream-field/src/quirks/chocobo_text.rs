//! Writes Japanese gender and class texts for the chocobo stable check of `frcyo`.
//!
//! The stable check of the Chocobo Farm shows the chocobo's gender
//! (`Bank4U8[98..103]`) and class (`Bank5U8[74]`) through inline field text.
//! The script of the Japanese release writes the same English-encoded bytes
//! as the English release ("Male", "Female", "C", "B", "A", "S"), which the
//! Japanese glyph sheets draw as unrelated kana. What the Japanese executable
//! shows here is not known; Lifestream writes the Japanese texts instead.
//!
//! | English bytes | Japanese bytes | Text |
//! | --- | --- | --- |
//! | `2D 41 4C 45 00 00` | `70 58 FF FF FF FF` | オス |
//! | `26 45 4D 41 4C 45` | `82 58 FF FF FF FF` | メス |
//! | `23`, `22`, `21`, `33` | `B6`, `B5`, `B4`, `C6` | Ｃ, Ｂ, Ａ, Ｓ |
//!
//! `0xFF` ends the inline text, so no padding glyph follows the gender.

use lifestream_formats::FLD;
use lifestream_vfs::Language;

/// Field of the stable check.
const FIELD: &str = "frcyo";

/// `SETBYTE` opcode.
const SET_BYTE: u8 = 0x80;

/// Bank byte of the gender writes: destination `Bank4U8`, literal value.
const GENDER_BANKS: u8 = 0xd0;

/// First gender address in `Bank4U8`.
const GENDER_ADDRESS: u8 = 0x62;

/// Bank byte of the class writes: destination `Bank5U8`, literal value.
const CLASS_BANKS: u8 = 0xf0;

/// Class address in `Bank5U8`.
const CLASS_ADDRESS: u8 = 0x4a;

/// English and Japanese gender bytes.
const GENDERS: [([u8; 6], [u8; 6]); 2] = [
    (
        [0x2d, 0x41, 0x4c, 0x45, 0x00, 0x00],
        [0x70, 0x58, 0xff, 0xff, 0xff, 0xff],
    ),
    (
        [0x26, 0x45, 0x4d, 0x41, 0x4c, 0x45],
        [0x82, 0x58, 0xff, 0xff, 0xff, 0xff],
    ),
];

/// English and Japanese class letters.
const CLASSES: [(u8, u8); 4] = [(0x23, 0xb6), (0x22, 0xb5), (0x21, 0xb4), (0x33, 0xc6)];

/// Replaces the English gender and class bytes of the `frcyo` script with
/// Japanese texts when the Japanese data loads.
///
/// Only complete six-byte gender blocks and single class writes with the
/// English values change; other fields and languages stay unchanged.
pub(crate) fn localize(name: &str, language: Language, field: &mut FLD) {
    if name != FIELD || language != Language::Ja {
        return;
    }
    let script = &mut field.script_arena;
    let mut index = 0;
    while index < script.len() {
        if let Some(japanese) = gender_block(script, index) {
            for (offset, value) in japanese.iter().enumerate() {
                if let Some(byte) = script.get_mut(index + offset * 4 + 3) {
                    *byte = *value;
                }
            }
            index += 24;
            continue;
        }
        if let Some([SET_BYTE, CLASS_BANKS, CLASS_ADDRESS, value]) = script.get(index..index + 4) {
            let value = *value;
            if let Some((_, japanese)) = CLASSES.iter().find(|(english, _)| *english == value) {
                if let Some(byte) = script.get_mut(index + 3) {
                    *byte = *japanese;
                }
                index += 4;
                continue;
            }
        }
        index += 1;
    }
}

/// Returns the Japanese bytes of the gender block that starts at `index`.
fn gender_block(script: &[u8], index: usize) -> Option<[u8; 6]> {
    let mut values = [0; 6];
    for (offset, value) in values.iter_mut().enumerate() {
        let at = index + offset * 4;
        match script.get(at..at + 4)? {
            [SET_BYTE, GENDER_BANKS, address, byte]
                if usize::from(*address) == usize::from(GENDER_ADDRESS) + offset =>
            {
                *value = *byte;
            }
            _ => return None,
        }
    }
    GENDERS
        .iter()
        .find(|(english, _)| *english == values)
        .map(|(_, japanese)| *japanese)
}
